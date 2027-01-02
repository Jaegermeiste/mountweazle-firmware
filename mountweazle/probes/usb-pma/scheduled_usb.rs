// SPDX-License-Identifier: MIT
//! Mount-mode scheduled foreground. Link bulk_copy.c and provide serialized
//! stopped banks, monotonic frames, a media backend and a drive job sink.
//! The ARM link exposes IRQ20 and USBD entry points. Board startup must
//! supply the vector, clock, aperture and exclusive foreground owner.
#![no_std]

#[cfg(not(all(split_scheduled, split_probe)))]
compile_error!("scheduled USB requires split_scheduled and the split PMA validator");

use mountweazle_core::diagnostic_fat::Volume;

#[cfg(mw_private_sram)]
mod diagnostic_trace;
pub mod foreground;
pub mod split_banks;
pub mod split_loop;

pub type ControllerLog =
    mountweazle_core::telemetry::ControllerLog<4, 41, 32, { mountweazle_core::record::PAGE_BYTES }>;

#[cfg(target_arch = "arm")]
pub mod split_fixture;

#[cfg(target_arch = "arm")]
fn arena_peak() -> u32 {
    unsafe extern "C" {
        static _scheduled_arena_peak: core::sync::atomic::AtomicU32;
    }
    // SAFETY: the platform supplies an aligned, initialized counter.
    unsafe { _scheduled_arena_peak.load(core::sync::atomic::Ordering::Relaxed) }
}

#[cfg(target_arch = "arm")]
mod fatal {
    pub(super) fn guard_failure(_: &[u8]) -> ! {
        panic!("scheduled USB stack guard");
    }
}
