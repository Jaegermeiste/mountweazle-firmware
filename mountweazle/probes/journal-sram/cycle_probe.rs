// SPDX-License-Identifier: MIT
//! Private SRAM timing control. Synthetic data only. One call per observation.
#![no_std]

use core::ptr::{read_volatile, write_volatile};
use mountweazle_core::record::{accelerated_checksum, software_checksum};

const DEBUG    : *mut u32 = 0xe000_edfcusize as _;
const CONTROL  : *mut u32 = 0xe000_1000usize as _;
const COUNT    : *mut u32 = 0xe000_1004usize as _;
const TRACE    : u32      = 1 << 24;
const NO_CYCLES: u32      = 1 << 25;
const RUN      : u32      = 1;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[repr(C)]
pub struct Sample {
    capabilities: u32,
    overhead    : u32,
    software    : u32,
    peripheral  : u32,
    checksum    : u32,
}

#[inline(always)]
fn stamp() -> u32 {
    // SAFETY: privileged Cortex-M execution after a positive capability check.
    // Include barriers in both brackets and report their empty cost separately.
    unsafe {
        core::arch::asm!("dsb", "isb", options(nostack, preserves_flags));
        read_volatile(COUNT)
    }
}

fn pair(bytes: &[u8], reverse: bool, sample: &mut Sample) -> u32 {
    let start = stamp();
    sample.overhead = stamp().wrapping_sub(start);

    if sample.overhead == 0 {
        return 3;
    }

    for hardware in [reverse, !reverse] {
        let start = stamp();

        let result = if hardware {
            accelerated_checksum(bytes)
        } else {
            Some(software_checksum(bytes))
        };

        let elapsed     = stamp().wrapping_sub(start);
        let Some(value) = result else { return 4 };

        if elapsed <= sample.overhead {
            return 3;
        }

        if hardware {
            sample.peripheral = elapsed;
        } else {
            sample.software = elapsed;
        }

        if hardware != reverse && sample.checksum != value {
            return 5;
        }

        sample.checksum = value;
    }

    0
}

/// # Safety
/// Unique aligned output in SRAM. Probe owns the foreground and trace
/// configuration. Interrupts quiesced. No debugger access during a sample.
/// Status zero alone means a complete, matching pair.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn measure_crc(
    length : u32,
    offset : u32,
    reverse: u32,
    output : *mut Sample,
) -> u32 {
    if !(64..=2048).contains(&length) || offset > 3 || reverse > 1 {
        return 1;
    }

    // SAFETY: private harness reserves a disjoint initialized 2051-byte pattern.
    let bytes = unsafe {
        core::slice::from_raw_parts((0x2002_5000 + offset) as *const u8, length as usize)
    };

    // SAFETY: isolated privileged owner per entry contract. Leave an active
    // counter untouched. Restore disabled counters, trace gates and controls.
    unsafe {
        let debug = read_volatile(DEBUG);
        write_volatile(DEBUG, debug | TRACE);
        let mut sample = Sample {
            capabilities: 0,
            overhead    : 0,
            software    : 0,
            peripheral  : 0,
            checksum    : 0,
        };
        let mut status = 2;

        if read_volatile(DEBUG) & TRACE != 0 {
            let control = read_volatile(CONTROL);
            sample.capabilities = control;

            if control & NO_CYCLES == 0 {
                let saved = read_volatile(COUNT);

                if control & RUN == 0 {
                    write_volatile(CONTROL, control | RUN);
                }

                status = pair(bytes, reverse != 0, &mut sample);

                if control & RUN == 0 {
                    write_volatile(CONTROL, control);
                    write_volatile(COUNT,   saved);
                }
            }
        }

        write_volatile(DEBUG,  debug);
        write_volatile(output, sample);
        status
    }
}
