// SPDX-License-Identifier: MIT
use mountweazle_core::{
    composite::Composite,
    events::Kind,
    foreground::{
        Error,
        Stopped::{Complete, Idle},
        Turn, poll,
    },
    journal_pools::JournalPools,
    native_usb::BULK_PACKET,
    record::PAGE_BYTES,
    telemetry::ControllerLog,
};
use std::num::NonZeroU32;

type Log = ControllerLog<2, 4, 8, PAGE_BYTES>;

fn logger() -> Log {
    Log::new(
        12,
        JournalPools::new(NonZeroU32::new(3).unwrap(), 1).unwrap(),
    )
}

#[test]
fn rejects_whole_stale_batch_before_ack_or_clock_change() {
    let mut owner = Composite::default();
    let mut log   = logger();
    let     idle  = || Turn {
        rx: Some(Idle),
        tx: Some(Idle),
    };
    assert!(matches!(
        poll(&mut owner, &mut log, 0, idle()),
        Err(Error::Offline)
    ));
    assert!(log.configure(&mut owner, 0));
    let first = poll(&mut owner, &mut log, 2, idle())
                    .unwrap()
                    .receive
                    .unwrap();
    let rx    = |ticket, packet| Turn {
        rx: Some(Complete((ticket, packet))),
        tx: Some(Idle),
    };
    let oversized = [0; BULK_PACKET as usize + 1];
    assert!(matches!(
        poll(&mut owner, &mut log, 3, rx(first, &oversized)),
        Err(Error::Bank)
    ));
    assert!(matches!(
        poll(&mut owner, &mut log, 1, rx(first, b"stop\n")),
        Err(Error::Clock)
    ));
    let started     = poll(&mut owner, &mut log, 3, rx(first, b"follow trace\n")).unwrap();
    let (ack, line) = started.transmit.unwrap();
    assert_eq!(line, b"OK following TRACE\r\n");
    let next  = started.receive.unwrap();
    let batch = |ticket| Turn {
        rx: Some(Complete((ticket, b"unknown\n".as_slice()))),
        tx: Some(Complete(ack)),
    };
    assert!(matches!(
        poll(&mut owner, &mut log, 100, batch(first)),
        Err(Error::Stale)
    ));
    let active        = poll(&mut owner, &mut log, 4, batch(next)).unwrap();
    let (reply, line) = active.transmit.unwrap();
    assert_eq!(line, b"ERROR unknown command\r\n");
    let current = active.receive.unwrap();
    log.emit(Kind::CommandAccepted);
    let hold = poll(&mut owner, &mut log, 5, Turn { rx: None, tx: None }).unwrap();
    assert!(hold.receive.is_none() && hold.transmit.is_none());
    let trace = poll(
                    &mut owner,
                    &mut log,
                    6,
                    Turn {
                        rx: None,
                        tx: Some(Complete(reply)),
                    },
                )
                .unwrap();
    assert_eq!(trace.transmit.unwrap().1, b"4us TRACE CommandAccepted\r\n");
    owner.bus_reset();
    assert!(matches!(
        poll(&mut owner, &mut log, 7, batch(current)),
        Err(Error::Offline)
    ));
}

#[test]
fn closed_session_cannot_replay_pending_or_late_commands() {
    let mut owner = Composite::default();
    let mut log   = logger();
    assert!(log.configure(&mut owner, 0));
    let dtr  = |value| [0x21, 0x22, value, 0, 0, 0, 0, 0];
    let idle = || Turn {
        rx: Some(Idle),
        tx: Some(Idle),
    };
    let out = |ticket| Turn {
        rx: Some(Complete((ticket, b"follow trace\n".as_slice()))),
        tx: None,
    };
    log.setup(&mut owner, dtr(1));
    let old = poll(&mut owner, &mut log, 0, idle())
                  .unwrap()
                  .receive
                  .unwrap();
    log.setup(&mut owner, dtr(0));
    let reopened = poll(&mut owner, &mut log, 1, out(old))
                       .unwrap()
                       .receive
                       .unwrap();
    log.setup(&mut owner, dtr(1));
    let stalled = poll(&mut owner, &mut log, 2, out(reopened)).unwrap();
    assert!(stalled.receive.is_none());
    log.setup(&mut owner, dtr(0));
    log.emit(Kind::UsbControllerFault);
    let result = poll(&mut owner, &mut log, 3, idle()).unwrap();
    assert!(result.transmit.is_none() && result.receive.is_some());
}

#[test]
fn recovery_requires_physical_ack_and_stops_further_output() {
    let mut owner = Composite::default();
    let mut log   = logger();
    assert!(log.configure(&mut owner, 0));
    let rx = poll(
                 &mut owner,
                 &mut log,
                 0,
                 Turn {
                     rx: Some(Idle),
                     tx: None,
                 },
             )
             .unwrap()
             .receive
             .unwrap();
    let response = poll(
                       &mut owner,
                       &mut log,
                       1,
                       Turn {
                           rx: Some(Complete((rx, b"recover\n"))),
                           tx: Some(Idle),
                       },
                   )
                   .unwrap();
    let (ack, line) = response.transmit.unwrap();
    assert!(line.starts_with(b"diagnostics requested"));
    assert!(response.receive.is_none());
    assert!(!owner.diagnostics().unwrap().take_recovery_request());
    let done = poll(
                   &mut owner,
                   &mut log,
                   2,
                   Turn {
                       rx: Some(Idle),
                       tx: Some(Complete(ack)),
                   },
               )
               .unwrap();
    assert!(done.receive.is_none() && done.transmit.is_none());
    assert!(owner.diagnostics().unwrap().take_recovery_request());
}

#[test]
fn terminal_close_discards_unsent_replies_but_preserves_submitted_recovery() {
    use mountweazle_core::composite::Reply;
    let dtr  = |value| [0x21, 0x22, value, 0, 0, 0, 0, 0];
    let idle = || Turn {
        rx: Some(Idle),
        tx: Some(Idle),
    };

    for command in [
        b"RECOVER\n".as_slice(),
        b"STATUS\n",
        b"FOLLOW TRACE\n",
        b"STATUS\nRECOVER\n",
    ] {
        let mut owner = Composite::default();
        let mut log   = logger();
        assert!(log.configure(&mut owner, 0));
        assert_eq!(log.setup(&mut owner, dtr(1)), Reply::Ack);
        let ticket = poll(&mut owner, &mut log, 0, idle())
                         .unwrap()
                         .receive
                         .unwrap();
        let queued = Turn {
            rx: Some(Complete((ticket, command))),
            tx: None,
        };
        assert!(
            poll(&mut owner, &mut log, 1, queued)
                .unwrap()
                .transmit
                .is_none()
        );
        assert_eq!(log.setup(&mut owner, dtr(0)), Reply::Ack);
        assert_eq!(log.setup(&mut owner, dtr(1)), Reply::Ack);
        let reopened = poll(&mut owner, &mut log, 2, idle()).unwrap();
        assert!(reopened.transmit.is_none());
        let current = reopened.receive.unwrap();
        let fresh   = Turn {
            rx: Some(Complete((current, b"STATUS\n"))),
            tx: Some(Idle),
        };
        let (ack, line) = poll(&mut owner, &mut log, 3, fresh)
                              .unwrap()
                              .transmit
                              .unwrap();
        assert!(line.starts_with(b"journal "));
        let port = owner.diagnostics().unwrap();
        assert!(port.sent(ack));
        assert!(!port.take_recovery_request());
    }

    for ack_first in [false, true] {
        let mut owner = Composite::default();
        let mut log   = logger();
        assert!(log.configure(&mut owner, 0));
        log.setup(&mut owner, dtr(1));
        let ticket  = poll(&mut owner, &mut log, 0, idle())
                          .unwrap()
                          .receive
                          .unwrap();
        let request = Turn {
            rx: Some(Complete((ticket, b"RECOVER\nSTATUS\n"))),
            tx: Some(Idle),
        };
        let (ack, line) = poll(&mut owner, &mut log, 1, request)
                              .unwrap()
                              .transmit
                              .unwrap();
        assert!(line.starts_with(b"diagnostics requested"));

        if ack_first {
            assert!(owner.diagnostics().unwrap().sent(ack));
        }

        log.setup(&mut owner, dtr(0));
        log.setup(&mut owner, dtr(1));
        let port = owner.diagnostics().unwrap();

        if !ack_first {
            assert!(!port.take_recovery_request());
            assert!(port.sent(ack));
        }

        assert!(port.take_recovery_request());
        assert!(!port.take_recovery_request());
        assert!(
            poll(&mut owner, &mut log, 2, idle())
                .unwrap()
                .transmit
                .is_none()
        );
    }
}

#[test]
fn stopped_out_can_be_retired_once_without_losing_first_reopened_command() {
    use mountweazle_core::{flash_service::State, native_usb::DiagnosticIo};
    let mut port = DiagnosticIo::default();
    let     dtr  = |value| [0x21, 0x22, value, 0, 0, 0, 0, 0];
    port.control(dtr(1), &[]);
    let fragment = port.arm_out().unwrap();
    assert_eq!(port.received(fragment, b"RECO", State::Idle), Some(4));
    let old = port.arm_out().unwrap();
    assert!(!port.retire_closed_out(old, true));
    port.control(dtr(0), &[]);
    assert!(!port.retire_closed_out(old, false));
    assert!(!port.retire_closed_out(fragment, true));
    assert!(port.arm_out().is_none());
    assert!(port.retire_closed_out(old, true));
    assert!(!port.retire_closed_out(old, true));
    port.control(dtr(1), &[]);
    let current = port.arm_out().unwrap();
    assert_eq!(port.received(old, b"VER\n", State::Idle),        None);
    assert_eq!(port.received(current, b"STATUS\n", State::Idle), Some(7));
    let (ack, reply) = port.send().unwrap();
    assert_eq!(reply, b"journal idle\r\n");
    assert!(port.sent(ack));
    assert!(!port.take_recovery_request());
    let interrupted = port.arm_out().unwrap();
    port.control(dtr(0), &[]);
    port.begin_reset();
    assert!(!port.retire_closed_out(interrupted, true));
    assert!(port.drain_reset(true));
}
