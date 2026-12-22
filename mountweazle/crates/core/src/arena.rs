// SPDX-License-Identifier: MIT
//! Host-testable upper SRAM partition for the AT32F403A application.
//! The platform must supply an exclusive window with the stated physical base.
//! No code here maps hardware, changes SRAM options or starts DMA.

pub const AT32F403A_SERIES : u8    = 0x07;
pub const EXTENDED_SRAM_KIB: u32   = 224;
pub const SRAM_BASE        : u32   = 0x2000_0000;
    const MIN_STATIC       : u32   = SRAM_BASE + 8 + 512 + 1024; // aligned flag and both stacks
    const STATIC_LIMIT     : u32   = SRAM_BASE + 32 * 1024;
pub const STREAM_BYTES     : u32   = 128 * 1024;

/// First byte above the worst-case static region and full legacy stream ring.
pub const BASE             : u32   = STATIC_LIMIT + STREAM_BYTES;
/// Capacity in bytes for the extended 224 KiB configuration.
pub const CAPACITY         : usize = (SRAM_BASE + EXTENDED_SRAM_KIB * 1024 - BASE) as usize;

/// Snapshot from MCU identification, linker symbols and the actual ring setup.
#[derive(Clone, Copy)]
pub struct Layout {
    pub series    : u8,
    pub sram_kib  : u32,
    pub bss_end   : u32,
    pub ring_start: u32,
    pub ring_bytes: u32,
}

/// Exclusive, one-way partitioning of a caller-owned window during setup.
/// A new partitioning requires regaining exclusive access to the whole window.
pub struct Arena<'a> {
    free: &'a mut [u8],
}

impl<'a> Arena<'a> {
    /// Accept only the stock application layout with the full legacy ring.
    /// The caller must exclude all other owners, including DMA, for this lifetime.
    pub fn new(layout: Layout, base: u32, window: &'a mut [u8]) -> Option<Self> {
        // AT32F403A series byte from inc/mcu/at32/f4.h.
        if layout.series != AT32F403A_SERIES || layout.sram_kib != EXTENDED_SRAM_KIB {
            return None;
        }

        if     !(MIN_STATIC..=STATIC_LIMIT).contains(&layout.bss_end)
            || !layout.bss_end.is_multiple_of(4)
            ||  layout.ring_start                                 != layout.bss_end
            ||  layout.ring_bytes                                 != STREAM_BYTES
            ||  layout.ring_start.checked_add(layout.ring_bytes)? >  BASE
            ||  base                                              != BASE
            ||  window.len()                                      != CAPACITY
        {
            return None;
        }

        // Host tests model addresses. The embedded slice must actually start there.
        #[cfg(target_os = "none")]
        if window.as_ptr().addr() != BASE as usize {
            return None;
        }

        Some(Self { free: window })
    }

    /// Unassigned bytes, including any padding needed by the next request.
    pub fn remaining(&self) -> usize {
        self.free.len()
    }

    /// Reserve disjoint bytes aligned in the physical address space.
    /// Reject empty, overflowing or oversized requests without consuming space.
    /// Returned storage may contain old data. Initialize before exposing it.
    pub fn reserve(&mut self, bytes: usize, alignment: usize) -> Option<&'a mut [u8]> {
        if bytes == 0 || !alignment.is_power_of_two() || alignment > CAPACITY {
            return None;
        }

        let used    = CAPACITY - self.remaining();
        let padding = used.wrapping_neg() & (alignment - 1);
        let end     = padding.checked_add(bytes)?;

        if end > self.remaining() {
            return None;
        }

        let (reserved, free) = core::mem::take(&mut self.free).split_at_mut(end);
        self.free = free;
        Some(&mut reserved[padding..])
    }
}

use crate::diagnostic_store::{Bank, Page};

/// Exclusive M1 storage buffers. Keep the image live through readback while
/// the journal service uses a separate page. Flash operations still serialize.
pub struct Storage<'a> {
    pub image  : &'a mut Bank,
    pub journal: &'a mut Page,
}

impl<'a> Arena<'a> {
    /// Claim both buffers atomically at setup and discard prior SRAM contents.
    /// The caller must finish any previous DMA before acquiring the arena.
    pub fn storage(&mut self) -> Option<Storage<'a>> {
        let bytes = self.reserve(size_of::<Bank>() + size_of::<Page>(), size_of::<Page>())?;
        bytes.fill(0);
        let (image, journal) = bytes.split_at_mut(size_of::<Bank>());
        let (pages, _)       = image.as_chunks_mut::<{ size_of::<Page>() }>();
        Some(Storage {
            image  : pages.try_into().ok()?,
            journal: journal.try_into().ok()?,
        })
    }
}
