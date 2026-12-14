// SPDX-License-Identifier: MIT
//! Single-LUN, transparent-SCSI host fixture. No block-device or USB APIs.
use mountweazle_core::bot::HostTransfer;

pub const BLOCK: usize = 512;
pub const CAPACITY: usize = 2 * BLOCK;

#[derive(Clone, Copy, Default)]
pub struct Sense {
    key: u8,
    asc: u8,
}

impl Sense {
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
pub fn prepare(cdb: &[u8], sense: Sense, reply: &mut [u8; 36]) -> Result<Operation, Sense> {
    reply.fill(0);
    match cdb {
        [0, 0, 0, 0, 0, 0] => Ok(Operation::Ready),
        [0x12, 0, 0, hi, lo, 0] => {
            reply[..5].copy_from_slice(&[0, 0, 5, 2, 31]);
            reply[8..16].copy_from_slice(b"MW TEST ");
            reply[16..32].copy_from_slice(b"RAM SCRATCH     ");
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
            reply[..4].copy_from_slice(&((CAPACITY / BLOCK - 1) as u32).to_be_bytes());
            reply[4..8].copy_from_slice(&(BLOCK as u32).to_be_bytes());
            Ok(Operation::Reply(8))
        }
        [op @ (0x28 | 0x2a), 0, a, b, c, d, 0, hi, lo, 0] => {
            let lba = u32::from_be_bytes([*a, *b, *c, *d]);
            let count = u32::from(u16::from_be_bytes([*hi, *lo]));
            let blocks = (CAPACITY / BLOCK) as u32;
            if count == 0 {
                return Ok(Operation::Ready);
            }
            if lba >= blocks || count > blocks - lba {
                return Err(Sense::BAD_ADDRESS);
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
