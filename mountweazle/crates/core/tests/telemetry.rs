// SPDX-License-Identifier: MIT
use mountweazle_core::{
    composite::Composite,
    events::{Filter, Kind, Severity},
    journal_pools::{JournalPools, Pool},
    record::PAGE_BYTES,
    scsi::Sense,
    snapshot::StagedError,
    telemetry::ControllerLog,
    transport::{Error, Phase, Transport},
};
use std::num::NonZeroU32;

type Log = ControllerLog<2, 4, 8, PAGE_BYTES>;

fn logger() -> Log {
    Log::new(
        41,
        JournalPools::new(NonZeroU32::new(3).unwrap(), 1).unwrap(),
    )
}

#[test]
fn traffic_burst_has_independent_runtime_and_persistence_windows() {
    let mut log = logger();
    log.runtime_filter.usb = Some(Severity::Trace);
    log.persistent_filter  = Filter::new(Severity::Trace);

    for _ in 0..10_000 {
        log.emit(Kind::CommandAccepted);
        log.emit(Kind::BotReset);
    }

    let command = log.runtime.pop().unwrap();
    let reset   = log.runtime.pop().unwrap();
    assert_eq!(
        (command.kind, reset.kind),
        (Kind::CommandAccepted, Kind::BotReset)
    );
    assert!(log.runtime.pop().is_none());
    assert_eq!(log.suppressed(), (19_998, 9_999, 0));
    let history = log.pools.service(Pool::Routine);
    assert_eq!(history.volatile_event(0), Some(reset));
    assert_eq!(history.volatile_event(1), None);
    assert_eq!(history.dropped(),         0);
    assert!(log.sample(1_000_000));
    log.emit(Kind::BotReset);
    assert_eq!(log.runtime.pop().unwrap().uptime_us,               1_000_000);
    assert_eq!(log.pools.service(Pool::Routine).volatile_event(1), None);
    assert!(!log.sample(0));
    log.emit(Kind::BotReset);
    assert!(log.runtime.pop().is_none());
    assert!(log.sample(60_000_000));
    log.emit(Kind::BotReset);
    let next = log.runtime.pop().unwrap();
    assert_eq!(next.boot_id,  41);
    assert_eq!(next.sequence, 4);
    assert_eq!(
        log.pools.service(Pool::Routine).volatile_event(1),
        Some(next)
    );
}

#[test]
fn local_errors_keep_their_protocol_result_and_do_not_log_user_data() {
    let mut log       = logger();
    let mut owner     = Composite::default();
    let mut transport = Transport::default();
    assert!(log.configure(&mut owner, 0));
    assert!(matches!(
        log.command(&owner, &mut transport, b"short"),
        Err(Error::Wrapper(_))
    ));
    assert_eq!(transport.phase(), Phase::HaltBoth);
    assert_eq!(
        log.command(&owner, &mut transport, b"late"),
        Err(Error::WrongPhase)
    );
    log.check_condition(Sense::BAD_OPCODE); // debug only
    log.check_condition(Sense::WRITE_ERROR);
    log.validation     (Err(&StagedError::ProfileName));

    for expected in [
        Kind::UsbConfigured,
        Kind::InvalidWrapper,
        Kind::TransportFailure,
        Kind::StagingWriteFailed,
        Kind::SettingsRejected,
    ] {
        assert_eq!(log.runtime.pop().unwrap().kind, expected);
    }

    assert!(log.runtime.pop().is_none());
}

#[test]
fn overrides_never_suppress_critical_history_or_feed_journal_back_into_itself() {
    let mut log = logger();
    log.runtime_filter.settings       = Some(Severity::Debug);
    log.persistent_filter.diagnostics = Some(Severity::Critical);
    log.emit           (Kind::SettingsValidated);
    log.check_condition(Sense::PROTECTED);
    log.emit           (Kind::JournalUnavailable);

    for _ in 0..2 {
        log.emit(Kind::UsbControllerFault);
    }

    for kind in [
        Kind::SettingsValidated,
        Kind::ProtectedWrite,
        Kind::JournalUnavailable,
        Kind::UsbControllerFault,
        Kind::UsbControllerFault,
    ] {
        assert_eq!(log.runtime.pop().unwrap().kind, kind);
    }

    assert!(log.pools.service(Pool::Routine).volatile_event(0).is_none());
    let faults = log.pools.service(Pool::Critical);

    for index in 0..2 {
        assert_eq!(
            faults.volatile_event(index).unwrap().kind,
            Kind::UsbControllerFault
        );
    }

    assert!(faults.volatile_event(2).is_none());
}

#[test]
fn live_console_distinguishes_empty_and_lost_diagnostic_staging() {
    use mountweazle_core::{
        diagnostic_fat::{Volume, Workspace},
        diagnostic_store::{Bank, Mount},
    };
    let mut log   = logger();
    let mut owner = Composite::default();
    assert!(log.configure(&mut owner, 0));
    let io   = owner.diagnostics().unwrap();
    let rx   = io.arm_out().unwrap();
    let line = b"follow\n";
    assert_eq!(
        io.received(rx, line, log.pools.diagnostic_state()),
        Some(line.len())
    );
    let (start, _) = io.send_console(&mut log.console).unwrap();
    assert!(io.sent(start));
    let mut workspace       = Workspace::empty();
    let mut volume          = Volume::new(b"", b"", &mut workspace).unwrap();
    let     erased   : Bank = [[0xff; PAGE_BYTES]; 3];
    assert_eq!(log.mount(&mut volume, [&erased, &erased]), Ok(Mount::Empty));
    let mut torn = erased;
    torn[0][0] = 0;
    assert_eq!(
        log.mount(&mut volume, [&torn, &erased]),
        Ok(Mount::RebuiltAfterLoss)
    );

    for expected in [
        b"0us INFO DiagnosticRestored\r\n".as_slice(),
        b"0us ERROR StagingLost\r\n",
    ] {
        let (ticket, bytes) = io.send_console(&mut log.console).unwrap();
        assert_eq!(bytes, expected);
        assert!(io.sent(ticket));
    }
}
