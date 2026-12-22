// SPDX-License-Identifier: MIT
//! Host model only. RESET takes precedence at every serialization boundary.
use super::{
    Banks, RX_CAPACITY,
    foreground::{Bank, Plans, Snapshot, service, stopped_out},
};
use mountweazle_core::{
    composite::{Composite, Drained, Idle},
    foreground::{Error, Rx, Stopped, Tx},
    journal_pools::JournalPools,
    record::PAGE_BYTES,
    telemetry::ControllerLog,
    transport::Transport,
};
use std::num::NonZeroU32;

const OUT_COUNT : usize =  11;
const IN_COUNT  : usize =  13;
const OUT_OFFSET: usize = 208;
const IN_OFFSET : usize = 272;
const BOTH_CTR  : u16   = 0x8080;
const TOGGLES   : u16   = 0x7070;

struct Endpoint<T> {
    register: u16,
    ctr     : u16,
    armed   : Option<T>,
    captured: Option<T>,
}

impl<T> Endpoint<T> {
    fn stopped(register: u16, ctr: u16) -> Self {
        Self {
            register,
            ctr,
            armed   : None,
            captured: None,
        }
    }

    fn apply(&mut self, plan: Option<(T, u16)>) {
        if let Some((ticket, write)) = plan {
            assert!(self.armed.is_none() && self.captured.is_none());
            assert_eq!(
                self.register & (self.ctr | (self.ctr >> 3) * 3),
                self.ctr >> 2
            );
            assert_eq!(write, BOTH_CTR | (self.register & 15) | (self.ctr >> 3));
            self.register ^= write & TOGGLES;
            self.armed = Some(ticket);
        }
    }

    fn complete(&mut self) {
        let valid = self.ctr >> 3;
        let dtog  = self.ctr >> 1;
        assert!(self.armed.is_some());
        assert_eq!(self.register & (valid | self.ctr), valid);
        self.register ^= valid | dtog | self.ctr;
    }

    fn irq(&mut self) {
        if self.register & self.ctr != 0 {
            assert!(self.captured.is_none());
            self.captured = Some(self.armed.take().unwrap());
            self.register &= !self.ctr;
        }
    }

    fn snapshot(&mut self) -> Option<Bank<T>> {
        if self.armed.is_some() {
            return None;
        }

        Some(Bank {
            register: self.register,
            state   : self
                .captured
                .take()
                .map_or(Stopped::Idle, Stopped::Complete),
        })
    }
}

struct Fixture {
    owner: Composite,
    log  : ControllerLog<2, 4, 8, PAGE_BYTES>,
    banks: Banks,
    rx   : Endpoint<Rx>,
    tx   : Endpoint<Tx>,
}

impl Fixture {
    fn start() -> Self {
        let mut fixture = Self {
            owner: Composite::default(),
            log  : ControllerLog::new(
                42,
                JournalPools::new(NonZeroU32::new(3).unwrap(), 1).unwrap(),
            ),
            banks: Banks::default(),
            rx   : Endpoint::stopped(0x2002, 0x8000),
            tx   : Endpoint::stopped(0x23, 0x80),
        };
        fixture.banks.words[OUT_COUNT - 1] = OUT_OFFSET as u32;
        fixture.banks.words[OUT_COUNT]     = RX_CAPACITY;
        fixture.banks.words[IN_COUNT - 1]  = IN_OFFSET as u32;
        assert!(fixture.log.configure(&mut fixture.owner, 0));
        fixture.turn(0);
        fixture
    }

    fn command(&mut self, bytes: &[u8]) {
        assert!(bytes.len() <= 64);
        self.rx.complete();

        for (index, pair) in bytes.chunks(2).enumerate() {
            self.banks.words[OUT_OFFSET / 2 + index] =
                u32::from(pair[0]) | u32::from(*pair.get(1).unwrap_or(&0)) << 8;
        }

        self.banks.words[OUT_COUNT] = RX_CAPACITY | bytes.len() as u32;
    }

    // A quiet register alone cannot prove that the callback queue is empty.
    fn retire_out(&mut self, ticket: Rx) -> bool {
        if self.rx.armed != Some(ticket) || self.rx.captured.is_some() {
            return false;
        }

        let quiet = stopped_out(&self.banks.words, self.rx.register);

        if self
            .owner
            .diagnostics()
            .is_some_and(|port| port.retire_closed_out(ticket, quiet))
        {
            self.rx.armed = None;
            return true;
        }

        false
    }

    fn plan(&mut self, time: u64) -> Plans {
        let snapshot = Snapshot {
            rx: self.rx.snapshot(),
            tx: self.tx.snapshot(),
        };
        service(
            &mut self.owner,
            &mut self.log,
            time,
            &mut self.banks.words,
            snapshot,
        )
        .unwrap()
    }

    fn turn(&mut self, time: u64) {
        let plans = self.plan(time);
        self.rx.apply(plans.rx);
        self.tx.apply(plans.tx);
    }

    fn output(&self) -> Vec<u8> {
        assert!(self.tx.armed.is_some());
        self.banks.words[IN_OFFSET / 2..]
            .iter()
            .flat_map(|word| (*word as u16).to_le_bytes())
            .take(self.banks.words[IN_COUNT] as usize)
            .collect()
    }
}

#[test]
fn simultaneous_completions_are_consumed_once_while_storage_is_busy() {
    for input_first in [false, true] {
        let mut usb       = Fixture::start();
        let mut transport = Transport::default();
        let     pending   = usb.banks.queue_read(&mut usb.owner, &mut transport, false);
        assert!(usb.banks.stage(&mut usb.owner, pending));
        usb.command(b"FOLLOW TRACE\n");
        usb.rx.irq();
        usb.turn(1);
        assert_eq!(usb.output(), b"OK following TRACE\r\n");

        for tick in 2..66 {
            usb.command(b"sTaTuS\n");
            usb.tx.complete();
            let before = usb.banks.words;
            usb.turn(tick); // Neither interrupt has been dispatched yet.
            assert_eq!(before, usb.banks.words);

            if input_first {
                usb.rx.irq()
            } else {
                usb.tx.irq()
            }

            usb.rx.irq();
            usb.tx.irq();
            usb.tx.irq();
            usb.turn(tick);
            assert_eq!(usb.output(), b"journal pending\r\n");
        }

        usb.banks.host_ack();
        assert!(usb.banks.ack(&mut usb.owner, &mut transport, pending));
    }
}

fn idle(mask: u8) -> Idle {
    Idle {
        bulk_out  : mask & 1 != 0,
        bulk_in   : mask & 2 != 0,
        storage   : mask & 4 != 0,
        cdc_out   : mask & 8 != 0,
        cdc_in    : mask & 16 != 0,
        cdc_notify: mask & 32 != 0,
        ep0       : mask & 64 != 0,
    }
}

#[test]
fn reset_discards_plans_and_completions_except_retired_recovery_ack() {
    for boundary in 0..=7 {
        let mut usb   = Fixture::start();
        let     stale = usb.rx.armed.unwrap();
        usb.command(b"RECOVER\n");

        if boundary >= 1 {
            usb.rx.irq();
        }

        if boundary >= 2 {
            let plans = usb.plan(1);
            assert!(plans.tx.is_some());

            if boundary >= 3 {
                usb.rx.apply(plans.rx);
            }

            if boundary >= 4 {
                usb.tx.apply(plans.tx);
            }
        }

        if boundary >= 5 {
            usb.tx.complete();
        }

        if boundary >= 6 {
            usb.tx.irq();
        }

        if boundary >= 7 {
            usb.turn(2);
        }

        usb.owner.bus_reset();
        let mut transport = Transport::default();

        for mask in 0..127 {
            assert_eq!(
                usb.log.drain(&mut usb.owner, &mut transport, idle(mask)),
                None
            );
            assert!(!usb.owner.take_attach_recovery());
        }

        assert_eq!(
            usb.log.drain(&mut usb.owner, &mut transport, idle(127)),
            Some(Drained::Unconfigured)
        );
        assert_eq!(usb.owner.take_attach_recovery(), boundary == 7);
        assert!(!usb.owner.take_attach_recovery());
        assert!(usb.log.configure(&mut usb.owner, 0));
        usb.rx = Endpoint::stopped(0x2002, 0x8000);
        usb.tx = Endpoint::stopped(0x23, 0x80);
        usb.turn(3);
        let delayed = Snapshot {
            rx: Some(Bank {
                register: 0x2002,
                state   : Stopped::Complete(stale),
            }),
            tx: None,
        };
        assert!(matches!(
            service(
                &mut usb.owner,
                &mut usb.log,
                4,
                &mut usb.banks.words,
                delayed
            ),
            Err(Error::Stale)
        ));
        usb.command(b"STATUS\n");
        usb.rx.irq();
        usb.turn(5);
        assert_eq!(usb.output(), b"journal pending\r\n");
    }
}

#[test]
fn storage_reset_preserves_cdc_completion_on_either_side_of_capture() {
    use mountweazle_core::{composite::Reply, native_usb::MASS_STORAGE};

    for capture_first in [false, true] {
        let mut usb       = Fixture::start();
        let mut transport = Transport::default();
        let     pending   = usb.banks.queue_read(&mut usb.owner, &mut transport, false);
        assert!(usb.banks.stage(&mut usb.owner, pending));
        usb.command(b"FOLLOW INFO\n");
        usb.rx.irq();
        usb.turn(1);
        assert_eq!(usb.output(), b"OK following INFO\r\n");
        usb.tx.complete();
        usb.command(b"STATUS\n");

        if capture_first {
            usb.tx.irq();
            usb.rx.irq();
        }

        let reset = [0x21, 0xff, 0, 0, MASS_STORAGE, 0, 0, 0];
        assert_eq!(usb.log.setup(&mut usb.owner, reset), Reply::CancelStorage);
        usb.tx.irq();
        usb.rx.irq();
        usb.turn(2);
        assert_eq!(usb.output(), b"journal pending\r\n");
        usb.banks.host_ack();
        assert!(!usb.banks.ack(&mut usb.owner, &mut transport, pending));

        for mask in 0..7 {
            assert_eq!(
                usb.log.drain(&mut usb.owner, &mut transport, idle(mask)),
                None
            );
        }

        assert_eq!(
            usb.log.drain(&mut usb.owner, &mut transport, idle(7)),
            Some(Drained::AckClassReset)
        );
        assert_eq!(usb.output(), b"journal pending\r\n");
        usb.tx.complete();
        usb.tx.irq();
        usb.turn(3);
    }
}

#[test]
fn terminal_reopen_retires_only_the_reply_already_in_packet_memory() {
    use mountweazle_core::composite::Reply;
    let dtr = |value| [0x21, 0x22, value, 0, 0, 0, 0, 0];

    for recovery_first in [false, true] {
        let mut usb = Fixture::start();
        assert_eq!(usb.log.setup(&mut usb.owner, dtr(1)), Reply::Ack);
        let mut transport = Transport::default();
        let     pending   = usb.banks.queue_read(&mut usb.owner, &mut transport, false);
        assert!(usb.banks.stage(&mut usb.owner, pending));
        usb.command(if recovery_first {
            b"RECOVER\nSTATUS\n"
        } else {
            b"STATUS\nRECOVER\n"
        });
        usb.rx.irq();
        usb.turn(1);
        assert_eq!(
            usb.output().starts_with(b"diagnostics requested"),
            recovery_first
        );
        let staged = usb.banks.words;
        assert_eq!(usb.log.setup(&mut usb.owner, dtr(0)), Reply::Ack);
        assert_eq!(usb.log.setup(&mut usb.owner, dtr(1)), Reply::Ack);
        usb.turn(2);
        assert_eq!(usb.banks.words, staged);
        assert!(!usb.owner.diagnostics().unwrap().take_recovery_request());
        usb.tx.complete();
        usb.tx.irq();
        usb.turn(3);
        assert!(usb.tx.armed.is_none());
        let port = usb.owner.diagnostics().unwrap();
        assert_eq!(port.take_recovery_request(), recovery_first);
        assert!(!port.take_recovery_request());
        usb.banks.host_ack();
        assert!(usb.banks.ack(&mut usb.owner, &mut transport, pending));
    }
}

#[test]
fn dtr_close_with_empty_out_bank_or_racing_packet_preserves_next_status() {
    use mountweazle_core::composite::Reply;
    let dtr = |value| [0x21, 0x22, value, 0, 0, 0, 0, 0];
    #[derive(Clone, Copy, PartialEq)]
    enum Arrival {
        Quiet,
        Pending,
        Captured,
    }

    for prior_packets in 0..=2 {
        for arrival in [Arrival::Quiet, Arrival::Pending, Arrival::Captured] {
            let mut usb = Fixture::start();
            assert_eq!(usb.log.setup(&mut usb.owner, dtr(1)), Reply::Ack);
            let mut transport = Transport::default();
            let     pending   = usb.banks.queue_read(&mut usb.owner, &mut transport, false);
            assert!(usb.banks.stage(&mut usb.owner, pending));

            // Exercise both RX toggle states without creating a response.
            for _ in 0..prior_packets {
                usb.command(b"");
                usb.rx.irq();
                usb.turn(0);
            }

            let old = usb.rx.armed.unwrap();

            if arrival != Arrival::Quiet {
                usb.command(b"RECOVER\n");

                if arrival == Arrival::Captured {
                    usb.rx.irq();
                }
            }

            assert_eq!(usb.log.setup(&mut usb.owner, dtr(0)), Reply::Ack);
            assert!(!usb.retire_out(old));

            if arrival == Arrival::Quiet {
                // Model a confirmed stop. No live toggle-write sequence implied.
                usb.rx.register &= !(usb.rx.ctr >> 3);
                let address = usb.banks.words[OUT_COUNT - 1];
                usb.banks.words[OUT_COUNT - 1] = IN_OFFSET as u32;
                assert!(!usb.retire_out(old));
                usb.banks.words[OUT_COUNT - 1] = address;
                assert!(usb.retire_out(old));
                assert!(!usb.retire_out(old));
            } else {
                usb.rx.irq();
                assert!(!usb.retire_out(old));
            }

            assert_eq!(usb.log.setup(&mut usb.owner, dtr(1)), Reply::Ack);
            usb.turn(1);
            assert!(usb.tx.armed.is_none());
            assert_ne!(usb.rx.armed.unwrap(), old);
            assert!(!usb.retire_out(old));
            usb.command(b"STATUS\n");
            usb.rx.irq();
            usb.turn(2);
            assert_eq!(usb.output(), b"journal pending\r\n");
            assert!(!usb.owner.diagnostics().unwrap().take_recovery_request());
            usb.banks.host_ack();
            assert!(usb.banks.ack(&mut usb.owner, &mut transport, pending));
        }
    }
}
