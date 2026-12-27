// SPDX-License-Identifier: MIT
//! AT32F403A shared-store experiment. Only linked into isolated ARM replays.
//! The foreground is the sole CRM/CRC owner. Exceptions never borrow it.
#![no_std]

use core::ptr::{read_volatile, write_volatile};

const AHB_ENABLE: *mut u32 = 0x4002_1014 as _;
const CRC_ENABLE: u32      = 1 << 6;
const DATA      : *mut u32 = 0x4002_3000 as _;
const CONTROL   : *mut u32 = 0x4002_3008 as _;
const INITIAL   : *mut u32 = 0x4002_3010 as _;
const POLYNOMIAL: *mut u32 = 0x4002_3014 as _;
const RESET     : u32      = 1;

/// Return the reflected, uncomplemented state after all complete words.
/// Small inputs, exception handlers and an already enabled unit use software.
/// The linked image must own clock configuration throughout foreground work.
#[inline(never)]
pub fn words(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 64 {
        return None;
    }

    let exception: u32;
    // SAFETY: Cortex-M system register read only. No stack or memory access.
    unsafe {
        core::arch::asm!("mrs {}, IPSR", out(reg) exception, options(nomem, nostack, preserves_flags));
    }

    if exception != 0 {
        return None;
    }

    // SAFETY: RM 2.06 §4.3.6 and §10.3. Aligned word registers, privileged
    // thread mode. No IRQ, DMA or other thread changes AHBEN or uses CRC.
    unsafe {
        let clocks = read_volatile(AHB_ENABLE);

        if clocks & CRC_ENABLE != 0 {
            return None;
        }

        write_volatile(AHB_ENABLE, clocks | CRC_ENABLE);

        if read_volatile(AHB_ENABLE) & CRC_ENABLE == 0 {
            return None;
        }

        write_volatile(POLYNOMIAL, 0x04c1_1db7);
        write_volatile(INITIAL,    u32::MAX);
        write_volatile(CONTROL,    RESET);

        // RBIT on little-endian words feeds each byte LSB first, in address
        // order. Avoid relying on the ambiguous REVOD access field in the RM.
        for word in bytes.as_chunks::<4>().0 {
            write_volatile(DATA, u32::from_le_bytes(*word).reverse_bits());
        }

        let state = read_volatile(DATA);
        write_volatile(AHB_ENABLE, clocks);
        Some(state.reverse_bits())
    }
}
