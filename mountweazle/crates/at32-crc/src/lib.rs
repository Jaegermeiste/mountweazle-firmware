// SPDX-License-Identifier: MIT
//! AT32F403A CRC-32 register access for the privileged MountWeazle foreground.
//! Only the foreground owns CRC. Other clock writers must use atomic aliases.
#![no_std]

#[cfg(not(all(target_arch = "arm", target_os = "none")))]
compile_error!("AT32 CRC requires bare-metal ARM");

use core::ptr::{read_volatile, write_volatile};

const AHB_ENABLE: *mut u32 = 0x4002_1014 as _;
const CRC_ENABLE: u32      = 1 << 6;
// RM 2.06 §1.1.2, peripheral alias for CRM_AHBEN bit 6.
const GATE      : *mut u32 = (0x4200_0000 + 0x21014 * 32 + 6 * 4) as usize as *mut u32;
const DATA      : *mut u32 = 0x4002_3000 as _;
const CONTROL   : *mut u32 = 0x4002_3008 as _;
const INITIAL   : *mut u32 = 0x4002_3010 as _;
const POLYNOMIAL: *mut u32 = 0x4002_3014 as _;
const RESET     : u32      = 1;

/// Return the reflected, uncomplemented state after any number of bytes.
/// Exception handlers and an already enabled unit use software.
/// Other users must never change the CRC gate during an acquisition.
#[inline(never)]
pub fn compute(bytes: &[u8]) -> Option<u32> {
    let exception: u32;
    // SAFETY: Cortex-M system register read only. No stack or memory access.
    unsafe {
        core::arch::asm!("mrs {}, IPSR", out(reg) exception, options(nomem, nostack, preserves_flags));
    }

    if exception != 0 {
        return None;
    }

    // SAFETY: RM 2.06 §4.3.6 and §10.3. Aligned word registers, privileged
    // thread mode. No IRQ, DMA or other thread owns CRC or rewrites the whole clock word.
    unsafe {
        let clocks = read_volatile(AHB_ENABLE);

        if clocks & CRC_ENABLE != 0 {
            return None;
        }

        write_volatile(GATE, 1);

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

        // RM 2.06 §10.3 permits byte writes to DATA. Feed each remaining
        // byte in address order without adding any padding to the record.
        for byte in bytes.as_chunks::<4>().1 {
            write_volatile(DATA.cast::<u8>(), byte.reverse_bits());
        }

        let state = read_volatile(DATA);
        write_volatile(GATE, 0);
        Some(state.reverse_bits())
    }
}
