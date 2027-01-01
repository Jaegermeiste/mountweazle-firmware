// SPDX-License-Identifier: MIT
//! One mounted medium per connector. Backend calls never control the bus.
//! The engine keeps the same request and buffer until completion or cancel.
use core::task::Poll;
use mountweazle_core::{
    record::checksum,
    scsi::{BLOCK, Medium, Sense},
};
pub type Block = [u8; BLOCK];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Read(u32),
    Write(u32),
    Verify(u32),
    FormatTrack(u32),
    Diagnostic,
}

/// A backend represents one insertion. A replacement requires fresh binding.
/// Poll must be bounded. Pending may retain private progress but cannot retain
/// the caller's block. Abort releases outstanding work, never promises rollback.
pub trait Media {
    fn medium(&self) -> Medium;
    fn generation(&self) -> u64;
    fn reserve(&self, first: u32, end: u32) -> Result<(), Sense>;
    fn poll(&mut self, work: Work, block: &mut Block) -> Poll<Result<(), Sense>>;
    fn abort(&mut self);
}

/// Caller-owned sparse overlay. A missing sector reads the original image
/// or the fill byte of its last track format.
#[derive(Clone, Copy)]
pub struct Slot {
    address: Option<u32>,
    bytes: Block,
    crc: u32,
}
impl Slot {
    pub const EMPTY: Self = Self {
        address: None,
        bytes: [0; BLOCK],
        crc: 0,
    };
    fn verify(&self, expected: &Block) -> Result<(), Sense> {
        if self.checked()? != expected {
            return Err(Sense::Miscompare);
        }
        Ok(())
    }
    fn checked(&self) -> Result<&Block, Sense> {
        if checksum(&self.bytes) != self.crc {
            return Err(Sense::Unreadable);
        }
        Ok(&self.bytes)
    }
}

pub struct Disk<'a> {
    medium: Medium,
    generation: u64,
    slots: &'a mut [Slot],
    formatted: [bool; 160],
}

impl<'a> Disk<'a> {
    pub fn new(medium: Medium, generation: u64, slots: &'a mut [Slot]) -> Result<Self, Sense> {
        if !matches!(medium, Medium::Synthetic720 | Medium::Synthetic1440) {
            return Err(Sense::BAD_FIELD);
        }
        slots.fill(Slot::EMPTY);
        Ok(Self {
            medium,
            generation,
            slots,
            formatted: [false; 160],
        })
    }

    fn execute(&mut self, work: Work, block: &mut Block) -> Result<(), Sense> {
        let capacity = self.medium.blocks();
        let width = capacity / 160;
        let address = match work {
            Work::Diagnostic => {
                for slot in self.slots.iter().filter(|slot| slot.address.is_some()) {
                    slot.checked()?;
                }
                return Ok(());
            }
            Work::FormatTrack(address)
            | Work::Write(address)
            | Work::Read(address)
            | Work::Verify(address) => address,
        };
        if address >= capacity {
            return Err(Sense::BAD_ADDRESS);
        }
        let track = (address / width) as usize;
        if matches!(work, Work::FormatTrack(_)) {
            if !address.is_multiple_of(width) {
                return Err(Sense::BadParameter);
            }
            self.formatted[track] = true;
            for slot in self.slots.iter_mut() {
                if slot
                    .address
                    .is_some_and(|lba| lba / width == address / width)
                {
                    slot.address = None;
                }
            }
            return Ok(());
        }
        let found = self
            .slots
            .iter()
            .position(|slot| slot.address == Some(address));
        if matches!(work, Work::Write(_)) {
            let index = found
                .or_else(|| self.slots.iter().position(|slot| slot.address.is_none()))
                .ok_or(Sense::WRITE_ERROR)?;
            let slot = &mut self.slots[index];
            slot.bytes.copy_from_slice(block);
            slot.address = Some(address);
            slot.crc = checksum(block);
            slot.verify(block)?;
        } else if let Some(index) = found {
            block.copy_from_slice(self.slots[index].checked()?);
        } else if self.formatted[track] {
            block.fill(0xf6);
        } else {
            self.medium.synthetic_sector(address, block)?;
        }
        Ok(())
    }
}
impl Media for Disk<'_> {
    fn medium(&self) -> Medium {
        self.medium
    }
    fn generation(&self) -> u64 {
        self.generation
    }
    fn reserve(&self, first: u32, end: u32) -> Result<(), Sense> {
        let available = self
            .slots
            .iter()
            .filter(|slot| slot.address.is_none_or(|lba| (first..end).contains(&lba)))
            .count();
        if first >= end || end > self.medium.blocks() || available < (end - first) as usize {
            return Err(Sense::WRITE_ERROR);
        }
        Ok(())
    }
    fn poll(&mut self, work: Work, block: &mut Block) -> Poll<Result<(), Sense>> {
        Poll::Ready(self.execute(work, block))
    }
    fn abort(&mut self) {}
}

#[cfg(test)]
#[path = "../tests/simulation/media_unit.rs"]
mod tests;
