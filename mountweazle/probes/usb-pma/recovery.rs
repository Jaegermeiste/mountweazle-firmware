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

use mountweazle_core::{
    bot::HostTransfer,
    bulk_io::{InTicket, PACKET},
    composite::{Composite, Drained, Idle},
};

unsafe extern "C" {
    fn mw_bulk_stage_in(pma: *mut u32, data: *const u8, length: u32) -> bool;
    fn mw_bulk_read_out(pma: *const u32, data: *mut u8, capacity: u32, length: *mut u32) -> bool;
}

// Independent configuration C oracle. One logical halfword per CPU word.
const PMA_WORDS: usize = 512 / 2;
const TX_ADDR: usize = 4 * 4;
const RX_ADDR: usize = 5 * 4 + 2;
const TX_BANK: usize = 336;
const RX_BANK: usize = 400;
const RX_CAPACITY: u32 = 0x8400;
const TX_NAK: u16 = 0x24;
const TX_VALID: u16 = 0x34;
const TX_CTR: u16 = 0x80;
const TX_DTOG: u16 = 0x40;

struct Banks {
    words: [u32; PMA_WORDS],
    tx: u16,
    pending: Option<InTicket>,
}

impl Default for Banks {
    fn default() -> Self {
        let mut words = [0; PMA_WORDS];
        words[TX_ADDR] = TX_BANK as u32;
        words[RX_ADDR] = RX_BANK as u32;
        Self {
            words,
            tx: TX_NAK,
            pending: None,
        }
    }
}

impl Banks {
    // The host supplies a completed, stopped RX bank.
    fn command(&mut self, c: &mut Composite, t: &mut Transport, count: u32) -> bool {
        let mut cbw = [0; 31];
        cbw[..8].copy_from_slice(b"USBCread");
        cbw[8] = 8;
        cbw[12] = 0x80;
        cbw[14] = 10;
        cbw[15] = 0x25;
        self.words[RX_BANK / 2..(RX_BANK + PACKET) / 2].fill(0);
        for (i, byte) in cbw.into_iter().enumerate() {
            self.words[RX_BANK / 2 + i / 2] |= u32::from(byte) << (8 * (i % 2));
        }
        self.words[RX_ADDR + 1] = count;
        let mut bytes = [0; PACKET];
        let mut n = 0;
        // SAFETY: full simulated PMA, disjoint packet and count, synchronous C call.
        if !unsafe {
            mw_bulk_read_out(
                self.words.as_ptr(),
                bytes.as_mut_ptr(),
                PACKET as u32,
                &mut n,
            )
        } {
            return false;
        }
        let io = c.bulk().unwrap();
        let ticket = io.queue_out(t, &bytes[..n as usize]).unwrap();
        let (packet, len) = io.take_out(ticket, true).unwrap();
        let cmd = c.command(t, &packet[..len]).unwrap();
        assert_eq!(cmd.transfer, HostTransfer::In(8));
        t.plan(HostTransfer::In(8)).unwrap();
        true
    }

    fn stage(&mut self, c: &mut Composite, id: InTicket) -> bool {
        if self.pending.is_some() || self.tx & !TX_DTOG != TX_NAK {
            return false;
        }
        let Some(bytes) = c.bulk().and_then(|io| io.transmit(id)) else {
            return false;
        };
        // SAFETY: full simulated PMA and bounded, live slice. No retained pointers.
        if !unsafe { mw_bulk_stage_in(self.words.as_mut_ptr(), bytes.as_ptr(), bytes.len() as u32) }
        {
            return false;
        }
        self.tx = apply(self.tx, BOT_IN, ARM);
        self.pending = Some(id);
        true
    }

    fn ack(&mut self, c: &mut Composite, t: &mut Transport, id: InTicket) -> bool {
        if self.pending != Some(id) || self.tx & !TX_DTOG != (TX_NAK | TX_CTR) {
            return false;
        }
        let Some(io) = c.bulk() else { return false };
        if io.sent(t, id, true).is_err() {
            return false;
        }
        self.tx &= !TX_CTR;
        self.pending = None;
        true
    }

    fn queue_read(&mut self, c: &mut Composite, t: &mut Transport, status: bool) -> InTicket {
        assert!(self.command(c, t, CBW_COUNT));
        let data = c.bulk().unwrap().queue_in(t, &CAPACITY).unwrap();
        if !status {
            return data;
        }
        assert!(self.stage(c, data));
        self.host_ack();
        assert!(self.ack(c, t, data));
        t.finish(true).unwrap();
        c.bulk().unwrap().queue_in(t, &[]).unwrap()
    }

    fn host_ack(&mut self) {
        assert_eq!(self.tx & !TX_DTOG, TX_VALID);
        self.tx = TX_NAK | TX_CTR | ((!self.tx) & TX_DTOG);
    }

    fn payload(&self) -> Vec<u8> {
        (0..self.words[TX_ADDR + 1] as usize)
            .map(|i| (self.words[TX_BANK / 2 + i / 2] >> (8 * (i % 2))) as u8)
            .collect()
    }
}

const CAPACITY: [u8; 8] = [0, 0, 0, 1, 0, 0, 2, 0];
const CBW_COUNT: u32 = RX_CAPACITY | 31;

#[test]
fn bank_faults_and_ack_order() {
    let mut c = Composite::default();
    let mut t = Transport::default();
    let mut b = Banks::default();
    assert!(c.configure(0));
    for bad in [31, RX_CAPACITY | 65, 0xffff] {
        assert!(!b.command(&mut c, &mut t, bad));
        assert_eq!(t.phase(), Phase::AwaitCommand);
    }
    assert!(b.command(&mut c, &mut t, CBW_COUNT));
    let id = c.bulk().unwrap().queue_in(&mut t, &CAPACITY).unwrap();
    b.words[TX_ADDR] = RX_BANK as u32;
    let before = b.words;
    assert!(!b.stage(&mut c, id));
    assert_eq!(b.words, before);
    b.words[TX_ADDR] = TX_BANK as u32;
    assert!(b.stage(&mut c, id));
    assert_eq!(b.payload(), CAPACITY);
    assert!(!b.stage(&mut c, id));
    assert!(!b.ack(&mut c, &mut t, id));
    assert!(t.finish(true).is_err());
    b.host_ack();
    assert!(b.ack(&mut c, &mut t, id));
    t.finish(true).unwrap();
    let status = c.bulk().unwrap().queue_in(&mut t, &[]).unwrap();
    assert!(b.stage(&mut c, status));
    assert_eq!(b.payload(), b"USBSread\0\0\0\0\0");
    b.host_ack();
    assert!(!b.ack(&mut c, &mut t, id));
    assert!(!c.bulk().unwrap().may_arm_out(&t));
    assert!(b.ack(&mut c, &mut t, status));
    assert!(c.bulk().unwrap().may_arm_out(&t));
}

#[test]
fn bus_reset_between_stage_and_callback() {
    for status in [false, true] {
        for ctr_pending in [false, true] {
            let mut c = Composite::default();
            let mut t = Transport::default();
            let mut b = Banks::default();
            assert!(c.configure(0));
            let stale = b.queue_read(&mut c, &mut t, status);
            assert!(b.stage(&mut c, stale));
            if ctr_pending {
                b.host_ack();
            }
            c.bus_reset();
            assert!(!b.ack(&mut c, &mut t, stale));
            let mut idle = Idle {
                ep0: true,
                bulk_in: false,
                bulk_out: true,
                storage: true,
                cdc_in: true,
                cdc_out: true,
                cdc_notify: true,
            };
            assert_eq!(c.drain(&mut t, idle), None);
            // Simulate cancellation and clearing the hardware event before reuse.
            b = Banks::default();
            idle.bulk_in = true;
            assert_eq!(c.drain(&mut t, idle), Some(Drained::Unconfigured));
            assert!(c.configure(0));
            let current = b.queue_read(&mut c, &mut t, status);
            assert!(!b.stage(&mut c, stale));
            assert!(b.stage(&mut c, current));
            b.host_ack();
            assert!(!b.ack(&mut c, &mut t, stale));
            assert!(b.ack(&mut c, &mut t, current));
            assert_eq!(c.bulk().unwrap().may_arm_out(&t), status);
        }
    }
}
