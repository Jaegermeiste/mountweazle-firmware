// SPDX-License-Identifier: MIT
//! Deterministic M2 model. No hardware interfaces or production timing defaults.
#![no_std]
#![forbid(unsafe_code)]

pub mod bridge;
pub mod controller;
pub mod health;
pub mod mechanism;
pub mod media;
pub mod motion_queue;
pub mod phy;
pub mod profile;
pub mod sampling;
