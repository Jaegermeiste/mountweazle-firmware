// SPDX-License-Identifier: MIT
//! M1 complete-transfer simulator. UFI 1.0 §§3–5 and a restricted SCSI
//! profile. No target pointers, USB acknowledgements or physical operations.
//! One instance per attached floppy. Drop incomplete OUT data on reset.
use super::{BLOCK, DriveAttachment, Medium, Operation, REPLY_BYTES, Sense};
use crate::{
    bot::{Command, HostTransfer},
    record::checksum,
    settings::FloppySubclass,
};

const READY: u8 = 0;
const REZERO: u8 = 1;
const REQUEST_SENSE: u8 = 3;
const FORMAT: u8 = 4;
const INQUIRY: u8 = 0x12;
const MODE_SHORT: u8 = 0x1a;
const MOTOR: u8 = 0x1b;
const DIAGNOSTIC: u8 = 0x1d;
const REMOVAL: u8 = 0x1e;
const FORMATS: u8 = 0x23;
const CAPACITY: u8 = 0x25;
const READ: u8 = 0x28;
const WRITE: u8 = 0x2a;
const SEEK: u8 = 0x2b;
const WRITE_VERIFY: u8 = 0x2e;
const VERIFY: u8 = 0x2f;
const SYNC: u8 = 0x35;
const SELECT: u8 = 0x55;
const MODE: u8 = 0x5a;
const READ_LONG: u8 = 0xa8;
const WRITE_LONG: u8 = 0xaa;
const UFI_BYTES: usize = 12;
const CYLINDERS: usize = 80;
const HEADS: usize = 2;
const TRACKS: usize = CYLINDERS * HEADS;
const FORMAT_WITH_DESCRIPTOR: u8 = 0x17;
const FORMAT_LENGTH: u8 = 12;
const PAGE_FORMAT: u8 = 0x10;
const SELF_TEST: u8 = 4;
const ALL_PAGES: u8 = 0x3f;
const MODE_SHORT_HEADER: usize = 4;
const ERASED: u8 = 0xf6;
const FORMAT_BYTES: usize = FORMAT_LENGTH as usize;
const HEADER: usize = 8;
const WP: u8 = 0x80;
const BAD_LIST: Sense = Sense { key: 5, asc: 0x26 };
const UNREADABLE: Sense = Sense { key: 3, asc: 0x11 };
const MISMATCH: Sense = Sense {
    key: 0x0e,
    asc: 0x1d,
};

/// Caller supplies a fixed slice. No eviction or writeback.
#[derive(Clone, Copy)]
pub struct Sector {
    address: Option<u32>,
    bytes: [u8; BLOCK],
    crc: u32,
}
impl Sector {
    pub const EMPTY: Self = Self {
        address: None,
        bytes: [0; BLOCK],
        crc: 0,
    };
    fn check(&self) -> Result<(), Sense> {
        if checksum(&self.bytes) != self.crc {
            return Err(UNREADABLE);
        }
        Ok(())
    }
}

pub struct RamFloppy<'a> {
    medium: Medium,
    subclass: FloppySubclass,
    lun: u8,
    report_formats: bool,
    protected: bool,
    slots: &'a mut [Sector],
    formatted: [bool; TRACKS],
    track_blocks: u32,
    sense: Sense,
    motor: bool,
    position: u32,
}

impl<'a> RamFloppy<'a> {
    pub(crate) fn new(
        subclass: FloppySubclass,
        attachment: DriveAttachment,
        lun: u8,
        medium: Medium,
        protected: bool,
        slots: &'a mut [Sector],
    ) -> Result<Self, Sense> {
        if !matches!(medium, Medium::Synthetic720 | Medium::Synthetic1440) {
            return Err(Sense::BAD_FIELD);
        }
        slots.fill(Sector::EMPTY);
        Ok(Self {
            medium,
            subclass,
            lun,
            report_formats: attachment.report_formats,
            protected,
            slots,
            formatted: [false; TRACKS],
            track_blocks: medium.blocks() / TRACKS as u32,
            sense: Sense::default(),
            motor: false,
            position: 0,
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
        if self.subclass == FloppySubclass::Ufi
            && self.sense != Sense::default()
            && !matches!(opcode, REQUEST_SENSE | INQUIRY | DIAGNOSTIC)
        {
            return Err(self.sense);
        }
        let result = self.dispatch(command, data, opcode);
        match result {
            Err(error) => self.sense = error,
            Ok(_) if opcode != INQUIRY => self.sense = Sense::default(),
            _ => {}
        }
        result
    }

    fn dispatch(
        &mut self,
        command: &Command<'_>,
        data: &mut [u8],
        opcode: u8,
    ) -> Result<usize, Sense> {
        let ufi = self.subclass == FloppySubclass::Ufi;
        let width = match opcode {
            READY | REZERO | REQUEST_SENSE | INQUIRY | MOTOR | DIAGNOSTIC | REMOVAL => 6,
            MODE_SHORT if !ufi => 6,
            FORMATS | CAPACITY | READ | WRITE | SEEK | WRITE_VERIFY | VERIFY | SELECT | MODE => 10,
            SYNC if !ufi => 10,
            // USB floppy descriptor form on both profiles. No implicit SBC format.
            FORMAT | READ_LONG | WRITE_LONG => 12,
            _ => return Err(Sense::BAD_OPCODE),
        };
        let raw = if ufi {
            command.cdb
        } else {
            super::floppy_capacity_cdb(command, self.medium)
        };
        let expected_width = if ufi { UFI_BYTES } else { width };
        if raw.len() != expected_width || raw[width..].iter().any(|&byte| byte != 0) {
            return Err(Sense::BAD_FIELD);
        }
        let cdb = &raw[..width];
        let count = u16::from_be_bytes([
            raw.get(7).copied().unwrap_or(0),
            raw.get(8).copied().unwrap_or(0),
        ]);
        let mut reply = [0; REPLY_BYTES];
        let operation = match cdb {
            [REZERO, 0, 0, 0, 0, 0] => {
                no_data(command, data)?;
                self.seek(0);
                return Ok(0);
            }
            [SEEK, 0, _, _, _, _, 0, 0, 0, 0] => {
                no_data(command, data)?;
                let address = lba(cdb);
                if address >= self.medium.blocks() {
                    return Err(Sense::BAD_ADDRESS);
                }
                self.seek(address);
                return Ok(0);
            }
            [MOTOR, 0..=1, 0, 0, start @ 0..=1, 0] => {
                no_data(command, data)?;
                self.motor = *start == 1;
                return Ok(0);
            }
            [REMOVAL, 0, 0, 0, 0, 0] | [SYNC, 0, 0, 0, 0, 0, 0, 0, 0, 0] => {
                return no_data(command, data);
            }
            [DIAGNOSTIC, SELF_TEST, 0, 0, 0, 0] => {
                no_data(command, data)?;
                for sector in self.slots.iter().filter(|sector| sector.address.is_some()) {
                    sector.check()?
                }
                return Ok(0);
            }
            [
                FORMAT,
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
                self.format(*cylinder, data)?;
                return Ok(FORMAT_BYTES);
            }
            [SELECT, PAGE_FORMAT, 0, 0, 0, 0, 0, _, _, 0] => {
                expect_out(command, data, usize::from(count))?;
                self.select(data, &mut reply)?;
                return Ok(data.len());
            }
            [MODE, 0, page, 0, 0, 0, 0, _, _, 0] => self.mode(*page, count, &mut reply)?,
            [MODE_SHORT, 0 | 8, page, 0, allocation, 0] => {
                self.mode(*page, u16::MAX, &mut reply)?;
                let size = usize::from(reply[1]) + 2;
                reply.copy_within(HEADER..size, MODE_SHORT_HEADER);
                let short_size = size - HEADER + MODE_SHORT_HEADER;
                let header = [(short_size - 1) as u8, reply[2], reply[3], 0];
                reply[..MODE_SHORT_HEADER].copy_from_slice(&header);
                Operation::Reply(short_size.min(usize::from(*allocation)))
            }
            [
                READ | WRITE | WRITE_VERIFY | VERIFY,
                0,
                _,
                _,
                _,
                _,
                0,
                _,
                _,
                0,
            ] => return self.blocks(command, data, opcode, lba(cdb), u32::from(count)),
            [
                READ_LONG | WRITE_LONG,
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
                    opcode,
                    lba(cdb),
                    u32::from_be_bytes([*high, *mid, *low, *last]),
                );
            }
            [FORMATS, ..] if !self.report_formats => return Err(Sense::BAD_OPCODE),
            [FORMATS, 0, 0, 0, 0, 0, 0, high, low, 0] => {
                super::format_capacities(self.medium, [*high, *low], &mut reply)?
            }
            [READY | INQUIRY | REQUEST_SENSE | CAPACITY, ..] => {
                if ufi {
                    super::prepare_ufi_read(raw, self.sense, self.medium, &mut reply)?
                } else {
                    super::prepare(cdb, self.sense, self.medium, &mut reply)?
                }
            }
            _ => return Err(Sense::BAD_FIELD),
        };
        let HostTransfer::In(length) = operation.transfer() else {
            return no_data(command, data);
        };
        let length = length as usize;
        if length == 0 {
            return no_data(command, data);
        }
        if !matches!(command.transfer, HostTransfer::In(bytes) if bytes as usize == data.len())
            || data.len() < length
        {
            return Err(Sense::ABORTED);
        }
        data[..length].copy_from_slice(&reply[..length]);
        Ok(length)
    }
    fn mode(
        &self,
        page: u8,
        allocation: u16,
        reply: &mut [u8; REPLY_BYTES],
    ) -> Result<Operation, Sense> {
        let result = super::mode_sense(self.medium, page, allocation, reply)?;
        if !self.protected {
            reply[3] &= !WP
        }
        Ok(result)
    }
    fn select(&self, data: &[u8], reply: &mut [u8; REPLY_BYTES]) -> Result<(), Sense> {
        if data.is_empty() {
            return Ok(());
        }
        let page = *data.get(HEADER).ok_or(BAD_LIST)?;
        self.mode(page, u16::MAX, reply).map_err(|_| BAD_LIST)?;
        let length = usize::from(reply[1]) + 2;
        reply[..HEADER].fill(0);
        if page >= ALL_PAGES || data != &reply[..length] {
            return Err(BAD_LIST);
        }
        Ok(())
    }
    fn seek(&mut self, position: u32) {
        self.motor = true;
        self.position = position;
    }

    fn format(&mut self, cylinder: u8, data: &[u8]) -> Result<(), Sense> {
        const DISK: u8 = 0xa0;
        const SIDE_ZERO: u8 = 0xb0;
        const SIDE_ONE: u8 = 0xb1;
        if self.protected {
            return Err(Sense::PROTECTED);
        }
        let &[0, options, 0, 8, msb, high, low, lsb, 0, 0, 2, 0] = data else {
            return Err(BAD_LIST);
        };
        if u32::from_be_bytes([msb, high, low, lsb]) != self.medium.blocks() {
            return Err(BAD_LIST);
        }
        let track = usize::from(cylinder) * HEADS + usize::from(options & 1);
        let tracks = match options {
            DISK if cylinder == 0 => 0..TRACKS,
            SIDE_ZERO | SIDE_ONE if track < TRACKS => track..track + 1,
            _ => return Err(BAD_LIST),
        };
        let first = tracks.start as u32 * self.track_blocks;
        let end = tracks.end as u32 * self.track_blocks;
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
        Ok(())
    }
    fn read(&self, address: u32, block: &mut [u8; BLOCK]) -> Result<(), Sense> {
        if let Some(slot) = self.slots.iter().find(|slot| slot.address == Some(address)) {
            slot.check()?;
            *block = slot.bytes;
        } else if self.formatted[(address / self.track_blocks) as usize] {
            block.fill(ERASED);
        } else {
            self.medium.synthetic_sector(address, block)?;
        }
        Ok(())
    }
    fn blocks(
        &mut self,
        command: &Command<'_>,
        data: &mut [u8],
        opcode: u8,
        start: u32,
        count: u32,
    ) -> Result<usize, Sense> {
        if count == 0 {
            return no_data(command, data);
        }
        let capacity = self.medium.blocks();
        if start >= capacity || count > capacity - start {
            return Err(Sense::BAD_ADDRESS);
        }
        let size = count as usize * BLOCK;
        let range = start..start + count;
        let write = matches!(opcode, WRITE | WRITE_LONG | WRITE_VERIFY);
        if write {
            if self.protected {
                return Err(Sense::PROTECTED);
            }
            expect_out(command, data, size)?;
            // Reserve the full range before changing any byte, including rewrites.
            let available = self
                .slots
                .iter()
                .filter(|slot| slot.address.is_none_or(|address| range.contains(&address)))
                .count();
            if available < count as usize {
                return Err(Sense::WRITE_ERROR);
            }
        } else if opcode == VERIFY {
            no_data(command, data)?;
        } else if command.transfer != HostTransfer::In(size as u32) || data.len() != size {
            return Err(Sense::ABORTED);
        }
        self.seek(start);
        let mut block = [0; BLOCK];
        for (index, address) in range.enumerate() {
            if opcode == VERIFY {
                self.read(address, &mut block)?;
                continue;
            }
            let buffer = &mut data[index * BLOCK..(index + 1) * BLOCK];
            if write {
                let target = self
                    .slots
                    .iter()
                    .position(|slot| slot.address == Some(address))
                    .or_else(|| self.slots.iter().position(|slot| slot.address.is_none()))
                    .ok_or(Sense::WRITE_ERROR)?;
                let slot = &mut self.slots[target];
                slot.address = Some(address);
                slot.crc = checksum(buffer);
                slot.bytes.copy_from_slice(buffer);
                // Always verify writes in this profile, even ordinary WRITE.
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
        return Err(MISMATCH);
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
        assert_eq!(compare(&[1], &[2]), Err(MISMATCH));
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
            tag: [0; 4],
            lun: 0,
            cdb: &[WRITE_VERIFY, 0, 0, 0, 0, 0, 0, 0, 1, 0],
            transfer: HostTransfer::Out(BLOCK as u32),
        };
        drive.execute(&command, &mut [0; BLOCK]).unwrap();
        drive.slots[0].bytes[0] ^= 1;
        command.transfer = HostTransfer::None;
        for cdb in [
            &[VERIFY, 0, 0, 0, 0, 0, 0, 0, 1, 0][..],
            &[DIAGNOSTIC, SELF_TEST, 0, 0, 0, 0],
        ] {
            command.cdb = cdb;
            assert_eq!(drive.execute(&command, &mut []), Err(UNREADABLE));
        }
    }
}

#[cfg(test)]
#[path = "../tests/commands/floppy.rs"]
mod vectors;
