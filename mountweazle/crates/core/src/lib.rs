// SPDX-License-Identifier: MIT
//! Host-testable MountWeazle protocol logic.
#![no_std]
#![forbid(unsafe_code)]

pub mod backup_identity;
pub mod bot;
pub mod control;
pub mod events;
pub mod flash_service;
pub mod native_usb;
pub mod persistence;
pub mod record;
pub mod settings;
pub mod snapshot;
pub mod transport;
