// SPDX-License-Identifier: MIT
use mountweazle_core::{
    composite::{Composite, Drained, Idle, Reply},
    events::{Kind, Severity},
    flash_service::State,
    journal_pools::{JournalPools, Pool},
    native_usb::{BULK_PACKET, DiagnosticIo, MASS_STORAGE},
    record::PAGE_BYTES,
    telemetry::ControllerLog,
    transport::Transport,
};
use std::num::NonZeroU32;

type Log = ControllerLog<2, 4, 8, PAGE_BYTES>;

fn logger() -> Log {
    Log::new(
        12,
        JournalPools::new(NonZeroU32::new(3).unwrap(), 1).unwrap(),
    )
}

fn receive(io: &mut DiagnosticIo, packet: &[u8]) {
    let ticket = io.arm_out().unwrap();
    assert_eq!(io.received(ticket, packet, State::Idle), Some(packet.len()));
}

fn read(io: &mut DiagnosticIo, log: &mut Log) -> String {
    let (ticket, bytes) = io.send_console(&mut log.console).unwrap();
    assert!(bytes.len() < usize::from(BULK_PACKET) && bytes.ends_with(b"\r\n"));
    let text = std::str::from_utf8(bytes).unwrap().to_owned();
    assert!(io.send_console(&mut log.console).is_none());
    assert!(io.sent(ticket));
    assert!(!io.sent(ticket));
    text
}

#[test]
fn all_levels_are_inclusive_and_invariant_under_packet_splits() {
    let levels = [
        ("TrAcE",    Kind::CommandAccepted),
        ("deBug",    Kind::DrainComplete),
        ("inFO",     Kind::DiagnosticRestored),
        ("WarNing",  Kind::BotReset),
        ("erRoR",    Kind::TransportFailure),
        ("criticaL", Kind::UsbControllerFault),
    ];

    for (threshold, (name, _)) in levels.iter().enumerate() {
        let line = format!("fOlLoW {name}\r\n");

        for split in 0..line.len() {
            let mut io  = DiagnosticIo::default();
            let mut log = logger();
            receive(&mut io, &line.as_bytes()[..split]);
            assert!(io.send_console(&mut log.console).is_none());
            receive(&mut io, &line.as_bytes()[split..]);
            assert_eq!(
                read(&mut io, &mut log),
                format!("OK following {}\r\n", name.to_ascii_uppercase())
            );
            assert!(log.sample(u64::MAX));

            for (_, kind) in levels {
                log.emit(kind);
            }

            for (level, kind) in &levels[threshold..] {
                assert_eq!(
                    read(&mut io, &mut log),
                    format!("{}us {} {kind:?}\r\n", u64::MAX, level.to_ascii_uppercase())
                );
            }

            assert!(io.send_console(&mut log.console).is_none());
        }
    }
}

#[test]
fn configured_filter_invalid_input_and_prioritized_commands() {
    let mut io  = DiagnosticIo::default();
    let mut log = logger();
    log.runtime_filter.usb = Some(Severity::Error);
    receive(&mut io, b"help\nFoLLoW\n");
    assert!(read(&mut io, &mut log).contains("FOLLOW"));
    assert!(read(&mut io, &mut log).contains("configured"));
    log.emit(Kind::BotReset);
    log.emit(Kind::TransportFailure);
    receive(&mut io, b"sTaTuS\r\nfollow typo\nfollow info extra\n");
    assert_eq!(read(&mut io, &mut log), "journal idle\r\n");

    for _ in 0..2 {
        assert!(read(&mut io, &mut log).starts_with("ERROR level"));
    }

    assert_eq!(read(&mut io, &mut log), "0us ERROR TransportFailure\r\n");
    receive(&mut io, &[b'x'; BULK_PACKET as usize]);
    receive(&mut io,  b"follow trace\nFOLLOW warn\n");
    assert!(read(&mut io, &mut log).starts_with("ERROR"));
    assert!(read(&mut io, &mut log).contains("WARNING"));
    log.emit(Kind::BotReset);
    receive(&mut io, b"sToP\n");
    assert!(read(&mut io, &mut log).contains("stopped"));
    log.emit(Kind::TransportFailure);
    assert!(io.send_console(&mut log.console).is_none());
    receive(&mut io, b"ReCoVer\n");
    assert!(!io.take_recovery_request());
    assert!(read(&mut io, &mut log).contains("next attach"));
    assert!(io.take_recovery_request());
}

#[test]
fn slow_reader_observes_loss_without_changing_history() {
    let mut io       = DiagnosticIo::default();
    let mut log      = logger();
    let mut baseline = logger();
    receive(&mut io, b"follow trace\n");
    let (ticket, _) = io.send_console(&mut log.console).unwrap();

    for _ in 0..100 {
        log.emit(Kind::CommandAccepted);
        baseline.emit(Kind::CommandAccepted);
    }

    for logger in [&mut log, &mut baseline] {
        logger.emit(Kind::BotReset);
        logger.emit(Kind::UsbControllerFault);
    }

    assert_eq!(log.suppressed(), baseline.suppressed());

    for pool in [Pool::Critical, Pool::Routine] {
        for index in 0..8 {
            assert_eq!(
                log.pools.service(pool).volatile_event(index),
                baseline.pools.service(pool).volatile_event(index)
            );
        }
    }

    for _ in 0..16 {
        assert_eq!(log.runtime.pop(), baseline.runtime.pop());
    }

    assert!(io.sent(ticket));
    receive(&mut io, b"stATs\n");
    assert_eq!(
        read(&mut io, &mut log),
        "stream observed=102 dropped=86\r\n"
    );
    assert_eq!(read(&mut io, &mut log), "WARN stream dropped=86\r\n");

    for _ in 0..15 {
        assert!(read(&mut io, &mut log).contains("CommandAccepted"));
    }

    assert!(read(&mut io, &mut log).contains("UsbControllerFault"));
}

#[test]
fn class_reset_preserves_subscription_close_and_bus_reset_revoke_it() {
    let mut owner     = Composite::default();
    let mut log       = logger();
    let mut transport = Transport::default();
    let     idle      = Idle {
        ep0       : true,
        bulk_out  : true,
        bulk_in   : true,
        storage   : true,
        cdc_out   : true,
        cdc_in    : true,
        cdc_notify: true,
    };
    assert!(log.configure(&mut owner, 0));
    assert_eq!(
        log.setup(&mut owner, [0x21, 0x22, 1, 0, 0, 0, 0, 0]),
        Reply::Ack
    );
    let io = owner.diagnostics().unwrap();
    receive(io, b"follow trace\n");
    read(io, &mut log);
    assert_eq!(
        log.setup(&mut owner, [0x21, 0xff, 0, 0, MASS_STORAGE, 0, 0, 0]),
        Reply::CancelStorage
    );
    assert!(read(owner.diagnostics().unwrap(), &mut log).contains("BotReset"));
    assert_eq!(
        log.drain(&mut owner, &mut transport, idle),
        Some(Drained::AckClassReset)
    );
    assert_eq!(
        log.setup(&mut owner, [0x21, 0x22, 0, 0, 0, 0, 0, 0]),
        Reply::Ack
    );
    let io = owner.diagnostics().unwrap();
    assert!(io.send_console(&mut log.console).is_none());
    receive(io, b"FOLLOW DEBUG\n");
    read(io, &mut log);
    log.emit(Kind::DrainComplete);
    let (late, _) = io.send_console(&mut log.console).unwrap();
    owner.bus_reset();
    assert_eq!(
        log.drain(&mut owner, &mut transport, idle),
        Some(Drained::Unconfigured)
    );
    assert!(log.configure(&mut owner, 0));
    let io = owner.diagnostics().unwrap();
    assert!(!io.sent(late));
    assert!(io.send_console(&mut log.console).is_none());
}

#[test]
fn sense_stream_pairs_codes_with_descriptions_at_max_uptime() {
    use mountweazle_core::sense::Sense;
    let mut io  = DiagnosticIo::default();
    let mut log = logger();
    receive(&mut io, b"FOLLOW TRACE\n");
    read(&mut io, &mut log);
    assert!(log.sample(u64::MAX));

    for condition in Sense::ALL.iter().copied() {
        log.check_condition(condition);
        let text = read(&mut io, &mut log);
        assert!(text.starts_with(&format!("{}us ", u64::MAX)));
        assert!(text.ends_with(&format!(" {condition}\r\n")));
    }

    log.check_condition(Sense::BadAddress);
    log.emit           (Kind::BotReset);
    log.check_condition(Sense::BadField);
    assert!(read(&mut io, &mut log).contains("DEBUG 05/21/00 LBA out of range"));
    assert!(read(&mut io, &mut log).ends_with("WARNING BotReset\r\n"));
    assert!(read(&mut io, &mut log).contains("DEBUG 05/24/00 Invalid CDB field"));
    receive(&mut io, b"FOLLOW ERROR\n");
    read(&mut io, &mut log);
    log.check_condition(Sense::BAD_OPCODE);
    log.check_condition(Sense::WRITE_ERROR);
    assert!(read(&mut io, &mut log).ends_with("ERROR 03/0C/00 Write error\r\n"));
    assert!(io.send_console(&mut log.console).is_none());
}

#[test]
fn sense_overflow_and_restart_never_relabel_another_event() {
    use mountweazle_core::sense::Sense;
    let mut io  = DiagnosticIo::default();
    let mut log = logger();
    receive(&mut io, b"FOLLOW TRACE\n");
    read(&mut io, &mut log);

    // Match the stream contract: 15 routine slots plus a reserved critical one.
    for _ in 0..15 {
        log.check_condition(Sense::Unreadable);
    }

    log.check_condition(Sense::Miscompare);
    log.emit           (Kind::UsbControllerFault);
    assert_eq!(read(&mut io, &mut log), "WARN stream dropped=1\r\n");

    for _ in 0..15 {
        assert!(read(&mut io, &mut log).ends_with("03/11/00 Unrecoverable read\r\n"));
    }

    assert!(read(&mut io, &mut log).ends_with("CRITICAL UsbControllerFault\r\n"));
    log.check_condition(Sense::BadParameter);
    receive(&mut io, b"FOLLOW DEBUG\n");
    read(&mut io, &mut log);
    log.check_condition(Sense::Miscompare);
    assert!(read(&mut io, &mut log).ends_with("0E/1D/00 Verify mismatch\r\n"));
    assert!(io.send_console(&mut log.console).is_none());
}

#[test]
fn memory_samples_require_explicit_verbose_follow_and_do_not_enter_history() {
    let mut io     = DiagnosticIo::default();
    let mut log    = logger();
    let     sample = mountweazle_core::console::MemorySample {
        thread_peak: 2212,
        irq_peak   : 144,
        arena_peak : 8192,
    };

    for level in [
        b"FOLLOW\n".as_slice(),
        b"follow error\n",
        b"follow debug\n",
        b"follow trace\n",
    ] {
        receive(&mut io, level);
        read(&mut io, &mut log);
        log.console.memory_sample(sample);

        if level == b"follow debug\n" || level == b"follow trace\n" {
            assert_eq!(
                read(&mut io, &mut log),
                "DEBUG peak_B thread=2212 irq=144 arena=8192\r\n"
            );
        }

        assert!(io.send_console(&mut log.console).is_none());
        assert!(log.runtime.peek(0).is_none());
    }
}
