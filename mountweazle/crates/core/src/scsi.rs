// SPDX-License-Identifier: MIT
//! M1 transparent SCSI planner. All media are synthetic in this milestone.
use crate::bot::HostTransfer;

pub const BLOCK: usize = 512;
#[derive(Clone, Copy)]
pub enum Medium {
    Scratch,
    Diagnostic,
    Synthetic1440,
    Synthetic720,
}
impl Medium {
    pub const fn blocks(self) -> u32 {
        match self {
            Self::Scratch => 2,
            Self::Diagnostic => crate::diagnostic_disk::DISK_SECTORS,
            Self::Synthetic1440 => 2880,
            Self::Synthetic720 => 1440,
        }
    }
    pub const fn floppy(self) -> bool {
        matches!(self, Self::Synthetic1440 | Self::Synthetic720)
    }
    /// Generate one sector of an empty, write-protected IBM PC FAT12 fixture.
    pub fn synthetic_sector(self, lba: u32, out: &mut [u8; BLOCK]) -> Result<(), Sense> {
        if !self.floppy() || lba >= self.blocks() {
            return Err(Sense::BAD_ADDRESS);
        }
        let hd = matches!(self, Self::Synthetic1440);
        let fat = if hd { 9 } else { 3 };
        let media = if hd { 0xf0 } else { 0xf9 };
        out.fill(0);
        if lba == 0 {
            out[..3].copy_from_slice(&[0xeb, 0x3c, 0x90]);
            out[3..11].copy_from_slice(b"MW TEST ");
            out[11..13].copy_from_slice(&512u16.to_le_bytes());
            out[13] = if hd { 1 } else { 2 };
            out[14] = 1;
            out[16] = 2;
            out[17] = if hd { 224 } else { 112 };
            out[19..21].copy_from_slice(&(self.blocks() as u16).to_le_bytes());
            out[21] = media;
            out[22] = fat;
            out[24] = if hd { 18 } else { 9 };
            out[26] = 2;
            out[38] = 0x29;
            out[39] = if hd { 1 } else { 2 };
            out[43..54].copy_from_slice(b"MW RAM TEST");
            out[54..62].copy_from_slice(b"FAT12   ");
            out[510..].copy_from_slice(&[0x55, 0xaa]);
        } else if lba == 1 || lba == 1 + u32::from(fat) {
            out[..3].copy_from_slice(&[media, 0xff, 0xff]);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Sense {
    key: u8,
    asc: u8,
}

impl Sense {
    pub const WRITE_ERROR: Self = Self { key: 3, asc: 0x0c };
    pub const PROTECTED: Self = Self { key: 7, asc: 0x27 };
    pub const BAD_OPCODE: Self = Self { key: 5, asc: 0x20 };
    pub const BAD_FIELD: Self = Self { key: 5, asc: 0x24 };
    pub const BAD_ADDRESS: Self = Self { key: 5, asc: 0x21 };
    pub const ABORTED: Self = Self { key: 0xb, asc: 0 };
}

pub enum Operation {
    Ready,
    Reply(usize),
    Sense(usize),
    Read { start: usize, bytes: usize },
    Write { start: usize, bytes: usize },
}

impl Operation {
    pub fn transfer(&self) -> HostTransfer {
        match *self {
            Self::Ready => HostTransfer::None,
            Self::Reply(n) | Self::Sense(n) | Self::Read { bytes: n, .. } => {
                HostTransfer::In(n as u32)
            }
            Self::Write { bytes, .. } => HostTransfer::Out(bytes as u32),
        }
    }
}

/// Only accept supported CDB sizes and field values. All offsets are checked
/// against the synthetic medium before indexing. Allocation lengths truncate replies.
pub fn prepare(
    cdb: &[u8],
    sense: Sense,
    medium: Medium,
    reply: &mut [u8; 36],
) -> Result<Operation, Sense> {
    let blocks = medium.blocks();
    reply.fill(0);
    match cdb {
        [0, 0, 0, 0, 0, 0] => Ok(Operation::Ready),
        [0x12, 0, 0, hi, lo, 0] => {
            reply[..5].copy_from_slice(&[0, 0, 5, 2, 31]);
            reply[8..16].copy_from_slice(b"MW TEST ");
            if medium.floppy() {
                reply[1] = 0x80;
            }
            reply[16..32].copy_from_slice(match medium {
                Medium::Diagnostic => b"DIAGNOSTIC RAM  ",
                Medium::Scratch => b"RAM SCRATCH     ",
                Medium::Synthetic1440 => b"SYNTHETIC 1.44M ",
                Medium::Synthetic720 => b"SYNTHETIC 720K  ",
            });
            reply[32..36].copy_from_slice(b"0001");
            Ok(Operation::Reply(
                usize::from(u16::from_be_bytes([*hi, *lo])).min(36),
            ))
        }
        [3, 0, 0, 0, alloc, 0] => {
            reply[0] = 0x70;
            reply[2] = sense.key;
            reply[7] = 10;
            reply[12] = sense.asc;
            Ok(Operation::Sense(usize::from(*alloc).min(18)))
        }
        [0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0] => {
            reply[..4].copy_from_slice(&(blocks - 1).to_be_bytes());
            reply[4..8].copy_from_slice(&(BLOCK as u32).to_be_bytes());
            Ok(Operation::Reply(8))
        }
        [op @ (0x28 | 0x2a), 0, a, b, c, d, 0, hi, lo, 0] => {
            let lba = u32::from_be_bytes([*a, *b, *c, *d]);
            let count = u32::from(u16::from_be_bytes([*hi, *lo]));
            if count == 0 {
                return Ok(Operation::Ready);
            }
            if lba >= blocks || count > blocks - lba {
                return Err(Sense::BAD_ADDRESS);
            }
            if *op == 0x2a && medium.floppy() {
                return Err(Sense::PROTECTED);
            }
            let start = lba as usize * BLOCK;
            let bytes = count as usize * BLOCK;
            Ok(if *op == 0x28 {
                Operation::Read { start, bytes }
            } else {
                Operation::Write { start, bytes }
            })
        }
        [0 | 0x12 | 3 | 0x25 | 0x28 | 0x2a, ..] => Err(Sense::BAD_FIELD),
        _ => Err(Sense::BAD_OPCODE),
    }
}

/// Isolated UFI 1.0 capacity/read experiment for a single synthetic LUN.
/// Dispatch by subclass, never by guessing from the CDB length. No formatting,
/// alternate geometries, or writable media. See section 4.10, tables 29–33.
pub fn prepare_ufi_read(
    cdb: &[u8],
    medium: Medium,
    reply: &mut [u8; 36],
) -> Result<Operation, Sense> {
    reply.fill(0);
    if !medium.floppy() || cdb.len() != 12 {
        return Err(Sense::BAD_FIELD);
    }
    match cdb {
        [0x23, 0, 0, 0, 0, 0, 0, hi, lo, 0, 0, 0] => {
            reply[3] = 8;
            reply[4..8].copy_from_slice(&medium.blocks().to_be_bytes());
            reply[8] = 2; // current formatted medium
            reply[10..12].copy_from_slice(&(BLOCK as u16).to_be_bytes());
            Ok(Operation::Reply(
                usize::from(u16::from_be_bytes([*hi, *lo])).min(12),
            ))
        }
        [0x25 | 0x28, .., 0, 0] => prepare(&cdb[..10], Sense::default(), medium, reply),
        [0x23 | 0x25 | 0x28, ..] => Err(Sense::BAD_FIELD),
        _ => Err(Sense::BAD_OPCODE),
    }
}
