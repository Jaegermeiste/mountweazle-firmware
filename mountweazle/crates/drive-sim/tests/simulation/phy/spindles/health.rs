// SPDX-License-Identifier: MIT
use super::*;
use mountweazle_drive_sim::mechanism::{Monitor, ReadResult, Report, Thresholds};

const ID: Identity = Identity {
    controller: 11,
    boot: 4,
    attach: 2,
    mechanism: 17,
    media_session: Some(7),
};
const LIMITS: Thresholds = Thresholds {
    max_spin_up_ms: 80,
    max_jitter_ms: 1,
    min_samples: 2,
    min_failures: 2,
};
fn report(monitor: &Monitor, bus: &Bus, clock: &mut Timeline) -> Report {
    monitor
        .report(bus.controller(), clock, Privacy::default(), LIMITS)
        .unwrap()
}

#[test]
fn historical_post_cannot_supply_live_speed_or_stability() {
    let mut rig = Rig::new([360, 300]);
    let mut clock = Timeline::default();
    let fast = Monitor::new(1, ID, None);
    let slow = Monitor::new(
        0,
        Identity {
            mechanism: 18,
            ..ID
        },
        None,
    );
    rig.through(1648);
    let prior = report(&fast, &rig.bus, &mut clock);
    assert_eq!(prior.rotation_post, Outcome::Pass);
    assert_eq!(prior.speed, Reading::Unavailable);
    assert_eq!(prior.startup, Outcome::Pass);
    assert_eq!(
        report(&slow, &rig.bus, &mut clock).startup,
        Outcome::Warning
    );
    let read = rig
        .turn(1648, begin(1, Access::Read), None)
        .unwrap()
        .unwrap();
    rig.through(1815);
    assert_eq!(
        report(&fast, &rig.bus, &mut clock).speed,
        Reading::Unavailable
    );
    rig.through(1981);
    let first = report(&fast, &rig.bus, &mut clock);
    assert_eq!(first.speed, Reading::Derived(361));
    assert_eq!(first.stability, Outcome::Unavailable);
    rig.through(2148);
    let steady = report(&fast, &rig.bus, &mut clock);
    assert_eq!(steady.stability, Outcome::Pass);
    assert_eq!(steady.jitter, Reading::Derived(1000));
    assert_eq!(steady.speed, Reading::Derived(359));
    let strict = fast
        .report(
            rig.bus.controller(),
            &mut clock,
            Privacy::default(),
            Thresholds {
                max_jitter_ms: 0,
                ..LIMITS
            },
        )
        .unwrap();
    assert_eq!(strict.stability, Outcome::Warning);
    assert_eq!(
        report(&slow, &rig.bus, &mut clock).speed,
        Reading::Unavailable
    );
    assert_eq!(rig.turn(2148, Command::Finish(read), None), Ok(None));
    assert_eq!(
        report(&fast, &rig.bus, &mut clock).speed,
        Reading::Unavailable
    );
    let mut missing = Rig::new([0, 300]);
    missing.through(2025);
    let snapshot = report(&fast, &missing.bus, &mut Timeline::default());
    assert_eq!(snapshot.startup, Outcome::Unavailable);
    assert_eq!(snapshot.rotation_post, Outcome::Unavailable);
    assert_eq!(snapshot.history.samples, 0);
}

#[test]
fn a_live_warning_expires_at_the_index_deadline_without_inventing_a_disk_failure() {
    let mut rig = Rig::new([360, 300]);
    rig.through(1648);
    let mut clock = Timeline::default();
    let monitor = Monitor::new(1, ID, None);
    rig.rpm[0] = 300;
    let ticket = rig
        .turn(1648, begin(1, Access::Read), None)
        .unwrap()
        .unwrap();
    rig.through(1981);
    assert_eq!(
        report(&monitor, &rig.bus, &mut clock).stability,
        Outcome::Warning
    );
    rig.rpm[0] = 0;
    rig.through(2480);
    assert_eq!(
        report(&monitor, &rig.bus, &mut clock).speed,
        Reading::Derived(300)
    );
    rig.through(2481);
    let snapshot = report(&monitor, &rig.bus, &mut clock);
    assert_eq!(snapshot.speed, Reading::Unavailable);
    assert_eq!(snapshot.history.failures, 0);
    assert_eq!(rig.turn(2481, Command::Finish(ticket), None), Ok(None));
}

fn read(bus: &mut Bus, now: u64, generation: u64) -> Ticket {
    bus.turn(
        now,
        GOOD,
        [
            Some((CLEAR, SIGNAL)),
            Some((
                CLEAR,
                Signals {
                    generation: Some(generation),
                    ..SIGNAL
                },
            )),
        ],
        Command::Begin {
            role: 0,
            access: Access::Read,
            generation,
            duration_ms: 1000,
        },
        &mut |job| {
            #[cfg(mw_phy_abi)]
            assert_eq!(dispatch(job, BOTH), job);
            assert_eq!(job.select, 2);
            true
        },
    )
    .unwrap()
    .unwrap()
}

#[test]
fn confirmed_keys_correlate_only_completed_reads_and_stay_private() {
    let mut bus = started();
    let mut monitor = Monitor::new(0, ID, Some(123456));
    let mut clock = Timeline::default();
    assert!(clock.synchronize(2025, ID, Some(8000)));
    for (generation, key, trend) in [
        (7, Some(123456), Trend::Unknown),
        (8, Some(123456), Trend::Marginal),
        (9, None, Trend::Marginal),
        (10, Some(654321), Trend::MultipleMediaFailures),
    ] {
        let now = 2025 + 10 * (generation - 7);
        let ticket = read(&mut bus, now, generation);
        if generation != 7 {
            assert!(!monitor.begin(bus.controller(), ticket));
            assert!(
                monitor
                    .report(bus.controller(), &mut clock, Privacy::default(), LIMITS)
                    .is_none()
            );
            monitor
                .change_session(
                    Identity {
                        media_session: Some(generation),
                        ..ID
                    },
                    key,
                )
                .unwrap();
        }
        assert!(monitor.begin(bus.controller(), ticket));
        assert!(!monitor.begin(bus.controller(), ticket));
        assert!(monitor.complete(bus.controller(), ticket, ReadResult::Unreadable));
        assert!(!monitor.complete(bus.controller(), ticket, ReadResult::Unreadable));
        let snapshot = report(&monitor, &bus, &mut clock);
        assert_eq!(snapshot.history.trend, trend);
        assert_eq!(snapshot.history.session_failures, 1);
        assert_eq!(snapshot.history.stamp.sequence, generation - 6);
        assert_eq!(snapshot.history.stamp.host_utc_ms, Some(8000 + now - 2025));
        assert_eq!(snapshot.history.stamp.media_session, None);
        assert_eq!(snapshot.history.stamp.mechanism, None);
        assert!(!format!("{snapshot:?}").contains("123456"));
        assert_eq!(
            bus.turn(
                now,
                GOOD,
                [
                    Some((CLEAR, SIGNAL)),
                    Some((
                        CLEAR,
                        Signals {
                            generation: Some(generation),
                            ..SIGNAL
                        }
                    ))
                ],
                Command::Finish(ticket),
                &mut |_| true
            ),
            Ok(None)
        );
    }
    assert!(
        monitor
            .change_session(Identity { boot: 5, ..ID }, None)
            .is_none()
    );
    let replacement = Identity {
        mechanism: 19,
        media_session: Some(10),
        ..ID
    };
    assert!(monitor.change_session(replacement, None).is_none());
    assert_eq!(monitor.into_history().counts(), (4, 4));
    let replacement = Monitor::new(
        0,
        Identity {
            media_session: None,
            ..replacement
        },
        None,
    );
    let fresh = report(&replacement, &cold(), &mut Timeline::default());
    assert_eq!(fresh.history.samples, 0);
    assert_eq!(fresh.runtime_ms, 0);
    assert_eq!(fresh.home, Outcome::Skipped);
}

#[test]
fn cancellations_resets_and_peer_callbacks_cannot_create_failure_counts() {
    let mut bus = started();
    let mut monitor = Monitor::new(0, ID, Some(42));
    let peer = Monitor::new(
        1,
        Identity {
            mechanism: 18,
            ..ID
        },
        Some(43),
    );
    let mut clock = Timeline::default();
    let ticket = read(&mut bus, 2025, 7);
    assert!(monitor.begin(bus.controller(), ticket));
    assert_eq!(
        run(&mut bus, 3025, GOOD, BOTH, Command::Safety).0.transfer,
        0
    );
    assert!(!monitor.complete(bus.controller(), ticket, ReadResult::Unreadable));
    // New lease without a matching dispatch cannot consume an earlier sample.
    let next = read(&mut bus, 3026, 7);
    assert!(!monitor.complete(bus.controller(), next, ReadResult::Unreadable));
    assert!(monitor.begin(bus.controller(), next));
    assert!(!monitor.complete(bus.controller(), ticket, ReadResult::Unreadable));
    assert_eq!(monitor.reset_stats().unwrap().counts(), (0, 0));
    assert!(!monitor.complete(bus.controller(), next, ReadResult::Unreadable));
    assert!(!monitor.begin(bus.controller(), next));
    assert_eq!(
        run(&mut bus, 3027, GOOD, BOTH, Command::Finish(next)).1,
        Ok(None)
    );
    let current = read(&mut bus, 3028, 7);
    assert!(monitor.begin(bus.controller(), current));
    assert!(clock.synchronize(3028, ID, Some(9000)));
    assert_eq!(run(&mut bus, 3053, GOOD, BOTH, Command::Safety).1, Ok(None));
    assert!(clock.synchronize(3053, ID, Some(100)));
    assert!(monitor.complete(bus.controller(), current, ReadResult::Success));
    let snapshot = report(&monitor, &bus, &mut clock);
    assert_eq!(snapshot.last_read_ms, Some(25));
    assert_eq!(snapshot.history.stamp.host_utc_ms, Some(100));
    assert_eq!(
        (snapshot.history.samples, snapshot.history.failures),
        (1, 0)
    );
    assert_eq!(report(&peer, &bus, &mut clock).history.samples, 0);
    assert_eq!(
        run(&mut bus, 3054, GOOD, BOTH, Command::Finish(current)).1,
        Ok(None)
    );
    let canceled = read(&mut bus, 3055, 7);
    assert!(monitor.begin(bus.controller(), canceled));
    assert_eq!(
        run(&mut bus, 3056, GOOD, BOTH, Command::Stop(0)).1,
        Ok(None)
    );
    assert!(!monitor.complete(bus.controller(), canceled, ReadResult::Unreadable));
    assert_eq!(report(&monitor, &bus, &mut clock).history.samples, 1);
}

#[test]
fn fault_is_local_and_clock_regression_never_creates_a_duration() {
    let mut bus = started();
    let mut monitor = Monitor::new(0, ID, None);
    let mut peer = Monitor::new(
        1,
        Identity {
            mechanism: 18,
            ..ID
        },
        None,
    );
    let mut timeline = Timeline::default();
    let ticket = read(&mut bus, 2050, 7);
    assert!(monitor.begin(bus.controller(), ticket));
    assert!(!peer.begin(bus.controller(), ticket));
    let fault = Signals {
        fault: true,
        ..SIGNAL
    };
    bus.turn(
        2051,
        GOOD,
        [Some((CLEAR, SIGNAL)), Some((CLEAR, fault))],
        Command::Safety,
        &mut |job| job.transfer == 0,
    )
    .unwrap();
    assert!(!monitor.complete(bus.controller(), ticket, ReadResult::Unreadable));
    let failed = report(&monitor, &bus, &mut timeline);
    assert_eq!(failed.fault, Some(Fault::Mechanism));
    assert_eq!(failed.history.failures, 0);
    assert_eq!(report(&peer, &bus, &mut timeline).fault, None);
    assert_eq!(
        run(&mut bus, 2000, GOOD, BOTH, Command::Safety).1,
        Err(Denied::Clock)
    );
    assert!(
        peer.report(bus.controller(), &mut timeline, Privacy::default(), LIMITS)
            .is_none()
    );

    // Two reconstructed controllers can have the same local ticket number.
    // Defend against accidental replay from an earlier clock domain.
    let mut later = started();
    let mut earlier = started();
    let mut observer = Monitor::new(0, ID, None);
    let other = read(&mut later, 2200, 7);
    assert!(observer.begin(later.controller(), other));
    assert_eq!(read(&mut earlier, 2025, 7), other);
    assert!(!observer.complete(earlier.controller(), other, ReadResult::Success));
    assert_eq!(observer.into_history().counts(), (0, 0));
}

#[test]
fn monitor_host_footprint() {
    use std::mem::size_of;
    println!(
        "Monitor {} Report {} Bus {}",
        size_of::<Monitor>(),
        size_of::<Report>(),
        size_of::<Bus>()
    );
    assert!(size_of::<Monitor>() <= 256);
    assert!(size_of::<Report>() <= 256);
}

#[path = "health/durability.rs"]
mod durability;

#[path = "health/export.rs"]
mod export;
