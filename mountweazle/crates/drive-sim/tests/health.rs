// SPDX-License-Identifier: MIT
use mountweazle_drive_sim::health::*;
const ID: Identity = Identity {
    controller: 1,
    boot: 2,
    attach: 3,
    mechanism: 4,
    media_session: Some(5),
};

#[test]
fn truthful_order_survives_clock_adjustment_attach_and_reset() {
    let mut clock = Timeline::default();
    let hidden = Privacy::default();
    let first = clock.stamp(0, ID, hidden).unwrap();
    assert_eq!((first.sequence, first.host_utc_ms), (1, None));
    assert_eq!(
        (first.controller, first.mechanism, first.media_session),
        (None, None, None)
    );
    assert!(clock.synchronize(20, ID, Some(5000)));
    let full = Privacy {
        controller: true,
        mechanism: true,
        media_session: true,
    };
    let timed = clock.stamp(30, ID, full).unwrap();
    assert_eq!(
        (timed.controller, timed.mechanism, timed.media_session),
        (Some(1), Some(4), Some(5))
    );
    assert_eq!(timed.host_utc_ms, Some(5010));
    assert!(!clock.synchronize(29, ID, Some(4000)));
    assert!(clock.synchronize(30, ID, Some(4000)));
    let earlier = clock
        .stamp(30, Identity { attach: 6, ..ID }, hidden)
        .unwrap();
    assert_eq!(
        (earlier.sequence, earlier.attach, earlier.host_utc_ms),
        (3, 6, Some(4000))
    );
    assert!(clock.stamp(29, ID, hidden).is_none());
    assert!(clock.synchronize(31, ID, Some(u64::MAX)));
    assert_eq!(clock.stamp(32, ID, hidden).unwrap().host_utc_ms, None);
    let next = Identity { boot: 3, ..ID };
    assert!(clock.stamp(33, next, hidden).is_none());
    let reboot = Timeline::default().stamp(0, next, hidden).unwrap();
    assert_eq!(
        (reboot.boot, reboot.sequence, reboot.host_utc_ms),
        (3, 1, None)
    );
}

#[test]
fn controller_distinguishes_derived_direct_and_unsupported_observations() {
    use Attribute::*;
    let mut data = Observations {
        reset_cause: Some(8),
        stack_peak_bytes: Some(1000),
        dma_errors: Some(1),
        usb_errors: Some(2),
        clock_hz: Some(123),
        flash_erases: Some(5),
        ..Default::default()
    };
    for (key, value) in [
        (ResetCause, 8),
        (StackPeakBytes, 1000),
        (DmaErrors, 1),
        (UsbErrors, 2),
        (ClockHz, 123),
        (FlashErases, 5),
    ] {
        assert_eq!(data.read(key), Reading::Direct(value));
    }
    for key in [
        TemperatureMilliC,
        SupplyMv,
        MotorCurrentMa,
        IdlePermille,
        Rpm,
    ] {
        assert_eq!(data.read(key), Reading::Unavailable);
    }
    for cycles in [(0, 0), (5, 4)] {
        data.idle_and_total_cycles = Some(cycles);
        assert_eq!(data.read(IdlePermille), Reading::Unavailable);
    }
    data.idle_and_total_cycles = Some((1_000_000_000, 4_000_000_000));
    assert_eq!(data.read(IdlePermille), Reading::Derived(250));
}

#[test]
fn mechanism_history_distinguishes_sessions_from_distinct_media() {
    let mut history = History::new(ID);
    assert!(history.record(history.begin_observation(), false, None));
    assert_eq!(history.trend(2, 2), Trend::Unknown);
    assert!(history.record(history.begin_observation(), true, Some(7)));
    assert_eq!(history.trend(2, 2), Trend::Normal);
    let later = Identity {
        media_session: Some(6),
        ..ID
    };
    let original = history.new_session(later).unwrap();
    assert_eq!(original.identity(), ID);
    assert!(history.record(history.begin_observation(), true, Some(7)));
    assert!(history.record(history.begin_observation(), true, None));
    assert_eq!(history.trend(2, 2), Trend::Marginal);
    assert!(history.record(history.begin_observation(), true, Some(8)));
    assert_eq!(history.trend(2, 2), Trend::MultipleMediaFailures);
    assert_eq!(history.trend(0, 2), Trend::Unknown);
    assert!(history.new_session(later).is_none());
    assert!(
        history
            .new_session(Identity {
                controller: 8,
                ..ID
            })
            .is_none()
    );
    let replacement = Identity {
        mechanism: 9,
        media_session: None,
        ..ID
    };
    let previous = history.new_session(replacement).unwrap();
    assert_eq!(previous.identity(), later);
    assert_eq!(previous.counts(), (5, 4));
    assert_eq!(history.counts(), (0, 0));
    assert!(history.record(history.begin_observation(), false, None));
    assert_eq!(history.reset_stats().unwrap().counts(), (1, 0));
    assert_eq!(history.identity(), replacement);
    assert_eq!(history.counts(), (0, 0));
}

#[test]
fn snapshot_preserves_provenance_and_redacts_each_identifier_independently() {
    let mut clock = Timeline::default();
    let mut history = History::new(ID);
    assert!(history.record(history.begin_observation(), true, Some(981234)));
    assert_eq!(history.trend(1, 0), Trend::Unknown);
    let prior = history
        .new_session(Identity {
            mechanism: 9,
            media_session: None,
            ..ID
        })
        .unwrap();
    for controller in [false, true] {
        for mechanism in [false, true] {
            for media_session in [false, true] {
                let privacy = Privacy {
                    controller,
                    mechanism,
                    media_session,
                };
                let old = prior.snapshot(&mut clock, 10, privacy, 1, 1).unwrap();
                assert_eq!(old.stamp.controller, controller.then_some(ID.controller));
                assert_eq!(old.stamp.mechanism, mechanism.then_some(ID.mechanism));
                assert_eq!(old.stamp.media_session, media_session.then_some(5));
                assert_eq!(
                    (old.samples, old.failures, old.trend),
                    (1, 1, Trend::Marginal)
                );
                assert!(!format!("{old:?}").contains("981234"));
                let current = history.snapshot(&mut clock, 10, privacy, 1, 1).unwrap();
                assert_eq!(current.stamp.mechanism, mechanism.then_some(9));
                assert_eq!(current.stamp.media_session, None);
                assert_eq!(
                    (current.samples, current.failures, current.trend),
                    (0, 0, Trend::Unknown)
                );
                assert_eq!(current.stamp.sequence, old.stamp.sequence + 1);
            }
        }
    }
    assert!(
        history
            .snapshot(&mut clock, 9, Privacy::default(), 1, 1)
            .is_none()
    );
    let other = History::new(Identity { boot: 100, ..ID });
    assert!(
        other
            .snapshot(&mut clock, 11, Privacy::default(), 1, 1)
            .is_none()
    );
}

#[test]
fn delayed_results_cannot_cross_lifetimes_or_corrupt_failure_correlation() {
    for next in [
        Identity {
            boot: ID.boot + 1,
            ..ID
        },
        Identity {
            attach: ID.attach + 1,
            ..ID
        },
        Identity {
            media_session: None,
            ..ID
        },
        Identity {
            mechanism: ID.mechanism + 1,
            ..ID
        },
    ] {
        let mut history = History::new(ID);
        assert!(history.record(history.begin_observation(), true, Some(7)));
        let delayed = history.begin_observation();
        let archived = history.new_session(next).unwrap();
        assert_eq!(archived.session_counts(), (1, 1));
        let retained = u32::from(next.mechanism == ID.mechanism);
        assert_eq!(history.counts(), (retained, retained));
        assert_eq!(history.session_counts(), (0, 0));
        let mut timeline = Timeline::default();
        let snapshot = history
            .snapshot(&mut timeline, 0, Privacy::default(), 1, 1)
            .unwrap();
        assert_eq!(
            (snapshot.session_samples, snapshot.session_failures),
            (0, 0)
        );
        assert_eq!((snapshot.samples, snapshot.failures), (retained, retained));
        history.new_session(ID).unwrap();
        let before = history;
        assert!(!history.record(delayed, true, Some(8)));
        assert_eq!(history, before);
        assert!(history.record(history.begin_observation(), true, Some(7)));
        assert_eq!(history.trend(1, 1), Trend::Marginal);
        assert_eq!(history.session_counts(), (1, 1));
    }
}

#[test]
fn peer_and_pre_reset_observations_cannot_modify_current_statistics() {
    let peer = History::new(Identity {
        mechanism: ID.mechanism + 1,
        ..ID
    });
    let mut history = History::new(ID);
    assert!(!history.record(peer.begin_observation(), true, Some(1)));
    let old = history.begin_observation();
    let pending = history.begin_observation();
    assert!(history.new_session(ID).is_none());
    assert!(history.record(pending, false, None));
    let archived = history.reset_stats().unwrap();
    assert_eq!(archived.session_counts(), (1, 0));
    assert!(!history.record(old, true, Some(2)));
    assert_eq!(history.session_counts(), (0, 0));
    assert_eq!(history.counts(), (0, 0));
    assert!(history.record(history.begin_observation(), false, None));
    assert_eq!(history.session_counts(), (1, 0));
}

#[test]
fn synchronization_before_first_event_is_scoped_and_withdrawable() {
    let mut clock = Timeline::default();
    let hidden = Privacy::default();
    assert!(clock.synchronize(4, ID, Some(90)));
    for foreign in [
        Identity {
            controller: 7,
            ..ID
        },
        Identity { boot: 8, ..ID },
    ] {
        assert!(!clock.synchronize(10, foreign, None));
        assert!(clock.stamp(10, foreign, hidden).is_none());
    }
    let old = clock.stamp(6, ID, hidden).unwrap();
    assert_eq!(old.host_utc_ms, Some(92));
    assert!(clock.synchronize(6, ID, None));
    let new = clock.stamp(6, ID, hidden).unwrap();
    assert_eq!(new.sequence, old.sequence + 1);
    assert_eq!((new.host_anchor, new.host_utc_ms), (None, None));
    assert_eq!(
        old.host_anchor,
        Some(HostAnchor {
            uptime_ms: 4,
            utc_ms: 90
        })
    );
}

#[test]
fn unassociated_failures_cannot_suggest_multiple_failed_disks() {
    let mut history = History::new(Identity {
        media_session: None,
        ..ID
    });
    for key in [1, 2] {
        assert!(history.record(history.begin_observation(), true, Some(key)));
    }
    assert_eq!(history.counts(), (2, 2));
    assert_eq!(history.trend(2, 2), Trend::Marginal);
    history.new_session(ID).unwrap();
    assert!(history.record(history.begin_observation(), true, Some(3)));
    assert_eq!(history.trend(2, 2), Trend::Marginal);
}

#[test]
fn local_metric_names_are_distinct_and_media_counts_follow_session_lifetime() {
    use Attribute::*;
    let mut names = std::collections::BTreeSet::new();
    for attribute in [
        ResetCause,
        IdlePermille,
        StackPeakBytes,
        DmaErrors,
        UsbErrors,
        ClockHz,
        FlashErases,
        TemperatureMilliC,
        SupplyMv,
        MotorCurrentMa,
        Rpm,
        IndexJitterUs,
        SpinUpMs,
        MotorRuntimeMs,
        MediaSamples,
        MediaFailures,
    ] {
        let (name, unit) = attribute.metadata();
        assert!(names.insert(name));
        assert!(!unit.is_empty());
    }
    assert_eq!(IndexJitterUs.metadata(), ("mechanism.index_jitter", "µs"));
    let mut history = History::new(ID);
    assert_eq!(history.read(MediaFailures), Reading::Derived(0));
    for failed in [true, false] {
        assert!(history.record(history.begin_observation(), failed, None));
    }
    assert_eq!(history.read(MediaSamples), Reading::Derived(2));
    assert_eq!(history.read(MediaFailures), Reading::Derived(1));
    assert_eq!(history.read(ClockHz), Reading::Unavailable);
    history
        .new_session(Identity {
            media_session: None,
            ..ID
        })
        .unwrap();
    assert_eq!(history.read(MediaFailures), Reading::Unavailable);
    assert_eq!(history.read(MediaSamples), Reading::Unavailable);
}

#[test]
fn journal_projection_refuses_truncation_and_time_wrap() {
    use mountweazle_core::events::Kind;
    let mut stamp = Timeline::default()
        .stamp(0, ID, Privacy::default())
        .unwrap();
    let largest = u64::from(u32::MAX);
    stamp.boot = largest;
    stamp.sequence = largest;
    stamp.uptime_ms = u64::MAX / 1000;
    let valid = stamp.journal_event(Kind::BotReset).unwrap();
    assert_eq!((valid.boot_id, valid.sequence), (u32::MAX, u32::MAX));
    assert_eq!(valid.uptime_us, stamp.uptime_ms * 1000);
    stamp.uptime_ms += 1;
    assert!(stamp.journal_event(Kind::BotReset).is_none());
    stamp.uptime_ms = 0;
    stamp.sequence += 1;
    assert!(stamp.journal_event(Kind::BotReset).is_none());
    stamp.sequence = largest;
    stamp.boot += 1;
    assert!(stamp.journal_event(Kind::BotReset).is_none());
}
