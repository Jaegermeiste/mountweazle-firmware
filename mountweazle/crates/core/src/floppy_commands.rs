// SPDX-License-Identifier: MIT
//! Shared floppy planner and M1 complete-transfer reference. UFI 1.0 §§3–5 and a restricted SCSI
//! profile. No target pointers, USB acknowledgements or physical operations.
//! One instance per attached floppy. Drop incomplete OUT data on reset.
use super::opcode::*;
use super::{
    BLOCK, CommandProfile, DriveAttachment, FloppyLayout, Medium, Operation, REPLY_BYTES, Sense,
};
use crate::{
    bot::{Command, HostTransfer},
    record::checksum,
    settings::FloppySubclass,
};

const FORMAT_WITH_DESCRIPTOR: u8    = 0x17;
const FORMAT_LENGTH         : u8    = 12;
const PAGE_FORMAT           : u8    = 0x10;
const SELF_TEST             : u8    = 4;
const ALL_PAGES             : u8    = 0x3f;
const MODE_SHORT_HEADER     : usize = 4;
const ERASED                : u8    = 0xf6;
const FORMAT_BYTES          : usize = FORMAT_LENGTH as usize;
const HEADER                : usize = 8;
const WP                    : u8    = 0x80;

/// Caller supplies a fixed slice. No eviction or writeback.
#[derive(Clone, Copy)]
pub struct Sector {
    address: Option<u32>,
    bytes  : [u8; BLOCK],
    crc    : u32,
}

impl Sector {
    pub const EMPTY: Self = Self {
        address: None,
        bytes  : [0; BLOCK],
        crc    : 0,
    };

    fn check(&self) -> Result<(), Sense> {
        if checksum(&self.bytes) != self.crc {
            return Err(Sense::Unreadable);
        }

        Ok(())
    }
}

/// Validated work only. A plan grants no permission to access a mechanism.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Reply(usize),
    Ready,
    Motor(bool),
    Home,
    Seek(u32),
    Diagnostic,
    Format {
        first: u32,
        end  : u32,
    },
    Blocks {
        operation: BlockOp,
        first    : u32,
        end      : u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockOp {
    Read,
    Write,
    Verify,
}

/// Frozen presentation and geometry. No motor, position or sector ownership.
#[derive(Clone, Copy)]
pub struct Protocol {
    medium        : Medium,
    subclass      : FloppySubclass,
    report_formats: bool,
    track_blocks  : u8,
    track_count   : u16,
}

impl Protocol {
    pub fn new(
        subclass  : FloppySubclass,
        attachment: DriveAttachment,
        medium    : Medium,
    ) -> Result<Self, Sense> {
        let layout = medium.command_profile()?.layout;
        Ok(Self {
            medium,
            subclass,
            report_formats: attachment.report_formats,
            track_count   : layout.tracks(),
            track_blocks  : layout.track_sectors,
        })
    }

    pub fn track_blocks(&self) -> u8 {
        self.track_blocks
    }

    /// Control data only for a streaming caller. Block payload sizes are
    /// checked against the wrapper here and streamed separately by the owner.
    pub fn plan(
        &self,
        command  : &Command<'_>,
        data     : &mut [u8],
        sense    : Sense,
        protected: bool,
    ) -> Result<Plan, Sense> {
        let opcode = command.cdb.first().copied().ok_or(Sense::BAD_FIELD)?;

        if      self.subclass == FloppySubclass::Ufi
            &&  sense         != Sense::default()
            && !matches!(opcode, REQUEST_SENSE | INQUIRY | SEND_DIAGNOSTIC)
        {
            return Err(sense);
        }

        let ufi   = self.subclass == FloppySubclass::Ufi;
        let width = command_width(opcode, ufi)?;

        let raw = if ufi {
            command.cdb
        } else {
            super::floppy_capacity_cdb(command, self.medium)
        };

        let expected_width = if ufi { UFI_BYTES } else { width };

        if raw.len() != expected_width || raw[width..].iter().any(|&byte| byte != 0) {
            return Err(Sense::BAD_FIELD);
        }

        let     cdb   = &raw[..width];
        let     count =  u16::from_be_bytes([
                             raw.get(7).copied().unwrap_or(0),
                             raw.get(8).copied().unwrap_or(0),
                         ]);
        let mut reply =  [0; REPLY_BYTES];

        let operation = match cdb {
            [REZERO_UNIT, 0, 0, 0, 0, 0] => {
                no_data(command, data)?;
                return Ok(Plan::Home);
            }

            [SEEK_10, 0, _, _, _, _, 0, 0, 0, 0] => {
                no_data(command, data)?;
                let address = lba(cdb);

                if address >= self.medium.blocks() {
                    return Err(Sense::BAD_ADDRESS);
                }

                return Ok(Plan::Seek(address));
            }

            [START_STOP_UNIT, 0..=1, 0, 0, start @ 0..=1, 0] => {
                no_data(command, data)?;
                return Ok(Plan::Motor(*start == 1));
            }

            [PREVENT_ALLOW_REMOVAL, 0, 0, 0, 0, 0]
            | [SYNCHRONIZE_CACHE_10, 0, 0, 0, 0, 0, 0, 0, 0, 0] => {
                return no_data(command, data).map(Plan::Reply);
            }

            [SEND_DIAGNOSTIC, SELF_TEST, 0, 0, 0, 0] => {
                no_data(command, data)?;

                return Ok(Plan::Diagnostic);
            }

            [
                FORMAT_UNIT,
                FORMAT_WITH_DESCRIPTOR,
                cylinder,
                0,
                0..=1,
                0,
                0,
                0,
                FORMAT_LENGTH,
                0,
                0,
                0,
            ] => {
                expect_out(command, data, FORMAT_BYTES)?;
                return self.format(*cylinder, data, protected);
            }

            [MODE_SELECT_10, PAGE_FORMAT, 0, 0, 0, 0, 0, _, _, 0] => {
                expect_out(command, data, usize::from(count))?;
                self.select(data, protected, &mut reply)?;
                return Ok(Plan::Reply(data.len()));
            }

            [MODE_SENSE_10, 0, page, 0, 0, 0, 0, _, _, 0] => {
                self.mode(*page, protected, count, &mut reply)?
            }

            [MODE_SENSE_6, 0 | 8, page, 0, allocation, 0] => {
                self.mode(*page, protected, u16::MAX, &mut reply)?;
                let size = usize::from(reply[1]) + 2;
                reply.copy_within(HEADER..size, MODE_SHORT_HEADER);
                let short_size = size - HEADER + MODE_SHORT_HEADER;
                let header     = [(short_size - 1) as u8, reply[2], reply[3], 0];
                reply[..MODE_SHORT_HEADER].copy_from_slice(&header);
                Operation::Reply(short_size.min(usize::from(*allocation)))
            }

            [
                READ_10 | WRITE_10 | WRITE_AND_VERIFY_10 | VERIFY_10,
                0,
                _,
                _,
                _,
                _,
                0,
                _,
                _,
                0,
            ] => return self.blocks(command, data, protected, opcode, lba(cdb), u32::from(count)),

            [
                READ_12 | WRITE_12,
                0,
                _,
                _,
                _,
                _,
                high,
                mid,
                low,
                last,
                0,
                0,
            ] => {
                return self.blocks(
                    command,
                    data,
                    protected,
                    opcode,
                    lba(cdb),
                    u32::from_be_bytes([*high, *mid, *low, *last]),
                );
            }

            [READ_FORMAT_CAPACITIES, ..] if !self.report_formats => return Err(Sense::BAD_OPCODE),

            [READ_FORMAT_CAPACITIES, 0, 0, 0, 0, 0, 0, high, low, 0] => {
                super::format_capacities(self.medium, [*high, *low], &mut reply)?
            }

            [
                TEST_UNIT_READY | INQUIRY | REQUEST_SENSE | READ_CAPACITY_10,
                ..,
            ] => {
                if ufi {
                    super::prepare_ufi_read(raw, sense, self.medium, &mut reply)?
                } else {
                    super::prepare(cdb, sense, self.medium, &mut reply)?
                }
            }

            _ => return Err(Sense::BAD_FIELD),
        };

        let HostTransfer::In(length) = operation.transfer() else {
            no_data(command, data)?;
            return Ok(Plan::Ready);
        };
        let length = length as usize;

        if length == 0 {
            return no_data(command, data).map(Plan::Reply);
        }

        if     !matches!(command.transfer, HostTransfer::In(bytes) if bytes as usize == data.len())
            ||  data.len() < length
        {
            return Err(Sense::ABORTED);
        }

        data[..length].copy_from_slice(&reply[..length]);
        Ok(Plan::Reply(length))
    }

    fn mode(
        &self,
        page      : u8,
        protected : bool,
        allocation: u16,
        reply     : &mut [u8; REPLY_BYTES],
    ) -> Result<Operation, Sense> {
        let result = super::mode_sense(self.medium, page, allocation, reply)?;

        if !protected {
            reply[3] &= !WP
        }

        Ok(result)
    }

    fn select(
        &self,
        data     : &[u8],
        protected: bool,
        reply    : &mut [u8; REPLY_BYTES],
    ) -> Result<(), Sense> {
        if data.is_empty() {
            return Ok(());
        }

        let page = *data.get(HEADER).ok_or(Sense::BadParameter)?;
        self.mode(page, protected, u16::MAX, reply)
            .map_err(|_| Sense::BadParameter)?;
        let length = usize::from(reply[1]) + 2;
        reply[..HEADER].fill(0);

        if page >= ALL_PAGES || data != &reply[..length] {
            return Err(Sense::BadParameter);
        }

        Ok(())
    }

    fn format(&self, cylinder: u8, data: &[u8], protected: bool) -> Result<Plan, Sense> {
        const DISK     : u8 = 0xa0;
        const SIDE_ZERO: u8 = 0xb0;
        const SIDE_ONE : u8 = 0xb1;
        // FORMAT UNIT encodes the head in a single bit.
        const _: () = assert!(FloppyLayout::HEADS == 2);

        if protected {
            return Err(Sense::PROTECTED);
        }

        let &[0, options, 0, 8, msb, high, low, lsb, 0, 0, 2, 0] = data else {
            return Err(Sense::BadParameter);
        };

        if u32::from_be_bytes([msb, high, low, lsb]) != self.medium.blocks() {
            return Err(Sense::BadParameter);
        }

        let track_count = usize::from(self.track_count);
        let track       =
            usize::from(cylinder) * usize::from(FloppyLayout::HEADS) + usize::from(options & 1);

        let tracks = match options {
            DISK if cylinder == 0                       => 0..track_count,
            SIDE_ZERO | SIDE_ONE if track < track_count => track..track + 1,
            _                                           => return Err(Sense::BadParameter),
        };

        let first = tracks.start as u32 * u32::from(self.track_blocks);
        let end   = tracks.end as u32 * u32::from(self.track_blocks);

        Ok(Plan::Format { first, end })
    }

    fn blocks(
        &self,
        command  : &Command<'_>,
        data     : &[u8],
        protected: bool,
        opcode   : u8,
        start    : u32,
        count    : u32,
    ) -> Result<Plan, Sense> {
        if count == 0 {
            return no_data(command, data).map(Plan::Reply);
        }

        let capacity = self.medium.blocks();

        if start >= capacity || count > capacity - start {
            return Err(Sense::BAD_ADDRESS);
        }

        let size = count as usize * BLOCK;

        let write = matches!(opcode, WRITE_10 | WRITE_12 | WRITE_AND_VERIFY_10);

        let operation = if write {
            if protected {
                return Err(Sense::PROTECTED);
            }

            if command.transfer != HostTransfer::Out(size as u32) {
                return Err(Sense::ABORTED);
            }

            BlockOp::Write
        } else if opcode == VERIFY_10 {
            no_data(command, data)?;
            BlockOp::Verify
        } else {
            if command.transfer != HostTransfer::In(size as u32) {
                return Err(Sense::ABORTED);
            }

            BlockOp::Read
        };

        Ok(Plan::Blocks {
            operation,
            first: start,
            end  : start + count,
        })
    }
}

/// Synchronous reference backend for complete transfers.
pub struct RamFloppy<'a> {
    protocol : Protocol,
    lun      : u8,
    protected: bool,
    slots    : &'a mut [Sector],
    formatted: [bool; CommandProfile::MAX_TRACKS],
    sense    : Sense,
    motor    : bool,
    position : u32,
}

impl<'a> RamFloppy<'a> {
    pub(crate) fn new(
        subclass  : FloppySubclass,
        attachment: DriveAttachment,
        lun       : u8,
        medium    : Medium,
        protected : bool,
        slots     : &'a mut [Sector],
    ) -> Result<Self, Sense> {
        let protocol = Protocol::new(subclass, attachment, medium)?;
        slots.fill(Sector::EMPTY);
        Ok(Self {
            protocol,
            lun,
            protected,
            slots,
            formatted: [false; CommandProfile::MAX_TRACKS],
            sense    : Sense::default(),
            motor    : false,
            position : 0,
        })
    }

    pub fn motion(&self) -> (bool, u32) {
        (self.motor, self.position)
    }

    pub fn reset(&mut self) {
        self.motor = false;
        self.sense = Sense::default();
    }

    /// Host harness only. Supply all OUT bytes, or the entire declared IN
    /// buffer. Only the returned prefix is valid. No buffering across calls.
    pub fn execute(&mut self, command: &Command<'_>, data: &mut [u8]) -> Result<usize, Sense> {
        if command.lun != self.lun {
            return Err(Sense::BAD_FIELD);
        }

        let opcode = command.cdb.first().copied().ok_or(Sense::BAD_FIELD)?;

        let result = self
                         .protocol
                         .plan(command, data, self.sense, self.protected)
                         .and_then(|plan| self.apply(plan, data));

        match result {
            Err(error)                 => self.sense = error,
            Ok(_) if opcode != INQUIRY => self.sense = Sense::default(),
            _                          => {}
        }

        result
    }

    fn apply(&mut self, plan: Plan, data: &mut [u8]) -> Result<usize, Sense> {
        match plan {
            Plan::Reply(bytes)  => return Ok(bytes),
            Plan::Ready         => {}
            Plan::Motor(on)     => self.motor = on,
            Plan::Home          => self.seek(0),
            Plan::Seek(address) => self.seek(address),

            Plan::Diagnostic => {
                for sector in self.slots.iter().filter(|sector| sector.address.is_some()) {
                    sector.check()?;
                }
            }

            Plan::Format { first, end } => {
                let width  = u32::from(self.protocol.track_blocks());
                let tracks = (first / width) as usize..(end / width) as usize;

                for slot in self.slots.iter_mut() {
                    if slot
                        .address
                        .is_some_and(|address| (first..end).contains(&address))
                    {
                        slot.address = None;
                    }
                }

                self.formatted[tracks].fill(true);
                self.seek(first);
                return Ok(FORMAT_BYTES);
            }

            Plan::Blocks {
                operation,
                first,
                end,
            } => return self.blocks(operation, first..end, data),
        }

        Ok(0)
    }

    fn seek(&mut self, position: u32) {
        self.motor    = true;
        self.position = position;
    }

    fn read(&self, address: u32, block: &mut [u8; BLOCK]) -> Result<(), Sense> {
        if let Some(slot) = self.slots.iter().find(|slot| slot.address == Some(address)) {
            slot.check()?;
            *block = slot.bytes;
        } else if self.formatted[(address / u32::from(self.protocol.track_blocks)) as usize] {
            block.fill(ERASED);
        } else {
            self.protocol.medium.synthetic_sector(address, block)?;
        }

        Ok(())
    }

    fn blocks(
        &mut self,
        operation: BlockOp,
        range    : core::ops::Range<u32>,
        data     : &mut [u8],
    ) -> Result<usize, Sense> {
        let start = range.start;
        let count = range.end - start;

        if operation != BlockOp::Verify && data.len() != count as usize * BLOCK {
            return Err(Sense::ABORTED);
        }

        let write = operation == BlockOp::Write;

        if write {
            // Reserve the full range before changing any byte, including rewrites.
            let available =
                self
                    .slots
                    .iter()
                    .filter(|slot| slot.address.is_none_or(|address| range.contains(&address)))
                    .count();

            if available < count as usize {
                return Err(Sense::WRITE_ERROR);
            }
        }

        self.seek(start);
        let mut block = [0; BLOCK];

        for (index, address) in range.enumerate() {
            if operation == BlockOp::Verify {
                self.read(address, &mut block)?;
                continue;
            }

            let buffer = &mut data[index * BLOCK..(index + 1) * BLOCK];

            if write {
                let target =
                    self
                        .slots
                        .iter()
                        .position(|slot| slot.address == Some(address))
                        .or_else(|| self.slots.iter().position(|slot| slot.address.is_none()))
                        .ok_or(Sense::WRITE_ERROR)?;
                let slot   = &mut self.slots[target];
                slot.address = Some(address);
                slot.crc     = checksum(buffer);
                slot.bytes.copy_from_slice(buffer);
                // Always verify writes in this profile, even ordinary WRITE_10.
                self.read(address, &mut block)?;
                compare(&block, buffer)?;
            } else {
                self.read(address, &mut block)?;
                buffer.copy_from_slice(&block);
            }
        }

        Ok(data.len())
    }
}

fn compare(actual: &[u8], expected: &[u8]) -> Result<(), Sense> {
    if actual != expected {
        return Err(Sense::Miscompare);
    }

    Ok(())
}

fn lba(cdb: &[u8]) -> u32 {
    u32::from_be_bytes([cdb[2], cdb[3], cdb[4], cdb[5]])
}

fn no_data(command: &Command<'_>, data: &[u8]) -> Result<usize, Sense> {
    if command.transfer != HostTransfer::None || !data.is_empty() {
        return Err(Sense::ABORTED);
    }

    Ok(0)
}

fn expect_out(command: &Command<'_>, data: &[u8], size: usize) -> Result<(), Sense> {
    if size == 0 {
        return no_data(command, data).map(|_| ());
    }

    if command.transfer != HostTransfer::Out(size as u32) || data.len() != size {
        return Err(Sense::ABORTED);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readback_and_self_test_detect_corruption() {
        assert_eq!(compare(&[1], &[2]), Err(Sense::Miscompare));
        let mut slots = [Sector::EMPTY];
        let mut drive = RamFloppy::new(
                            FloppySubclass::Scsi,
                            DriveAttachment {
                                report_formats: true,
                            },
                            0,
                            Medium::Synthetic720,
                            false,
                            &mut slots,
                        )
                        .unwrap();
        let mut command = Command {
            tag     : [0; 4],
            lun     : 0,
            cdb     : &[WRITE_AND_VERIFY_10, 0, 0, 0, 0, 0, 0, 0, 1, 0],
            transfer: HostTransfer::Out(BLOCK as u32),
        };
        drive.execute(&command, &mut [0; BLOCK]).unwrap();
        drive.slots[0].bytes[0] ^= 1;
        command.transfer = HostTransfer::None;

        for cdb in [
            &[VERIFY_10, 0, 0, 0, 0, 0, 0, 0, 1, 0][..],
            &[SEND_DIAGNOSTIC, SELF_TEST, 0, 0, 0, 0],
        ] {
            command.cdb = cdb;
            assert_eq!(drive.execute(&command, &mut []), Err(Sense::Unreadable));
        }
    }
}

#[cfg(test)]
#[path = "../tests/commands/floppy.rs"]
mod vectors;
