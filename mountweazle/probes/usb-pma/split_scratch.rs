// SPDX-License-Identifier: MIT
//! Private split_ram experiment. One exclusive, zeroed SRAM overlay per
//! synthetic floppy. Never evict a sector or forward data to another device.
use super::{BLOCK, MEDIA, PACKET, Sector, Source};
use mountweazle_core::{
    bot::{HostTransfer, decode},
    foreground::Error,
    scsi::{Operation, REPLY_BYTES, Sense},
    transport::{Pipe, Transport},
};

const SLOTS        : usize = 24;
const WRITE_10     : u8    = 0x2a;
const MODE_SENSE_6 : u8    = 0x1a;
const MODE_SENSE_10: u8    = 0x5a;
const WRITE_PROTECT: u8    = 0x80;

// Integer-only representation. Zero is free, other entries encode LBA + 1.
#[repr(C)]
pub(crate) struct Overlay {
    keys  : [u32; SLOTS],
    blocks: [[u8; BLOCK]; SLOTS],
}

impl Overlay {
    fn position(&self, key: u32) -> Option<usize> {
        self.keys.iter().position(|&stored| stored == key)
    }

    pub(super) fn read(&self, lba: u32, data: &mut [u8; BLOCK]) {
        if let Some(slot) = self.position(lba + 1) {
            data.copy_from_slice(&self.blocks[slot]);
        }
    }

    // Preflight every new slot before arming OUT. Only one command owns
    // the floppy transport until its CSW or cancellation.
    pub(super) fn prepare(
        &self,
        wrapper: &[u8],
        result : Result<Operation, Sense>,
        reply  : &mut [u8; REPLY_BYTES],
    ) -> Result<Operation, Sense> {
        let command = decode(wrapper, 1).map_err(|_| Sense::BAD_FIELD)?;

        match (&result, command.cdb) {
            (Ok(Operation::Reply(_)), [MODE_SENSE_6, ..])  => reply[2] &= !WRITE_PROTECT,
            (Ok(Operation::Reply(_)), [MODE_SENSE_10, ..]) => reply[3] &= !WRITE_PROTECT,

            // The read-only planner already validated flags, nonzero
            // count and medium bounds. Preserve device intent for BOT.
            (Err(Sense::Protected), [WRITE_10, 0, msb, upper, lower, lsb, 0, hi, lo, 0]) => {
                let first = u32::from_be_bytes([*msb, *upper, *lower, *lsb]);
                let count = u32::from(u16::from_be_bytes([*hi, *lo]));
                let bytes = count * BLOCK as u32;

                // Transport::plan rejects missing, reversed and short
                // transfers with phase error before arming OUT. Excess
                // OUT would otherwise be accepted, so deny it here.
                if matches!(command.transfer, HostTransfer::Out(offered) if offered > bytes) {
                    return Err(Sense::BAD_FIELD);
                }

                if count > SLOTS as u32 {
                    return Err(Sense::WRITE_ERROR);
                }

                let available = self.keys.iter().filter(|&&key| key == 0).count();
                let required  = (first..first + count)
                                    .filter(|lba| self.position(lba + 1).is_none())
                                    .count();

                if required > available {
                    return Err(Sense::WRITE_ERROR);
                }

                return Ok(Operation::Write {
                    start: first as usize * BLOCK,
                    bytes: bytes as usize,
                });
            }

            _ => {}
        }

        result
    }
}

/// Only complete sectors become readable. A transport reset abandons the
/// partial sector. Earlier completed sectors survive an interrupted command.
pub(super) fn accept(
    source   : &mut Source,
    sector   : &mut Sector,
    transport: &mut Transport,
    packet   : &[u8],
) -> Result<bool, Error> {
    let drive   = sector.drive_b;
    let overlay = source.scratch.get_mut(drive).ok_or(Error::Bank)?;

    if packet.len() != PACKET {
        source.senses[drive]      = Sense::ABORTED;
        sector.clear_after_status = source.senses.len();
        transport.finish(false).map_err(|_| Error::Bank)?;
        return Ok(false);
    }

    let offset = sector.next % BLOCK;
    let lba    = (sector.next / BLOCK) as u32;

    if sector.next >= sector.end || lba >= MEDIA[drive].blocks() {
        return Err(Error::Bank);
    }

    sector.data[offset..offset + PACKET].copy_from_slice(packet);
    sector.next += PACKET;

    if sector.next.is_multiple_of(BLOCK) {
        let slot = overlay
                       .position(lba + 1)
                       .or_else(|| overlay.position(0))
                       .ok_or(Error::Bank)?;
        transport
            .progress(Pipe::Out, BLOCK as u32)
            .map_err(|_| Error::Bank)?;
        overlay.blocks[slot].copy_from_slice(&sector.data);
        overlay.keys[slot] = lba + 1;
    }

    if sector.next == sector.end {
        transport.finish(true).map_err(|_| Error::Bank)?;
        return Ok(false);
    }

    Ok(true)
}

#[cfg(split_diag)]
use mountweazle_core::diagnostic_disk::Layout;

#[cfg(split_diag)]
const STAGE_BYTES: usize = 2 * BLOCK;

/// Exclusive diagnostic storage in the private upper SRAM reservation.
/// No packet may reach the FAT until the whole command has arrived.
#[cfg(split_diag)]
#[repr(C, align(8))]
pub(crate) struct Stage {
    pub(super) offset: usize,
               data  : [u8; STAGE_BYTES],
}

#[cfg(split_diag)]
pub(super) fn prepare_diagnostic(
    wrapper: &[u8],
    result : Result<Operation, Sense>,
    reply  : &mut [u8; REPLY_BYTES],
) -> Result<Operation, Sense> {
    use mountweazle_core::scsi::{self, Medium};

    let command = decode(wrapper, 0).map_err(|_| Sense::BAD_FIELD)?;

    match (&result, command.cdb) {
        (Ok(Operation::Reply(_)), [MODE_SENSE_6, ..])  => reply[2] &= !WRITE_PROTECT,
        (Ok(Operation::Reply(_)), [MODE_SENSE_10, ..]) => reply[3] &= !WRITE_PROTECT,

        (Err(Sense::Protected), [WRITE_10, ..]) => {
            // Use the same CDB and medium bounds as the shared host adapter.
            let operation =
                scsi::prepare(command.cdb, Sense::default(), Medium::Diagnostic, reply)?;
            let Operation::Write { start, bytes } = operation else {
                return Err(Sense::BAD_FIELD);
            };

            if     bytes > STAGE_BYTES
                || matches!(command.transfer, HostTransfer::Out(size) if size as usize > bytes)
            {
                return Err(Sense::BAD_FIELD);
            }

            Layout::write_start(start, bytes).map_err(|_| Sense::PROTECTED)?;
            // Short and reversed transfers still need the BOT phase-error path.
            return Ok(operation);
        }

        _ => {}
    }

    result
}

#[cfg(split_diag)]
pub(super) fn accept_diagnostic(
    source   : &mut Source,
    sector   : &mut Sector,
    transport: &mut Transport,
    packet   : &[u8],
) -> Result<bool, Error> {
    let stage = source.stage.data.get_mut(..sector.end).ok_or(Error::Bank)?;

    let reason = if packet.len() != PACKET {
        Sense::ABORTED
    } else {
        let destination = stage
                              .get_mut(sector.next..)
                              .and_then(|tail| tail.first_chunk_mut::<PACKET>())
                              .ok_or(Error::Bank)?;
        destination.copy_from_slice(packet);
        sector.next += PACKET;

        if sector.next < sector.end {
            return Ok(true);
        }

        // Credit no bytes on a policy rejection, including a protected tail.
        if Layout::write_ram(source.volume, source.stage.offset, stage).is_ok() {
            transport
                .progress(Pipe::Out, sector.end as u32)
                .map_err(|_| Error::Bank)?;
            transport.finish(true).map_err(|_| Error::Bank)?;
            return Ok(false);
        }

        Sense::PROTECTED
    };

    source.senses[2]          = reason;
    sector.clear_after_status = source.senses.len();
    transport.finish(false).map_err(|_| Error::Bank)?;
    Ok(false)
}
