// SPDX-License-Identifier: MIT
//! Host-testable MountWeazle protocol logic.
#![no_std]
#![forbid(unsafe_code)]

/// Logical sector shared by the synthetic SCSI media and diagnostic partition.
pub(crate) const SECTOR_BYTES: usize = 512;

pub mod arena;
pub mod backup_identity;
pub mod bot;
pub mod bulk_io;
pub mod completion;
pub mod composite;
pub mod console;
pub mod control;
pub mod device_recovery;
pub mod diagnostic_disk;
pub mod diagnostic_fat;
pub mod diagnostic_store;
pub mod durable;
pub mod events;
pub mod flash_layout;
pub mod flash_service;
pub mod foreground;
pub mod journal_pools;
pub mod native_usb;
pub mod persistence;
pub mod record;
pub mod retained;
pub mod scsi;
pub mod sense;
pub mod settings;
pub mod settings_writer;
pub mod snapshot;
pub mod split_usb;
pub mod status_submission;
pub mod telemetry;
pub mod transport;
