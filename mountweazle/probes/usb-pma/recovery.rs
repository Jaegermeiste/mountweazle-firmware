// SPDX-License-Identifier: MIT
//! Host-only bridge between the Rust BOT observer and the C register planner.
use mountweazle_core::{
    bulk_io::{BulkIo, Reset},
    native_usb::{BOT_IN, BOT_OUT},
    transport::{Phase, Transport},
};

unsafe extern "C" {
    fn mw_bulk_plan(snapshot: u16, endpoint: u8, change: std::ffi::c_uint) -> u16;
}

const HALT: u32 = 1;
const CLEAR_DATA0: u32 = 2;
const ARM: u32 = 3;

fn apply(old: u16, endpoint: u8, change: u32) -> u16 {
    // SAFETY: host C build uses unsigned int for this positive C enum.
    // All inputs are by value. The function has no pointer or MMIO access.
    let write = unsafe { mw_bulk_plan(old, endpoint, change) };
    assert_ne!(write, 0);
    assert_eq!(write & 0x8080, 0x8080);
    old ^ (write & 0x7070)
}

#[test]
fn invalid_wrapper_to_first_new_command() {
    let mut io = BulkIo::default();
    assert!(io.configure());
    let mut t = Transport::default();
    let bad = io.queue_out(&t, b"bad").unwrap();
    let (bytes, len) = io.take_out(bad, true).unwrap();
    assert!(t.command(&bytes[..len], 0).is_err());
    assert_eq!(t.phase(), Phase::HaltBoth);
    let mut tx = apply(0x64, BOT_IN, HALT);
    let mut rx = apply(0x6005, BOT_OUT, HALT);
    io.begin_reset(Reset::Class);
    assert_eq!(io.drain(&mut t, true, true, false), None);
    assert_eq!(io.drain(&mut t, true, true, true), Some(Reset::Class));
    assert_eq!((tx, rx), (0x54, 0x5005));
    let clear_in = [2, 1, 0, 0, BOT_IN, 0, 0, 0];
    let clear_out = [2, 1, 0, 0, BOT_OUT, 0, 0, 0];
    assert!(io.begin_clear(&t, clear_out).is_err());
    let stale = io.begin_clear(&t, clear_in).unwrap();
    tx = apply(tx, BOT_IN, CLEAR_DATA0);
    // A second class reset before the first control status ACK.
    io.begin_reset(Reset::Class);
    io.drain(&mut t, true, true, true).unwrap();
    let current = io.begin_clear(&t, clear_in).unwrap();
    tx = apply(tx, BOT_IN, CLEAR_DATA0);
    assert!(io.finish_clear(&mut t, stale, tx == 0x24, true).is_err());
    io.finish_clear(&mut t, current, tx == 0x24, true).unwrap();
    let out = io.begin_clear(&t, clear_out).unwrap();
    rx = apply(rx, BOT_OUT, CLEAR_DATA0);
    assert!(!io.may_arm_out(&t));
    io.finish_clear(&mut t, out, rx == 0x2005, true).unwrap();
    assert!(io.may_arm_out(&t));
    assert_eq!(apply(rx, BOT_OUT, ARM), 0x3005);
    let mut cbw = [0; 31];
    cbw[..8].copy_from_slice(b"USBCnext");
    cbw[14] = 6; // TEST UNIT READY
    let new = io.queue_out(&t, &cbw).unwrap();
    assert!(io.take_out(bad, true).is_err());
    let (data, len) = io.take_out(new, true).unwrap();
    assert!(t.command(&data[..len], 0).is_ok());
}
