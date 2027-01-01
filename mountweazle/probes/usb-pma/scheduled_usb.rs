// SPDX-License-Identifier: MIT
//! Mount-mode scheduled foreground. Link bulk_copy.c and provide serialized
//! stopped banks, monotonic frames, a media backend and a drive job sink.
//! No startup code, clocks, interrupts or device-specific addresses here.
#![no_std]

#[cfg(not(all(split_scheduled, split_probe)))]
compile_error!("scheduled USB requires split_scheduled and the split PMA validator");

use mountweazle_core::diagnostic_fat::Volume;

pub mod foreground;
pub mod split_banks;
pub mod split_loop;

pub type ControllerLog =
    mountweazle_core::telemetry::ControllerLog<4, 41, 32, { mountweazle_core::record::PAGE_BYTES }>;
