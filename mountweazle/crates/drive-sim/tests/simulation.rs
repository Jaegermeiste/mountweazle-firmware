// SPDX-License-Identifier: MIT
use mountweazle_drive_sim::{controller::*, health::*, motion_queue::*, profile::*};

const LIMIT: Envelope = Envelope {
    cylinders: 80,
    heads: 2,
    min_step_ms: 4,
    min_settle_ms: 8,
    max_settle_ms: 20,
    min_spin_ms: 500,
    min_gap_ms: 600,
    rpm: 300,
    writes_supported: true,
};
const MECHANISM: Mechanism = Mechanism {
    writable: true,
    ..BENCH
};
const GOOD: Checks = Checks {
    clock: Outcome::Pass,
    memory: Outcome::Pass,
    config: Outcome::Pass,
    storage: Outcome::Pass,
    journal: Outcome::Pass,
    transport: Outcome::Pass,
    compatibility: Outcome::Pass,
    write_gate_control: Outcome::Pass,
};
const MEDIA: Recording = Recording {
    cylinders: BENCH.cylinders,
    heads: BENCH.heads,
    double_step: false,
};
const TARGET: WriteTarget = WriteTarget {
    generation: 7,
    media: MEDIA,
    cylinder: 0,
    head: 0,
};
const WRITE: Access = Access::Write(TARGET);
const SAMPLE: WriteSample = WriteSample {
    target: TARGET,
    period_ms: 200,
    observed_ms: 2025,
};
const SIGNAL: Signals = Signals {
    write_sample: Some(SAMPLE),
    track_zero: Some(true),
    index_edge: false,
    generation: Some(7),
    writable_media: true,
    physical_wp: Some(false),
    board_enable: true,
    policy_allows: true,
    preservation: false,
    owner_confirmed: true,
    fault: false,
};
const CONFIG: &str = "[system]\nschema_version=1\n[drive_a]\nphysical_unit=1\ninstance_id=first\nprofile=lab\n[profile.lab]\nhead_settle_ms=12\n";
fn tested(unit: usize) -> Option<Profile> {
    Some(
        Profile::checked(unit, MECHANISM, LIMIT, Some(MECHANISM))
            .unwrap()
            .with_post_seek(PostSeek::Minimal),
    )
}
fn pair() -> Controller<2> {
    Controller::new([tested(1), tested(0)], 2, GOOD).unwrap()
}

#[test]
fn existing_settings_bind_to_physical_envelopes_and_exact_evidence() {
    let catalog = [("lab", MECHANISM)];
    let load = |text: &str| {
        configured_pair(
            text.as_bytes(),
            &catalog,
            [None, Some(LIMIT)],
            [
                None,
                Some(FixtureEvidence {
                    instance: "first",
                    mechanism: MECHANISM,
                }),
            ],
        )
    };
    let [Some(profile), None] = load(CONFIG).unwrap() else {
        panic!("expected one drive")
    };
    assert_eq!(profile.unit(), 1);
    assert!(profile.write_capable());
    let replacement = load(&CONFIG.replace("first", "second")).unwrap()[0].unwrap();
    assert!(!replacement.tested());
    assert!(!replacement.write_capable());
    assert_eq!(
        configured_pair(
            CONFIG.as_bytes(),
            &[(
                "lab",
                Mechanism {
                    heads: 0,
                    ..MECHANISM
                }
            )],
            [Some(LIMIT); 2],
            [None; 2]
        ),
        Err(Invalid::Capability)
    );
    let custom = load(&CONFIG.replace("12", "16")).unwrap()[0].unwrap();
    assert_eq!(custom.declared().settle_ms, 16);
    assert!(!custom.tested());
    assert!(!custom.write_capable());
    let mut unknown = Controller::new([Some(custom)], 2, GOOD).unwrap();
    unknown.tick(0, GOOD, [SIGNAL]).unwrap();
    assert_eq!(unknown.motion(0).unwrap().home, Outcome::Unavailable);
    assert_eq!(unknown.request_motor(0), Err(Denied::Unsafe));
    for invalid in ["0", "7", "21", "999999999999999999999", "-9", "junk"] {
        assert_eq!(load(&CONFIG.replace("12", invalid)), Err(Invalid::Settings));
    }
    assert_eq!(
        load(&CONFIG.replace("unit=1", "unit=0")),
        Err(Invalid::Settings)
    );
    for invalid in [
        &[][..],
        &[("", BENCH)],
        &[("LAB", BENCH), ("lab", BENCH)],
        &[("lab", BENCH); 9],
    ] {
        assert_eq!(
            configured_pair(CONFIG.as_bytes(), invalid, [Some(LIMIT); 2], [None; 2]),
            Err(Invalid::Profile)
        );
    }
}

#[test]
fn reject_outside_limits_and_invalid_topologies() {
    for invalid in [
        Mechanism {
            cylinders: 81,
            ..BENCH
        },
        Mechanism { heads: 0, ..BENCH },
        Mechanism {
            step_ms: 3,
            ..BENCH
        },
        Mechanism {
            spin_ms: 499,
            ..BENCH
        },
        Mechanism {
            idle_ms: 1,
            ..BENCH
        },
        Mechanism {
            start_gap_ms: 599,
            ..BENCH
        },
        Mechanism {
            index_timeout_ms: 199,
            ..BENCH
        },
        Mechanism { rpm: 0, ..BENCH },
        Mechanism {
            settle_ms: u32::MAX,
            ..BENCH
        },
        Mechanism {
            idle_ms: u32::MAX,
            ..BENCH
        },
    ] {
        assert!(Profile::checked(0, invalid, LIMIT, Some(invalid)).is_err());
    }
    assert!(
        Profile::checked(
            0,
            MECHANISM,
            Envelope {
                writes_supported: false,
                ..LIMIT
            },
            None
        )
        .is_err()
    );
    assert!(Controller::new([tested(0), tested(0)], 2, GOOD).is_err());
    assert!(Controller::new([tested(2)], 2, GOOD).is_err());
    assert!(Controller::new([], 0, GOOD).is_err());
    let mut third = Controller::new([None, None, tested(2)], 3, GOOD).unwrap();
    for time in 0..=2 {
        third.tick(time, GOOD, [SIGNAL; 3]).unwrap();
    }
    assert_eq!(third.selected_unit(), Some(2));
    assert_eq!(third.request_motor(usize::MAX), Err(Denied::InvalidUnit));
    assert!(third.motion(3).is_none());
}

#[test]
fn post_orders_roles_skips_absent_index_and_does_not_repeat_on_reset() {
    let mut sim = pair();
    assert_eq!(sim.request_motor(1), Err(Denied::Busy));
    for now in [0, 500, 512, 1012, 1013, 1513, 1525, 2025] {
        sim.tick(now, GOOD, [SIGNAL; 2]).unwrap();
        let expected = match now {
            0..=512 => Some(1),
            1013..=1525 => Some(0),
            _ => None,
        };
        assert_eq!(sim.selected_unit(), expected);
    }
    assert!(!sim.post_pending());
    for role in 0..2 {
        let state = sim.motion(role).unwrap();
        assert_eq!(state.home, Outcome::Pass);
        assert_eq!(state.steps, 0);
        assert_eq!(state.rotation, Outcome::Unavailable);
        assert!(state.rpm().is_none());
    }
    sim.reset();
    sim.tick(5000, GOOD, [SIGNAL; 2]).unwrap();
    assert!(!sim.post_pending());
    assert_eq!(sim.motion(0).unwrap().starts, 1);
    sim.fresh_attach();
    sim.tick(5001, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(0).unwrap().starts, 2);
}

#[test]
fn bounded_home_stuck_sensor_and_slow_scheduler_isolate_failure() {
    let mut sim = pair();
    let low = Signals {
        track_zero: Some(false),
        ..SIGNAL
    };
    for step in 0..80 {
        sim.tick(step * 4, GOOD, [low, SIGNAL]).unwrap();
    }
    assert_eq!(sim.motion(0).unwrap().steps, 79);
    assert_eq!(sim.motion(0).unwrap().fault, Some(Fault::Travel));
    for now in [320, 820, 832, 1332] {
        sim.tick(now, GOOD, [low, SIGNAL]).unwrap();
    }
    assert_eq!(sim.request_motor(0), Err(Denied::Unavailable));
    let read = sim.begin(1, Access::Read, 7, 100).unwrap();
    assert!(sim.finish(read));
    sim.fresh_attach();
    sim.tick(1400, GOOD, [low, SIGNAL]).unwrap();
    // Reattachment to the same mechanism cannot renew exhausted travel.
    assert_eq!(sim.motion(0).unwrap().fault, Some(Fault::Travel));
    assert_eq!(sim.motion(0).unwrap().steps, 79);
    let mut sim = pair();
    sim.tick(1400, GOOD, [low, SIGNAL]).unwrap();
    sim.tick(5000, GOOD, [low, SIGNAL]).unwrap();
    assert_eq!(sim.motion(0).unwrap().fault, Some(Fault::Timeout));
    assert_eq!(sim.motion(0).unwrap().steps, 1);
    sim.tick(
        5001,
        GOOD,
        [Signals {
            track_zero: None,
            ..SIGNAL
        }; 2],
    )
    .unwrap();
    assert_eq!(sim.motion(1).unwrap().fault, Some(Fault::Sensor));
}

fn ready() -> Controller<2> {
    let mut sim = pair();
    for now in [0, 500, 512, 1012, 1013, 1513, 1525, 2025] {
        sim.tick(now, GOOD, [SIGNAL; 2]).unwrap();
    }
    sim
}

#[test]
fn motor_cancellation_cannot_shorten_exclusion_and_idle_is_independent() {
    for reset in [false, true] {
        let mut sim = ready();
        sim.reset();
        sim.request_motor(0).unwrap();
        sim.request_motor(1).unwrap();
        sim.tick(2100, GOOD, [SIGNAL; 2]).unwrap();
        assert_eq!(sim.motion(0).unwrap().motor, Motor::Starting);
        assert_eq!(sim.motion(1).unwrap().motor, Motor::Queued);
        if reset {
            sim.reset();
            sim.request_motor(1).unwrap();
        } else {
            sim.cancel(0);
        }
        sim.tick(2699, GOOD, [SIGNAL; 2]).unwrap();
        assert_eq!(sim.motion(1).unwrap().motor, Motor::Queued);
        sim.tick(2700, GOOD, [SIGNAL; 2]).unwrap();
        assert_eq!(sim.motion(1).unwrap().motor, Motor::Starting);
    }
    let mut sim = ready();
    sim.tick(3012, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(0).unwrap().motor, Motor::Off);
    assert_eq!(sim.motion(1).unwrap().motor, Motor::Ready);
}

#[test]
fn seek_steps_once_then_settles_and_checks_track_zero() {
    let mut sim = ready();
    assert_eq!(sim.seek(0, 80), Err(Denied::Bounds));
    sim.seek(0, 2).unwrap();
    assert_eq!(sim.seek(1, 0), Err(Denied::Busy));
    sim.tick(2025, GOOD, [SIGNAL; 2]).unwrap();
    let away = Signals {
        track_zero: Some(false),
        ..SIGNAL
    };
    for time in [2028, 2029, 2040] {
        sim.tick(time, GOOD, [away, SIGNAL]).unwrap();
        assert_eq!(sim.selected_unit(), Some(1));
    }
    sim.tick(2041, GOOD, [away, SIGNAL]).unwrap();
    assert_eq!(sim.selected_unit(), None);
    assert_eq!(sim.motion(0).unwrap().cylinder, Some(2));
    sim.seek(0, 0).unwrap();
    for time in [2042, 2046] {
        sim.tick(time, GOOD, [away, SIGNAL]).unwrap();
    }
    sim.tick(2058, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(0).unwrap().cylinder, Some(0));
    sim.seek(0, 1).unwrap();
    for time in [2060, 2072] {
        sim.tick(time, GOOD, [SIGNAL; 2]).unwrap();
    }
    assert_eq!(sim.motion(0).unwrap().fault, Some(Fault::Sensor));
    assert_eq!(sim.motion(1).unwrap().fault, None);
}

#[test]
fn every_missing_write_condition_denies_and_revokes() {
    let inhibitors = [
        Signals {
            physical_wp: None,
            ..SIGNAL
        },
        Signals {
            physical_wp: Some(true),
            ..SIGNAL
        },
        Signals {
            preservation: true,
            ..SIGNAL
        },
        Signals {
            board_enable: false,
            ..SIGNAL
        },
        Signals {
            generation: None,
            ..SIGNAL
        },
        Signals {
            generation: Some(8),
            ..SIGNAL
        },
        Signals {
            owner_confirmed: false,
            ..SIGNAL
        },
        Signals {
            policy_allows: false,
            ..SIGNAL
        },
        Signals {
            track_zero: None,
            ..SIGNAL
        },
        Signals {
            writable_media: false,
            ..SIGNAL
        },
        Signals {
            fault: true,
            ..SIGNAL
        },
    ];
    for blocked in inhibitors {
        let mut sim = ready();
        let write = sim.begin(0, WRITE, 7, 50).unwrap();
        assert!(sim.write_gate());
        assert_eq!(sim.selected_unit(), Some(1));
        assert_eq!(sim.begin(1, Access::Read, 7, 1), Err(Denied::Busy));
        sim.tick(2026, GOOD, [blocked, SIGNAL]).unwrap();
        assert!(!sim.write_gate());
        assert_eq!(sim.selected_unit(), None);
        assert!(sim.begin(0, WRITE, 7, 1).is_err());
        let other = sim.begin(1, Access::Read, 7, 50).unwrap();
        assert!(!sim.finish(write));
        assert_eq!(sim.selected_unit(), Some(0));
        assert!(sim.finish(other));
    }
}

#[test]
fn controller_degradation_and_clock_exhaustion_fail_closed() {
    for checks in [
        Checks {
            clock: Outcome::Fail,
            ..GOOD
        },
        Checks {
            memory: Outcome::Unavailable,
            ..GOOD
        },
        Checks {
            config: Outcome::Warning,
            ..GOOD
        },
        Checks {
            storage: Outcome::Fail,
            ..GOOD
        },
        Checks {
            transport: Outcome::Skipped,
            ..GOOD
        },
    ] {
        let mut sim = ready();
        sim.begin(0, WRITE, 7, 2).unwrap();
        assert_eq!(sim.tick(2026, checks, [SIGNAL; 2]), Err(Denied::Unsafe));
        assert_eq!(sim.diagnostics(), checks);
        assert_eq!(sim.selected_unit(), None);
        assert!(!sim.write_gate());
        assert_eq!(sim.request_motor(0), Err(Denied::Unsafe));
    }
    for time in [2024, u64::MAX] {
        let mut sim = ready();
        sim.begin(0, WRITE, 7, 10).unwrap();
        assert_eq!(sim.tick(time, GOOD, [SIGNAL; 2]), Err(Denied::Clock));
        assert!(!sim.write_gate());
        sim.fresh_attach();
        assert_eq!(sim.tick(3000, GOOD, [SIGNAL; 2]), Err(Denied::Clock));
        assert_eq!(sim.diagnostics().clock, Outcome::Fail);
    }
    let mut sim = ready();
    let degraded = Checks {
        journal: Outcome::Fail,
        ..GOOD
    };
    sim.begin(0, WRITE, 7, 10).unwrap();
    sim.tick(2026, degraded, [SIGNAL; 2]).unwrap();
    assert!(sim.volatile_only());
    assert!(!sim.write_gate());
    assert_eq!(sim.begin(0, WRITE, 7, 10), Err(Denied::Unsafe));
    let read = sim.begin(0, Access::Read, 7, 10).unwrap();
    assert!(sim.finish(read));
}

#[test]
fn expiration_cancel_reset_and_late_ack_are_independent() {
    let mut sim = ready();
    for interval in [0, u32::MAX] {
        assert_eq!(sim.begin(0, WRITE, 7, interval), Err(Denied::Bounds));
    }
    let expired = sim.begin(0, WRITE, 7, 10).unwrap();
    sim.tick(2035, GOOD, [SIGNAL; 2]).unwrap();
    assert!(!sim.write_gate());
    let cancelled = sim.begin(0, WRITE, 7, 10).unwrap();
    assert!(!sim.finish(expired));
    sim.cancel(1);
    assert!(sim.write_gate());
    sim.cancel(0);
    assert!(!sim.write_gate());
    assert!(!sim.finish(cancelled));
    sim.request_motor(0).unwrap();
    for time in [2100, 2600, 2612] {
        sim.tick(time, GOOD, [SIGNAL; 2]).unwrap();
    }
    assert_eq!(sim.begin(0, WRITE, 7, 10), Err(Denied::Unsafe));
    sim.tick(2812, GOOD, [sample_at(2812), SIGNAL]).unwrap();
    let old = sim.begin(0, WRITE, 7, 10).unwrap();
    sim.reset();
    assert!(!sim.write_gate());
    assert!(!sim.finish(old));
    assert!(sim.begin(0, Access::Read, 7, 1).is_err());
}

#[test]
fn index_first_edge_period_jitter_and_wrong_speed() {
    for (rpm, period, expected) in [
        (300, 200, Outcome::Pass),
        (360, 167, Outcome::Pass),
        (300, 166, Outcome::Warning),
    ] {
        let spec = Mechanism { rpm, ..BENCH };
        let profile = Profile::checked(0, spec, Envelope { rpm, ..LIMIT }, Some(spec))
            .unwrap()
            .with_post_seek(PostSeek::Minimal);
        let mut sim = Controller::new([Some(profile)], 1, GOOD).unwrap();
        let edge = Signals {
            index_edge: true,
            ..SIGNAL
        };
        sim.tick(0, GOOD, [SIGNAL]).unwrap();
        sim.tick(100, GOOD, [edge]).unwrap();
        sim.tick(500, GOOD, [edge]).unwrap();
        sim.tick(512, GOOD, [SIGNAL]).unwrap();
        assert_eq!(sim.motion(0).unwrap().rpm(), None);
        sim.tick(550, GOOD, [edge]).unwrap();
        sim.tick(550 + period, GOOD, [edge]).unwrap();
        let state = sim.motion(0).unwrap();
        assert_eq!(state.spin_up_ms, Some(100));
        assert_eq!(state.period_ms, Some(period));
        assert_eq!(state.rotation, expected);
        assert_eq!(state.rpm(), Some(60000 / period));
        assert_eq!(sim.begin(0, WRITE, 7, 50), Err(Denied::Unsafe));
        let read = sim.begin(0, Access::Read, 7, 1000).unwrap();
        for time in [800, 800, 1000, 1203] {
            sim.tick(time, GOOD, [edge]).unwrap();
        }
        assert_eq!(sim.motion(0).unwrap().jitter_ms, Some(3));
        assert_eq!(
            sim.motion(0).unwrap().read(Attribute::IndexJitterUs),
            Reading::Derived(3000)
        );
        assert!(sim.finish(read));
    }
}

#[test]
fn bounded_interleavings_preserve_start_exclusion() {
    // Exhaust all pairs of cancellations, reset and requests at the boundary.
    for first in 0..6 {
        for second in 0..6 {
            for offset in [1, 499, 500, 511, 512, 599, 600, 601] {
                let mut sim = ready();
                sim.reset();
                let mut previous = None;
                let mut counts = [1, 1];
                for (time, command) in [
                    (2100, 5),
                    (2100 + offset, first),
                    (2101 + offset, second),
                    (2900, 5),
                    (3400, 5),
                    (4000, 5),
                ] {
                    match command {
                        0 => sim.reset(),
                        1 | 2 => sim.cancel(command - 1),
                        3 | 4 => sim.request_motor(command - 3).unwrap(),
                        _ => {
                            sim.request_motor(0).unwrap();
                            sim.request_motor(1).unwrap();
                        }
                    }
                    sim.tick(time, GOOD, [SIGNAL; 2]).unwrap();
                    let mut starting = 0;
                    for (role, count) in counts.iter_mut().enumerate() {
                        let motion = sim.motion(role).unwrap();
                        if motion.starts != *count {
                            assert_eq!(motion.starts, *count + 1);
                            if let Some(last) = previous {
                                assert!(time >= last + 600);
                            }
                            previous = Some(time);
                            *count = motion.starts;
                        }
                        starting +=
                            usize::from(matches!(motion.motor, Motor::Starting | Motor::Settling));
                    }
                    assert!(starting <= 1);
                    assert!(!sim.write_gate());
                }
            }
        }
    }
}

#[test]
fn explicit_rehome_after_abort_does_not_restart_post() {
    let mut sim = ready();
    sim.cancel(usize::MAX);
    sim.seek(0, 50).unwrap();
    assert_eq!(sim.home(1), Err(Denied::Busy));
    sim.tick(2026, GOOD, [SIGNAL; 2]).unwrap();
    sim.cancel(0);
    assert_eq!(sim.motion(0).unwrap().cylinder, None);
    assert_eq!(sim.seek(0, 0), Err(Denied::Unavailable));
    sim.home(0).unwrap();
    let away = Signals {
        track_zero: Some(false),
        ..SIGNAL
    };
    sim.tick(2030, GOOD, [away, SIGNAL]).unwrap();
    sim.tick(2034, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.selected_unit(), Some(1));
    sim.tick(2046, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.selected_unit(), None);
    assert_eq!(sim.motion(0).unwrap().cylinder, Some(0));
    assert_eq!(sim.motion(0).unwrap().starts, 1);
    assert!(!sim.post_pending());
}

#[test]
fn queued_peer_gets_next_turn_even_when_first_requeues() {
    let mut sim = ready();
    sim.reset();
    for role in 0..2 {
        sim.request_motor(role).unwrap();
    }
    sim.tick(2100, GOOD, [SIGNAL; 2]).unwrap();
    sim.cancel(0);
    sim.request_motor(0).unwrap();
    sim.tick(2700, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(1).unwrap().motor, Motor::Starting);
    assert_eq!(sim.motion(0).unwrap().motor, Motor::Queued);
    sim.tick(3300, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(1).unwrap().motor, Motor::Settling);
    sim.tick(3312, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(0).unwrap().motor, Motor::Starting);
    assert_eq!(sim.motion(1).unwrap().motor, Motor::Ready);
}

#[test]
fn missing_index_or_gap_cannot_invent_spinup_or_current() {
    let mut sim = ready();
    let read = sim.begin(0, Access::Read, 7, 500).unwrap();
    let edge = Signals {
        index_edge: true,
        ..SIGNAL
    };
    for time in [2100, 2300] {
        sim.tick(time, GOOD, [edge, SIGNAL]).unwrap();
    }
    let motion = sim.motion(0).unwrap();
    assert_eq!(motion.read(Attribute::Rpm), Reading::Derived(300));
    assert_eq!(motion.read(Attribute::SpinUpMs), Reading::Unavailable);
    assert_eq!(motion.read(Attribute::MotorCurrentMa), Reading::Unavailable);
    assert!(sim.finish(read));
    assert_eq!(sim.begin(1, WRITE, 8, 10), Err(Denied::Unsafe));
}

#[test]
fn read_only_override_cannot_grant_write_and_config_is_bounded() {
    assert!(Controller::new([tested(0)], 0, GOOD).is_err());
    for spec in [
        Mechanism { heads: 3, ..BENCH },
        Mechanism {
            cylinders: 0,
            ..BENCH
        },
        Mechanism {
            settle_ms: 21,
            ..BENCH
        },
        Mechanism { rpm: 360, ..BENCH },
        Mechanism {
            settle_ms: 7,
            ..BENCH
        },
        Mechanism {
            step_ms: 0,
            ..BENCH
        },
    ] {
        assert!(Profile::checked(0, spec, LIMIT, None).is_err());
    }
    let mut sim = pair();
    sim.cancel(0);
    assert_eq!(sim.seek(1, 0), Err(Denied::Busy));
    sim.cancel(1);
    assert_eq!(sim.request_motor(0), Err(Denied::Unsafe));
    sim.tick(0, GOOD, [SIGNAL; 2]).unwrap();
    sim.request_motor(0).unwrap();
    for time in [1, 501, 513] {
        sim.tick(time, GOOD, [SIGNAL; 2]).unwrap();
    }
    assert_eq!(sim.begin(0, WRITE, 7, 50), Err(Denied::Unsafe));
    assert_eq!(sim.seek(0, 5), Err(Denied::Unavailable));
}

#[test]
fn connector_order_controls_selection_write_protection_and_removal() {
    let mut sim = pair(); // Logical A is wired to unit 1.
    let protected = Signals {
        physical_wp: Some(true),
        ..SIGNAL
    };
    let connectors = [Some(protected), Some(SIGNAL)];
    for now in [0, 500, 512, 1012, 1013, 1513, 1525, 2025] {
        sim.tick_units(now, GOOD, &connectors).unwrap();
    }
    assert_eq!(sim.begin(1, WRITE, 7, 10), Err(Denied::Unsafe));
    let ticket = sim.begin(0, WRITE, 7, 10).unwrap();
    assert_eq!(sim.selected_unit(), Some(1));
    sim.tick_units(2026, GOOD, &connectors[..1]).unwrap();
    assert!(!sim.write_gate());
    assert!(!sim.finish(ticket));
    assert_eq!(sim.motion(0).unwrap().fault, Some(Fault::Mechanism));
    let read = sim.begin(1, Access::Read, 7, 10).unwrap();
    sim.tick_units(2027, GOOD, &[Some(protected), None])
        .unwrap();
    assert!(sim.finish(read));
    let mut sparse = Controller::new([None, tested(2)], 3, GOOD).unwrap();
    sparse
        .tick_units(0, GOOD, &[None, None, Some(SIGNAL)])
        .unwrap();
    sparse
        .tick_units(1, GOOD, &[None, None, Some(SIGNAL)])
        .unwrap();
    assert_eq!(sparse.selected_unit(), Some(2));
}

#[test]
fn double_step_translation_checks_the_whole_medium_and_never_enables_writes() {
    let profile = tested(1).unwrap();
    let narrow = Recording {
        cylinders: 40,
        double_step: true,
        ..MEDIA
    };
    assert_eq!(profile.physical_track(narrow, 39, 1), Some(78));
    assert_eq!(profile.physical_track(narrow, 40, 1), None);
    assert_eq!(profile.physical_track(narrow, 0, 2), None);
    for media in [
        Recording {
            cylinders: 0,
            ..narrow
        },
        Recording {
            cylinders: 41,
            ..narrow
        },
        Recording {
            cylinders: u16::MAX,
            ..narrow
        },
        Recording { heads: 0, ..narrow },
        Recording { heads: 3, ..narrow },
    ] {
        assert_eq!(profile.physical_track(media, 0, 0), None);
    }
    let mut sim = ready();
    let observation = Signals {
        write_sample: Some(WriteSample {
            target: WriteTarget {
                media: narrow,
                ..TARGET
            },
            ..SAMPLE
        }),
        ..SIGNAL
    };
    sim.tick(2026, GOOD, [observation, SIGNAL]).unwrap();
    assert_eq!(sim.begin(0, WRITE, 7, 10), Err(Denied::Unsafe));
    let read = sim.begin(0, Access::Read, 7, 10).unwrap();
    assert!(sim.finish(read));
}

#[test]
fn qualification_is_bound_to_generation_track_side_geometry_and_speed() {
    for sample in [
        None,
        Some(WriteSample {
            period_ms: 0,
            ..SAMPLE
        }),
        Some(WriteSample {
            period_ms: 167,
            ..SAMPLE
        }),
        Some(WriteSample {
            period_ms: u32::MAX,
            ..SAMPLE
        }),
        Some(WriteSample {
            target: WriteTarget {
                generation: 8,
                ..TARGET
            },
            ..SAMPLE
        }),
        Some(WriteSample {
            target: WriteTarget {
                cylinder: 1,
                ..TARGET
            },
            ..SAMPLE
        }),
        Some(WriteSample {
            target: WriteTarget { head: 2, ..TARGET },
            ..SAMPLE
        }),
    ] {
        let mut sim = ready();
        let ticket = sim.begin(0, WRITE, 7, 50).unwrap();
        sim.tick(
            2026,
            GOOD,
            [
                Signals {
                    write_sample: sample,
                    ..SIGNAL
                },
                SIGNAL,
            ],
        )
        .unwrap();
        assert!(!sim.write_gate());
        assert!(!sim.finish(ticket));
        assert_eq!(sim.begin(0, WRITE, 7, 50), Err(Denied::Unsafe));
    }
    let mut sim = ready();
    let ticket = sim.begin(0, WRITE, 7, 50).unwrap();
    let mut sample = WriteSample {
        period_ms: 201,
        ..SAMPLE
    };
    sim.tick(
        2026,
        GOOD,
        [
            Signals {
                write_sample: Some(sample),
                ..SIGNAL
            },
            SIGNAL,
        ],
    )
    .unwrap();
    assert!(sim.write_gate());
    sample.target.head = 1;
    sim.tick(
        2027,
        GOOD,
        [
            Signals {
                write_sample: Some(sample),
                ..SIGNAL
            },
            SIGNAL,
        ],
    )
    .unwrap();
    assert!(!sim.finish(ticket));
    assert!(!sim.write_gate());
    let new_side = sim.begin(0, Access::Write(sample.target), 7, 50).unwrap();
    assert!(sim.finish(new_side));
}

#[test]
fn actual_index_disagreement_revokes_write_and_does_not_cross_generations() {
    let mut sim = ready();
    let edge = Signals {
        index_edge: true,
        ..SIGNAL
    };
    let write = sim.begin(0, WRITE, 7, 1000).unwrap();
    sim.tick(2100, GOOD, [edge, SIGNAL]).unwrap();
    sim.tick(2267, GOOD, [edge, SIGNAL]).unwrap();
    assert_eq!(sim.motion(0).unwrap().period_ms, Some(167));
    assert!(!sim.write_gate());
    assert!(!sim.finish(write));
    let replaced = Signals {
        generation: Some(8),
        ..edge
    };
    sim.tick(2300, GOOD, [replaced, SIGNAL]).unwrap();
    assert_eq!(sim.motion(0).unwrap().rpm(), None);
    assert_eq!(sim.begin(0, WRITE, 8, 100), Err(Denied::Unsafe));
    let read = sim.begin(0, Access::Read, 8, 1000).unwrap();
    sim.tick(2400, GOOD, [replaced, SIGNAL]).unwrap();
    assert_eq!(sim.motion(0).unwrap().rpm(), None);
    sim.tick(2600, GOOD, [replaced, SIGNAL]).unwrap();
    assert_eq!(sim.motion(0).unwrap().rpm(), Some(300));
    assert!(sim.finish(read));
}

#[test]
fn motor_runtime_counts_only_energized_intervals_across_reset_and_attach() {
    let mut sim = ready();
    let elapsed =
        |sim: &Controller<2>, role| sim.motion(role).unwrap().read(Attribute::MotorRuntimeMs);
    assert_eq!(elapsed(&sim, 0), Reading::Derived(2025));
    assert_eq!(elapsed(&sim, 1), Reading::Derived(1012));
    sim.reset();
    sim.request_motor(0).unwrap();
    sim.request_motor(1).unwrap();
    sim.tick(3000, GOOD, [SIGNAL; 2]).unwrap();
    sim.tick(3200, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(elapsed(&sim, 0), Reading::Derived(2225));
    assert_eq!(elapsed(&sim, 1), Reading::Derived(1012));
    sim.fresh_attach();
    sim.tick(4500, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(elapsed(&sim, 0), Reading::Derived(2225));
    assert_eq!(elapsed(&sim, 1), Reading::Derived(1012));
}

fn sample_at(observed_ms: u64) -> Signals {
    Signals {
        write_sample: Some(WriteSample {
            observed_ms,
            ..SAMPLE
        }),
        ..SIGNAL
    }
}

#[test]
fn speed_evidence_expires_and_must_be_wholly_after_motion_or_replacement() {
    let mut sim = ready();
    let expiry = SAMPLE.observed_ms + u64::from(BENCH.index_timeout_ms);
    let lease = sim.begin(0, WRITE, 7, 1000).unwrap();
    sim.tick(expiry - 1, GOOD, [SIGNAL; 2]).unwrap();
    assert!(sim.write_gate());
    sim.tick(expiry, GOOD, [SIGNAL; 2]).unwrap();
    assert!(!sim.write_gate());
    assert!(!sim.finish(lease));
    for time in [0, expiry + 1, u64::MAX] {
        sim.tick(expiry, GOOD, [sample_at(time), SIGNAL]).unwrap();
        assert_eq!(sim.begin(0, WRITE, 7, 1), Err(Denied::Unsafe));
    }
    sim.seek(0, 0).unwrap();
    sim.tick(expiry, GOOD, [SIGNAL; 2]).unwrap();
    let first_valid = expiry + u64::from(SAMPLE.period_ms);
    sim.tick(first_valid, GOOD, [sample_at(first_valid - 1), SIGNAL])
        .unwrap();
    assert_eq!(sim.begin(0, WRITE, 7, 1), Err(Denied::Unsafe));
    sim.tick(first_valid, GOOD, [sample_at(first_valid), SIGNAL])
        .unwrap();
    let active = sim.begin(0, WRITE, 7, 10).unwrap();
    let new_medium = Signals {
        generation: Some(8),
        write_sample: Some(WriteSample {
            target: WriteTarget {
                generation: 8,
                ..TARGET
            },
            observed_ms: first_valid,
            ..SAMPLE
        }),
        ..SIGNAL
    };
    sim.tick(first_valid + 1, GOOD, [new_medium, SIGNAL])
        .unwrap();
    assert!(!sim.finish(active));
    assert_eq!(
        sim.begin(
            0,
            Access::Write(WriteTarget {
                generation: 8,
                ..TARGET
            }),
            8,
            1
        ),
        Err(Denied::Unsafe)
    );
}

#[test]
fn repeated_rehoming_cannot_bypass_profile_step_spacing() {
    let away = Signals {
        track_zero: Some(false),
        ..SIGNAL
    };
    for step_ms in [LIMIT.min_step_ms, BENCH.settle_ms + 1, 60_000] {
        let spec = Mechanism { step_ms, ..BENCH };
        let profile = Profile::checked(0, spec, LIMIT, Some(spec))
            .unwrap()
            .with_post_seek(PostSeek::Minimal);
        let interval = u64::from(step_ms);
        for interruption in 0..3 {
            let mut sim = Controller::new([Some(profile)], 1, GOOD).unwrap();
            sim.tick(0, GOOD, [away]).unwrap();
            match interruption {
                0 => {
                    sim.cancel(0);
                    sim.home(0).unwrap();
                }
                1 => {
                    sim.reset();
                    sim.home(0).unwrap();
                }
                _ => sim.fresh_attach(),
            }
            for time in [0, interval - 1] {
                sim.tick(time, GOOD, [away]).unwrap();
                assert_eq!(sim.motion(0).unwrap().steps, 1);
            }
            sim.tick(interval, GOOD, [away]).unwrap();
            assert_eq!(sim.motion(0).unwrap().steps, 2);
        }
    }
}

#[test]
fn repeated_abort_does_not_refill_inward_travel() {
    let away = Signals {
        track_zero: Some(false),
        ..SIGNAL
    };
    let mut sim = pair();
    let travel = u64::from(BENCH.cylinders - 1);
    for pulse in 0..=travel {
        if pulse != 0 {
            sim.reset();
            sim.home(0).unwrap();
        }
        sim.tick(pulse * u64::from(BENCH.step_ms), GOOD, [away, SIGNAL])
            .unwrap();
    }
    let state = sim.motion(0).unwrap();
    assert_eq!(u64::from(state.steps), travel);
    assert_eq!(state.fault, Some(Fault::Travel));
    assert_eq!(sim.selected_unit(), None);
    assert!(!sim.write_gate());
    assert_eq!(sim.home(0), Err(Denied::Unavailable));
    sim.home(1).unwrap();
    sim.tick(400, GOOD, [away, SIGNAL]).unwrap();
    sim.tick(400 + u64::from(BENCH.settle_ms), GOOD, [away, SIGNAL])
        .unwrap();
    assert_eq!(sim.motion(1).unwrap().home, Outcome::Pass);
}

#[test]
fn abort_after_outward_step_does_not_authorize_a_full_stroke() {
    let mut sim = ready();
    let away = Signals {
        track_zero: Some(false),
        ..SIGNAL
    };
    sim.seek(0, 10).unwrap();
    sim.tick(2026, GOOD, [SIGNAL; 2]).unwrap();
    sim.cancel(0);
    sim.home(0).unwrap();
    sim.tick(2027, GOOD, [away, SIGNAL]).unwrap();
    assert_eq!(sim.motion(0).unwrap().steps, 1);
    sim.tick(2030, GOOD, [away, SIGNAL]).unwrap();
    sim.tick(2034, GOOD, [away, SIGNAL]).unwrap();
    let state = sim.motion(0).unwrap();
    assert_eq!(state.steps, 2);
    assert_eq!(state.fault, Some(Fault::Travel));
    assert_eq!(state.home, Outcome::Fail);
    assert!(!sim.write_gate());
}

#[test]
fn recovery_requires_stable_track_zero_through_settling() {
    for sensor in [Some(false), None, Some(true)] {
        let mut sim = ready();
        sim.home(0).unwrap();
        sim.tick(2026, GOOD, [SIGNAL; 2]).unwrap();
        assert_ne!(sim.motion(0).unwrap().home, Outcome::Pass);
        assert_eq!(sim.begin(0, WRITE, 7, 10), Err(Denied::Busy));
        let check = Signals {
            track_zero: sensor,
            ..SIGNAL
        };
        sim.tick(2026 + u64::from(BENCH.settle_ms), GOOD, [check, SIGNAL])
            .unwrap();
        let state = sim.motion(0).unwrap();
        if sensor == Some(true) {
            assert_eq!(state.home, Outcome::Pass);
            assert_eq!(state.cylinder, Some(0));
        } else {
            assert_eq!(state.home, Outcome::Fail);
            assert_eq!(state.fault, Some(Fault::Sensor));
            assert_eq!(state.cylinder, None);
        }
        assert_eq!(state.steps, 0);
        assert!(!sim.write_gate());
    }
}

#[test]
fn cancelled_last_step_preserves_the_longer_settling_interval() {
    let mut sim = ready();
    let away = Signals {
        track_zero: Some(false),
        ..SIGNAL
    };
    sim.seek(0, 1).unwrap();
    let start = 2026;
    sim.tick(start, GOOD, [SIGNAL; 2]).unwrap();
    sim.reset();
    sim.home(0).unwrap();
    let due = start + u64::from(BENCH.settle_ms);
    sim.tick(due - 1, GOOD, [away, SIGNAL]).unwrap();
    assert_eq!(sim.motion(0).unwrap().steps, 1);
    sim.tick(due, GOOD, [away, SIGNAL]).unwrap();
    assert_eq!(sim.motion(0).unwrap().steps, 2);
    sim.tick(due + u64::from(BENCH.step_ms), GOOD, [SIGNAL; 2])
        .unwrap();
    assert_eq!(sim.motion(0).unwrap().fault, None);
}

#[test]
fn travel_exhaustion_still_permits_a_track_zero_observation_on_the_last_step() {
    for cylinders in [1, 2, 40, 80] {
        let spec = Mechanism { cylinders, ..BENCH };
        let profile = Profile::checked(0, spec, LIMIT, Some(spec))
            .unwrap()
            .with_post_seek(PostSeek::Minimal);
        let mut sim = Controller::new([Some(profile)], 1, GOOD).unwrap();
        let interval = u64::from(spec.step_ms);
        let travel = u64::from(cylinders - 1);
        let away = Signals {
            track_zero: Some(false),
            ..SIGNAL
        };
        for pulse in 0..travel {
            sim.tick(pulse * interval, GOOD, [away]).unwrap();
            sim.fresh_attach();
        }
        let arrived = travel * interval;
        sim.tick(arrived, GOOD, [SIGNAL]).unwrap();
        let state = sim.motion(0).unwrap();
        assert_eq!(u64::from(state.steps), travel);
        assert_eq!(state.home, Outcome::Pass);
        assert_eq!(state.fault, None);
        assert_eq!(state.cylinder, Some(0));
        assert_eq!(state.motor, Motor::Starting);
    }
}

#[test]
fn reset_during_track_zero_confirmation_never_grants_position_or_write_access() {
    let mut sim = ready();
    sim.home(0).unwrap();
    sim.tick(2026, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(0).unwrap().cylinder, None);
    sim.reset();
    sim.request_motor(0).unwrap();
    for now in [2100, 2600, 2612, 2812] {
        sim.tick(now, GOOD, [sample_at(2812), SIGNAL]).unwrap();
    }
    let state = sim.motion(0).unwrap();
    assert_eq!(state.motor, Motor::Ready);
    assert_eq!(state.cylinder, None);
    assert_ne!(state.home, Outcome::Pass);
    assert_eq!(sim.begin(0, WRITE, 7, 10), Err(Denied::Unsafe));
    assert_eq!(sim.begin(0, Access::Read, 7, 10), Err(Denied::Unsafe));
    assert!(!sim.write_gate());
}

#[test]
fn expired_transfers_cannot_supply_rotation_evidence() {
    for elapsed_ms in [SAMPLE.period_ms, SAMPLE.period_ms + 1] {
        let mut sim = ready();
        let edge = Signals {
            index_edge: true,
            ..SIGNAL
        };
        let read = sim
            .begin(0, Access::Read, TARGET.generation, elapsed_ms)
            .unwrap();
        sim.tick(SAMPLE.observed_ms, GOOD, [edge, SIGNAL]).unwrap();
        sim.tick(
            SAMPLE.observed_ms + u64::from(SAMPLE.period_ms),
            GOOD,
            [edge, SIGNAL],
        )
        .unwrap();
        let valid = elapsed_ms > SAMPLE.period_ms;
        assert_eq!(sim.motion(0).unwrap().rpm(), valid.then_some(300));
        assert_eq!(sim.finish(read), valid);
    }
}

#[test]
fn stale_generation_cannot_rearm_either_connector_after_uncertainty() {
    for role in 0..2 {
        for interruption in [None, Some(TARGET.generation + 1)] {
            let mut sim = ready();
            let mut units = [Some(SIGNAL); 2];
            let connector = 1 - role;
            let write = sim.begin(role, WRITE, TARGET.generation, 500).unwrap();
            let changed_ms = SAMPLE.observed_ms + 1;
            units[connector] = Some(Signals {
                generation: interruption,
                ..SIGNAL
            });
            sim.tick_units(changed_ms, GOOD, &units).unwrap();
            assert!(!sim.write_gate());
            let peer = sim.begin(1 - role, WRITE, TARGET.generation, 500).unwrap();
            assert!(!sim.finish(write));
            assert!(sim.finish(peer));
            let replay_ms = changed_ms + 1;
            units[connector] = Some(SIGNAL);
            sim.tick_units(replay_ms, GOOD, &units).unwrap();
            assert_eq!(
                sim.begin(role, Access::Read, TARGET.generation, 100),
                Err(Denied::Unsafe)
            );
            let observed_ms = replay_ms + u64::from(SAMPLE.period_ms);
            units[connector] = Some(Signals {
                write_sample: Some(WriteSample {
                    observed_ms,
                    ..SAMPLE
                }),
                ..SIGNAL
            });
            sim.tick_units(observed_ms, GOOD, &units).unwrap();
            assert_eq!(
                sim.begin(role, WRITE, TARGET.generation, 100),
                Err(Denied::Unsafe)
            );
            let generation = TARGET.generation + 2;
            let replacement = Signals {
                generation: Some(generation),
                write_sample: Some(WriteSample {
                    target: WriteTarget {
                        generation,
                        ..TARGET
                    },
                    observed_ms,
                    ..SAMPLE
                }),
                ..SIGNAL
            };
            units[connector] = Some(replacement);
            sim.tick_units(observed_ms, GOOD, &units).unwrap();
            assert_eq!(
                sim.begin(
                    role,
                    Access::Write(WriteTarget {
                        generation,
                        ..TARGET
                    }),
                    generation,
                    100
                ),
                Err(Denied::Unsafe)
            );
            let fresh_ms = observed_ms + u64::from(SAMPLE.period_ms);
            units[connector]
                .as_mut()
                .unwrap()
                .write_sample
                .as_mut()
                .unwrap()
                .observed_ms = fresh_ms;
            sim.tick_units(fresh_ms, GOOD, &units).unwrap();
            let fresh = sim
                .begin(
                    role,
                    Access::Write(WriteTarget {
                        generation,
                        ..TARGET
                    }),
                    generation,
                    100,
                )
                .unwrap();
            assert!(!sim.finish(write));
            assert!(sim.finish(fresh));
        }
    }
}

#[test]
fn insertion_during_spin_cannot_claim_start_latency_but_can_measure_speed() {
    let mut sim = pair();
    sim.tick(0, GOOD, [SIGNAL; 2]).unwrap();
    let edge = Signals {
        generation: Some(TARGET.generation + 1),
        index_edge: true,
        ..SIGNAL
    };
    let settled_ms = u64::from(BENCH.spin_ms + BENCH.settle_ms);
    for now in [
        100,
        u64::from(BENCH.spin_ms),
        settled_ms,
        settled_ms + 1,
        settled_ms + 1 + u64::from(SAMPLE.period_ms),
    ] {
        sim.tick(now, GOOD, [edge, SIGNAL]).unwrap();
    }
    let motion = sim.motion(0).unwrap();
    assert_eq!(motion.spin_up_ms, None);
    assert_eq!(motion.rpm(), Some(u64::from(BENCH.rpm)));
}

#[test]
fn every_short_connector_history_requires_continuous_write_permission() {
    // Exhaust all four-turn schedules, including repeated and concurrent
    // interruptions. Clearing an inhibit never resumes an old command.
    const OBSERVATIONS: [Signals; 4] = [
        SIGNAL,
        Signals {
            physical_wp: None,
            ..SIGNAL
        },
        Signals {
            owner_confirmed: false,
            ..SIGNAL
        },
        Signals {
            generation: None,
            ..SIGNAL
        },
    ];
    const TURNS: u32 = 4;
    for role in 0..2 {
        for schedule in 0..OBSERVATIONS.len().pow(TURNS) {
            let mut sim = ready();
            let ticket = sim
                .begin(role, WRITE, TARGET.generation, TURNS + 1)
                .unwrap();
            let mut active = true;
            let mut remaining = schedule;
            for turn in 1..=TURNS {
                let observation = remaining % OBSERVATIONS.len();
                remaining /= OBSERVATIONS.len();
                let mut units = [Some(SIGNAL); 2];
                units[1 - role] = Some(OBSERVATIONS[observation]);
                active &= observation == 0;
                sim.tick_units(SAMPLE.observed_ms + u64::from(turn), GOOD, &units)
                    .unwrap();
                assert_eq!(
                    sim.write_gate(),
                    active,
                    "role {role}, schedule {schedule}, turn {turn}"
                );
            }
            assert_eq!(sim.finish(ticket), active);
            let peer = sim.begin(1 - role, WRITE, TARGET.generation, 1).unwrap();
            assert!(!sim.finish(ticket));
            assert!(sim.finish(peer));
        }
    }
}

#[test]
fn controller_shutdown_preserves_concurrent_unit_quarantine_without_replay() {
    let failed = Checks {
        storage: Outcome::Fail,
        ..GOOD
    };
    for role in 0..2 {
        let mut sim = ready();
        let peer = 1 - role;
        let pending = sim
            .begin(role, WRITE, TARGET.generation, SAMPLE.period_ms)
            .unwrap();
        let mut signals = [SIGNAL; 2];
        signals[role].fault = true;
        let now = SAMPLE.observed_ms + 1;
        assert_eq!(sim.tick(now, failed, signals), Err(Denied::Unsafe));
        assert!(!sim.write_gate());
        assert_eq!(sim.selected_unit(), None);
        assert_eq!(sim.motion(role).unwrap().fault, Some(Fault::Mechanism));
        assert_eq!(sim.motion(peer).unwrap().fault, None);
        for unit in 0..2 {
            let motion = sim.motion(unit).unwrap();
            assert_eq!(motion.motor, Motor::Off);
            assert_eq!(motion.cylinder, None);
        }
        sim.tick(now + 1, GOOD, [SIGNAL; 2]).unwrap();
        assert!(!sim.post_pending());
        assert!(!sim.finish(pending));
        assert_eq!(sim.request_motor(role), Err(Denied::Unavailable));
        assert_eq!(sim.home(role), Err(Denied::Unavailable));
        sim.home(peer).unwrap();
        sim.tick(now + 2, GOOD, [SIGNAL; 2]).unwrap();
        sim.tick(now + 2 + u64::from(BENCH.settle_ms), GOOD, [SIGNAL; 2])
            .unwrap();
        assert_eq!(sim.motion(peer).unwrap().cylinder, Some(0));
        assert!(!sim.write_gate());
    }
}

#[test]
fn post_ignores_index_without_confirmed_media_and_continues_to_peer() {
    let mut sim = pair();
    let absent = Signals {
        generation: None,
        write_sample: None,
        index_edge: true,
        ..SIGNAL
    };
    let settled = u64::from(BENCH.spin_ms + BENCH.settle_ms);
    let deadline = settled + u64::from(BENCH.index_timeout_ms);
    for now in [
        0,
        u64::from(BENCH.spin_ms),
        settled,
        settled + 1,
        settled + 1 + u64::from(SAMPLE.period_ms),
        deadline,
        deadline + 1,
    ] {
        sim.tick(now, GOOD, [absent, SIGNAL]).unwrap();
    }
    let motion = sim.motion(0).unwrap();
    assert_eq!(motion.rotation, Outcome::Unavailable);
    assert_eq!(motion.spin_up_ms, None);
    assert_eq!(motion.rpm(), None);
    assert_eq!(motion.fault, None);
    assert_eq!(sim.selected_unit(), Some(0));
}

#[test]
fn clock_regression_reports_other_simultaneous_post_failures() {
    let mut sim = ready();
    let failed = Checks {
        config: Outcome::Fail,
        journal: Outcome::Unavailable,
        ..GOOD
    };
    assert_eq!(
        sim.tick(SAMPLE.observed_ms - 1, failed, [SIGNAL; 2]),
        Err(Denied::Clock)
    );
    let expected = Checks {
        clock: Outcome::Fail,
        ..failed
    };
    assert_eq!(sim.diagnostics(), expected);
    assert_eq!(
        sim.tick(SAMPLE.observed_ms, GOOD, [SIGNAL; 2]),
        Err(Denied::Clock)
    );
    assert_eq!(sim.diagnostics(), expected);
}

const POST_RESULTS: [Outcome; 5] = [
    Outcome::Pass,
    Outcome::Fail,
    Outcome::Warning,
    Outcome::Skipped,
    Outcome::Unavailable,
];
const MOTION_CHECKS: usize = 7;

fn controller_checks(inputs: [Outcome; MOTION_CHECKS], journal: Outcome) -> Checks {
    let [
        clock,
        memory,
        config,
        storage,
        transport,
        compatibility,
        write_gate_control,
    ] = inputs;
    Checks {
        clock,
        memory,
        config,
        storage,
        transport,
        compatibility,
        write_gate_control,
        journal,
    }
}

#[test]
fn controller_post_matrix_blocks_motion_independently_of_journal() {
    // Interpret every single prerequisite failure with all journal outcomes
    // under Miri. Native runners also exhaust simultaneous failures.
    let cases = if cfg!(miri) {
        1 + MOTION_CHECKS * (POST_RESULTS.len() - 1)
    } else {
        POST_RESULTS.len().pow(MOTION_CHECKS as u32)
    };
    for case in 0..cases {
        let mut digits = case;
        let mut inputs = [Outcome::Pass; MOTION_CHECKS];
        if cfg!(miri) {
            if case != 0 {
                inputs[(case - 1) % MOTION_CHECKS] = POST_RESULTS[1 + (case - 1) / MOTION_CHECKS];
            }
        } else {
            for input in &mut inputs {
                *input = POST_RESULTS[digits % POST_RESULTS.len()];
                digits /= POST_RESULTS.len();
            }
        }
        for journal in POST_RESULTS {
            let checks = controller_checks(inputs, journal);
            let mut sim = Controller::new([tested(0)], 1, checks).unwrap();
            let result = sim.tick(0, checks, [SIGNAL]);
            assert_eq!(sim.diagnostics(), checks);
            assert_eq!(sim.volatile_only(), journal != Outcome::Pass);
            assert!(!sim.write_gate());
            if case == 0 {
                assert_eq!(result, Ok(()));
                assert_eq!(sim.selected_unit(), Some(0));
                assert_eq!(sim.motion(0).unwrap().motor, Motor::Starting);
            } else {
                assert_eq!(result, Err(Denied::Unsafe));
                assert_eq!(sim.selected_unit(), None);
                assert_eq!(
                    sim.motion(0).unwrap(),
                    Motion {
                        rotation: Outcome::Unavailable,
                        ..Motion::default()
                    }
                );
                assert_eq!(sim.request_motor(0), Err(Denied::Unsafe));
            }
        }
    }
}

#[test]
fn active_transfer_checks_preserve_safe_reads_but_never_replay_writes() {
    for role in 0..2 {
        for journal in POST_RESULTS {
            for prerequisite in 0..MOTION_CHECKS {
                for outcome in POST_RESULTS {
                    let mut inputs = [Outcome::Pass; MOTION_CHECKS];
                    inputs[prerequisite] = outcome;
                    let checks = controller_checks(inputs, journal);
                    let mut sim = ready();
                    let pending = sim
                        .begin(role, WRITE, TARGET.generation, SAMPLE.period_ms)
                        .unwrap();
                    let now = SAMPLE.observed_ms + 1;
                    let result = sim.tick(now, checks, [SIGNAL; 2]);
                    assert_eq!(result.is_ok(), outcome == Outcome::Pass);
                    let permitted = checks == GOOD;
                    assert_eq!(sim.write_gate(), permitted);
                    if outcome == Outcome::Pass && !permitted {
                        let read = sim
                            .begin(role, Access::Read, TARGET.generation, SAMPLE.period_ms)
                            .unwrap();
                        assert!(sim.finish(read));
                    }
                    sim.tick(now + 1, GOOD, [SIGNAL; 2]).unwrap();
                    assert_eq!(sim.finish(pending), permitted);
                    assert!(!sim.write_gate());
                }
            }
        }
    }
}

#[test]
fn missing_unconfigured_connector_does_not_create_a_phantom_fault() {
    let mut sim = Controller::new([None, tested(0)], 1, GOOD).unwrap();
    let unsafe_gate = Checks {
        write_gate_control: Outcome::Unavailable,
        ..GOOD
    };
    assert_eq!(
        sim.tick_units(0, unsafe_gate, &[Some(SIGNAL)]),
        Err(Denied::Unsafe)
    );
    assert_eq!(sim.motion(0).unwrap().fault, None);
    assert_eq!(sim.motion(1).unwrap().fault, None);
    assert_eq!(sim.selected_unit(), None);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PostPhase {
    Homing,
    Queued,
    Starting,
    Settling,
    AwaitingIndex,
    FirstEdge,
}

const POST_PHASES: [PostPhase; 6] = [
    PostPhase::Homing,
    PostPhase::Queued,
    PostPhase::Starting,
    PostPhase::Settling,
    PostPhase::AwaitingIndex,
    PostPhase::FirstEdge,
];

const SPIN_MS: u64 = BENCH.spin_ms as u64;
const SETTLED_MS: u64 = SPIN_MS + BENCH.settle_ms as u64;
const START_GAP_MS: u64 = BENCH.start_gap_ms as u64;
const INDEX_EDGE: Signals = Signals {
    index_edge: true,
    ..SIGNAL
};

// Keep the swapped connectors. For B, finish A by cancellation before
// the first turn. A warm restart creates the queued-start interval.
fn interrupt_at(role: usize, phase: PostPhase) -> (Controller<2>, u64) {
    let mut sim = pair();
    if phase == PostPhase::Queued {
        sim.tick(0, GOOD, [SIGNAL; 2]).unwrap();
        sim.fresh_attach();
    }
    if role == 1 {
        sim.cancel(0);
    }
    let mut signals = [SIGNAL; 2];
    if phase == PostPhase::Homing {
        signals[role].track_zero = Some(false);
    }
    sim.tick(0, GOOD, signals).unwrap();
    let (now, motor) = match phase {
        PostPhase::Homing => (0, Motor::Off),
        PostPhase::Queued => (0, Motor::Queued),
        PostPhase::Starting => (0, Motor::Starting),
        PostPhase::Settling | PostPhase::AwaitingIndex | PostPhase::FirstEdge => {
            sim.tick(SPIN_MS, GOOD, signals).unwrap();
            if phase == PostPhase::Settling {
                (SPIN_MS, Motor::Settling)
            } else {
                sim.tick(SETTLED_MS, GOOD, signals).unwrap();
                if phase == PostPhase::FirstEdge {
                    sim.tick(SETTLED_MS + 1, GOOD, [INDEX_EDGE; 2]).unwrap();
                    (SETTLED_MS + 1, Motor::Ready)
                } else {
                    (SETTLED_MS, Motor::Ready)
                }
            }
        }
    };
    assert!(sim.post_pending());
    assert_eq!(sim.selected_unit(), Some(1 - role));
    let state = sim.motion(role).unwrap();
    assert_eq!(state.motor, motor);
    assert_eq!(state.steps, u32::from(phase == PostPhase::Homing));
    assert_eq!(state.period_ms, None);
    assert!(!sim.write_gate());
    (sim, now)
}

#[test]
fn interrupted_post_does_not_restart_on_bus_reset_or_controller_recovery() {
    for phase in POST_PHASES {
        for role in 0..2 {
            for shutdown in [false, true] {
                let (mut sim, now) = interrupt_at(role, phase);
                let before = sim.motion(role).unwrap();
                if shutdown {
                    let failed = Checks {
                        memory: Outcome::Fail,
                        ..GOOD
                    };
                    assert_eq!(sim.tick(now, failed, [SIGNAL; 2]), Err(Denied::Unsafe));
                } else {
                    sim.reset();
                }
                let recovery = now + START_GAP_MS;
                sim.tick(recovery, GOOD, [INDEX_EDGE; 2]).unwrap();
                assert!(!sim.post_pending());
                assert_eq!(sim.selected_unit(), None);
                assert!(!sim.write_gate());
                let stopped = sim.motion(role).unwrap();
                assert_eq!(stopped.motor, Motor::Off);
                assert_eq!(
                    (stopped.starts, stopped.steps),
                    (before.starts, before.steps)
                );
                assert_eq!(stopped.period_ms, None);
                sim.home(role).unwrap();
                sim.tick(recovery, GOOD, [SIGNAL; 2]).unwrap();
                assert_eq!(sim.motion(role).unwrap().cylinder, None);
                sim.tick(recovery + u64::from(BENCH.settle_ms), GOOD, [SIGNAL; 2])
                    .unwrap();
                assert_eq!(sim.motion(role).unwrap().cylinder, Some(0));
                assert_eq!(sim.selected_unit(), None);
                assert_eq!(sim.motion(role).unwrap().motor, Motor::Off);
            }
        }
    }
}

#[test]
fn fresh_attach_restarts_in_order_without_inheriting_partial_rotation() {
    for phase in POST_PHASES {
        for role in 0..2 {
            let (mut sim, now) = interrupt_at(role, phase);
            sim.fresh_attach();
            assert_eq!(sim.selected_unit(), None);
            let earliest = if phase == PostPhase::Homing {
                u64::from(BENCH.step_ms)
            } else {
                START_GAP_MS
            };
            sim.tick(now, GOOD, [INDEX_EDGE; 2]).unwrap();
            assert_eq!(sim.selected_unit(), Some(1));
            if phase != PostPhase::Homing {
                sim.tick(earliest - 1, GOOD, [SIGNAL; 2]).unwrap();
                assert_eq!(sim.motion(0).unwrap().motor, Motor::Queued);
            }
            for current in 0..2 {
                let start =
                    earliest + current as u64 * (SETTLED_MS + u64::from(SAMPLE.period_ms) + 2);
                for offset in [0, SPIN_MS, SETTLED_MS] {
                    sim.tick(start + offset, GOOD, [SIGNAL; 2]).unwrap();
                    assert_eq!(sim.selected_unit(), Some(1 - current));
                    assert!(!sim.write_gate());
                }
                let first = start + SETTLED_MS + 1;
                sim.tick(first, GOOD, [INDEX_EDGE; 2]).unwrap();
                assert_eq!(sim.motion(current).unwrap().rpm(), None);
                sim.tick(first + u64::from(SAMPLE.period_ms), GOOD, [INDEX_EDGE; 2])
                    .unwrap();
                assert_eq!(sim.motion(current).unwrap().rotation, Outcome::Pass);
            }
            assert!(!sim.post_pending());
            assert_eq!(sim.selected_unit(), None);
        }
    }
}

#[test]
fn interrupted_unit_stays_quarantined_across_reattach_while_peer_completes_post() {
    for phase in POST_PHASES {
        for role in 0..2 {
            let (mut sim, now) = interrupt_at(role, phase);
            let mut signals = [SIGNAL; 2];
            signals[role].fault = true;
            sim.tick(now, GOOD, signals).unwrap();
            assert_eq!(sim.motion(role).unwrap().fault, Some(Fault::Mechanism));
            let starts = sim.motion(role).unwrap().starts;
            sim.fresh_attach();
            sim.tick(now, GOOD, [SIGNAL; 2]).unwrap();
            assert_eq!(
                sim.motion(role).unwrap().fault,
                Some(Fault::Mechanism),
                "{role} {phase:?}"
            );
            let peer = 1 - role;
            let start = now + START_GAP_MS;
            for offset in [
                0,
                SPIN_MS,
                SETTLED_MS,
                SETTLED_MS + u64::from(BENCH.index_timeout_ms),
            ] {
                sim.tick(start + offset, GOOD, [SIGNAL; 2]).unwrap();
                assert_ne!(sim.selected_unit(), Some(1 - role));
                assert!(!sim.write_gate());
            }
            let end = start + SETTLED_MS + u64::from(BENCH.index_timeout_ms) + 1;
            sim.tick(end, GOOD, [SIGNAL; 2]).unwrap();
            assert!(!sim.post_pending());
            assert_eq!(sim.motion(role).unwrap().starts, starts);
            assert_eq!(sim.request_motor(role), Err(Denied::Unavailable));
            let read = sim
                .begin(peer, Access::Read, TARGET.generation, SAMPLE.period_ms)
                .unwrap();
            assert!(sim.finish(read));
        }
    }
}

#[test]
fn local_post_cancel_advances_once_and_allows_explicit_recovery() {
    for phase in POST_PHASES {
        for role in 0..2 {
            let (mut sim, now) = interrupt_at(role, phase);
            sim.cancel(role);
            sim.cancel(role);
            assert_eq!(sim.post_pending(), role == 0);
            assert_eq!(sim.selected_unit(), None);
            assert_eq!(sim.motion(role).unwrap().motor, Motor::Off);
            assert_eq!(sim.motion(role).unwrap().fault, None);
            let peer_start = now + START_GAP_MS;
            let peer_end = SETTLED_MS + u64::from(BENCH.index_timeout_ms);
            for offset in [0, SPIN_MS, SETTLED_MS, peer_end] {
                sim.tick(peer_start + offset, GOOD, [SIGNAL; 2]).unwrap();
                assert_ne!(sim.selected_unit(), Some(1 - role));
                assert!(!sim.write_gate());
            }
            assert!(!sim.post_pending());
            if role == 0 {
                assert_eq!(sim.motion(1).unwrap().home, Outcome::Pass);
                assert_eq!(sim.motion(1).unwrap().starts, 1);
            }
            let home = peer_start + peer_end + 1;
            sim.home(role).unwrap();
            sim.tick(home, GOOD, [SIGNAL; 2]).unwrap();
            assert_eq!(sim.motion(role).unwrap().cylinder, None);
            sim.tick(home + u64::from(BENCH.settle_ms), GOOD, [SIGNAL; 2])
                .unwrap();
            assert_eq!(sim.motion(role).unwrap().cylinder, Some(0));
            assert_eq!(sim.selected_unit(), None);
        }
    }
}

const NO_OWNER: Signals = Signals {
    owner_confirmed: false,
    ..SIGNAL
};

#[test]
fn post_handoff_requires_ownership_even_when_first_drive_is_done() {
    let mut sim = pair();
    let handoff = SETTLED_MS + u64::from(BENCH.index_timeout_ms);
    for now in [0, SPIN_MS, SETTLED_MS, handoff] {
        sim.tick(now, GOOD, [SIGNAL; 2]).unwrap();
    }
    assert_eq!(sim.selected_unit(), None);
    assert!(sim.post_pending());
    assert_eq!(
        sim.begin(0, Access::Read, TARGET.generation, 1),
        Err(Denied::Busy)
    );
    let unowned = Signals {
        track_zero: Some(false),
        ..NO_OWNER
    };
    sim.tick(handoff + 1, GOOD, [SIGNAL, unowned]).unwrap();
    assert_eq!(sim.motion(1).unwrap().steps, 0);
    assert_eq!(sim.motion(1).unwrap().starts, 0);
    assert_eq!(sim.selected_unit(), None);
    assert!(!sim.post_pending());
    assert_eq!(sim.home(1), Err(Denied::Unsafe));
    assert_eq!(sim.request_motor(1), Err(Denied::Unsafe));
    let read = sim
        .begin(0, Access::Read, TARGET.generation, SAMPLE.period_ms)
        .unwrap();
    sim.tick(handoff + 2, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(1).unwrap().steps, 0);
    assert_eq!(sim.motion(1).unwrap().starts, 0);
    assert!(sim.finish(read));
    sim.home(1).unwrap();
    sim.tick(handoff + 3, GOOD, [SIGNAL; 2]).unwrap();
    sim.tick(handoff + 3 + u64::from(BENCH.settle_ms), GOOD, [SIGNAL; 2])
        .unwrap();
    assert_eq!(sim.motion(1).unwrap().cylinder, Some(0));
}

#[test]
fn losing_drive_authority_at_each_post_phase_releases_the_connector() {
    for phase in POST_PHASES {
        for role in 0..2 {
            let (mut sim, now) = interrupt_at(role, phase);
            let before = sim.motion(role).unwrap();
            let mut units = [Some(SIGNAL); 2];
            units[1 - role] = Some(Signals {
                index_edge: true,
                track_zero: Some(false),
                ..NO_OWNER
            });
            let due = now + u64::from(BENCH.step_ms);
            sim.tick_units(due, GOOD, &units).unwrap();
            let after = sim.motion(role).unwrap();
            assert_eq!(after.steps, before.steps, "{phase:?} role {role}");
            assert_eq!(after.motor, Motor::Off);
            assert_eq!(after.cylinder, None);
            assert_eq!(after.fault, None);
            assert_ne!(sim.selected_unit(), Some(1 - role));
            assert!(!sim.write_gate());
            sim.tick(due + START_GAP_MS, GOOD, [SIGNAL; 2]).unwrap();
            assert_eq!(sim.motion(role).unwrap().starts, before.starts);
            assert_eq!(sim.motion(role).unwrap().motor, Motor::Off);
        }
    }
}

#[test]
fn revoked_seek_stops_before_next_pulse_and_never_replays() {
    for role in 0..2 {
        let mut sim = ready();
        sim.seek(role, 2).unwrap();
        sim.tick(SAMPLE.observed_ms, GOOD, [SIGNAL; 2]).unwrap();
        let before = sim.motion(role).unwrap();
        assert_eq!(before.steps, 1);
        let due = SAMPLE.observed_ms + u64::from(BENCH.step_ms);
        let mut signals = [SIGNAL; 2];
        signals[role] = Signals {
            track_zero: Some(false),
            ..NO_OWNER
        };
        sim.tick(due, GOOD, signals).unwrap();
        assert_eq!(sim.motion(role).unwrap().steps, before.steps);
        assert_eq!(sim.motion(role).unwrap().cylinder, None);
        assert_eq!(sim.selected_unit(), None);
        assert_eq!(sim.seek(role, 0), Err(Denied::Unsafe));
        let peer = sim
            .begin(1 - role, WRITE, TARGET.generation, SAMPLE.period_ms)
            .unwrap();
        sim.tick(due + 1, GOOD, [SIGNAL; 2]).unwrap();
        assert_eq!(sim.motion(role).unwrap().motor, Motor::Off);
        assert!(sim.finish(peer));
    }
}

#[test]
fn delayed_cancel_cannot_stop_post_or_a_new_lease_on_the_same_role() {
    for role in 0..2 {
        let mut sim = ready();
        let old = sim
            .begin(role, WRITE, TARGET.generation, SAMPLE.period_ms)
            .unwrap();
        sim.fresh_attach();
        let start = SAMPLE.observed_ms + START_GAP_MS;
        let duration = SETTLED_MS + u64::from(BENCH.index_timeout_ms);
        let mut now = start;
        for current in 0..2 {
            for offset in [0, SPIN_MS, SETTLED_MS, duration] {
                now = start + current as u64 * (duration + 1) + offset;
                sim.tick(now, GOOD, [SIGNAL; 2]).unwrap();
                let selected = sim.selected_unit();
                assert!(!sim.cancel_transfer(old));
                assert_eq!(sim.selected_unit(), selected);
            }
        }
        assert!(!sim.post_pending());
        sim.tick(now, GOOD, [sample_at(now); 2]).unwrap();
        let new = sim
            .begin(role, WRITE, TARGET.generation, SAMPLE.period_ms)
            .unwrap();
        assert!(!sim.cancel_transfer(old));
        assert!(sim.write_gate());
        assert_eq!(sim.selected_unit(), Some(1 - role));
        assert!(sim.cancel_transfer(new));
        assert!(!sim.write_gate());
        assert_eq!(sim.selected_unit(), None);
        assert_eq!(sim.motion(role).unwrap().motor, Motor::Off);
        let peer = sim
            .begin(1 - role, Access::Read, TARGET.generation, SAMPLE.period_ms)
            .unwrap();
        assert!(!sim.cancel_transfer(new));
        assert!(!sim.finish(new));
        assert!(sim.finish(peer));
    }
}

#[test]
fn lost_permission_removes_queued_motor_before_start_exclusion_expires() {
    let mut sim = ready();
    sim.reset();
    sim.request_motor(0).unwrap();
    sim.request_motor(1).unwrap();
    let start = SAMPLE.observed_ms + START_GAP_MS;
    sim.tick(start, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(1).unwrap().motor, Motor::Queued);
    let before = sim.motion(1).unwrap().starts;
    sim.tick(start + SPIN_MS, GOOD, [SIGNAL, NO_OWNER]).unwrap();
    assert_eq!(sim.motion(1).unwrap().motor, Motor::Off);
    sim.tick(start + SETTLED_MS, GOOD, [SIGNAL; 2]).unwrap();
    sim.tick(start + START_GAP_MS, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(1).unwrap().starts, before);
    assert_eq!(sim.motion(0).unwrap().motor, Motor::Ready);
}

fn ignored_wake(sim: &mut Controller<2>, wake: MotionWake, now_ms: u64) {
    let selected = sim.selected_unit();
    let motions = [sim.motion(0), sim.motion(1)];
    let pending = sim.motion_wake();
    assert_eq!(
        sim.motion_callback(wake, now_ms, || panic!("stale or early wake sampled pins")),
        Ok(false)
    );
    assert_eq!(sim.selected_unit(), selected);
    assert_eq!([sim.motion(0), sim.motion(1)], motions);
    assert_eq!(sim.motion_wake(), pending);
}

#[test]
fn delayed_seek_wakes_are_single_turn_and_settle_before_release() {
    let away = Signals {
        track_zero: Some(false),
        ..SIGNAL
    };
    for role in 0..2 {
        let mut sim = ready();
        let request = sim.seek(role, 2).unwrap();
        let first = sim.motion_wake().unwrap();
        let delayed = first.due_ms() + u64::from(BENCH.step_ms) * 3;
        assert_eq!(
            sim.motion_callback(first, delayed, || (GOOD, [SIGNAL; 2])),
            Ok(true)
        );
        assert_eq!(sim.motion(role).unwrap().steps, 1);
        let second = sim.motion_wake().unwrap();
        assert_eq!(second.due_ms(), delayed + u64::from(BENCH.step_ms));
        ignored_wake(&mut sim, first, second.due_ms());
        ignored_wake(&mut sim, second, second.due_ms() - 1);
        assert_eq!(
            sim.motion_callback(second, second.due_ms(), || (GOOD, [away; 2])),
            Ok(true)
        );
        let settle = sim.motion_wake().unwrap();
        assert_eq!(
            settle.due_ms(),
            second.due_ms() + u64::from(BENCH.settle_ms)
        );
        ignored_wake(&mut sim, second, settle.due_ms());
        ignored_wake(&mut sim, settle, settle.due_ms() - 1);
        assert_eq!(sim.selected_unit(), Some(1 - role));
        assert_eq!(
            sim.motion_callback(settle, settle.due_ms(), || (GOOD, [away; 2])),
            Ok(true)
        );
        assert_eq!(sim.motion(role).unwrap().steps, 2);
        assert_eq!(sim.selected_unit(), None);
        assert!(!sim.cancel_motion(request));
        ignored_wake(&mut sim, settle, u64::MAX);
    }
}

#[test]
fn cancelled_home_cannot_complete_a_replacement_at_the_same_deadline() {
    for role in 0..2 {
        let mut sim = ready();
        let old = sim.home(role).unwrap();
        let first = sim.motion_wake().unwrap();
        sim.tick(first.due_ms(), GOOD, [SIGNAL; 2]).unwrap();
        let stale = sim.motion_wake().unwrap();
        assert!(sim.cancel_motion(old));
        assert!(!sim.cancel_motion(old));
        assert_eq!(sim.motion(role).unwrap().cylinder, None);
        let replacement = sim.home(role).unwrap();
        assert_ne!(old, replacement);
        let next = sim.motion_wake().unwrap();
        assert_eq!(
            sim.motion_callback(next, next.due_ms(), || (GOOD, [SIGNAL; 2])),
            Ok(true)
        );
        let confirm = sim.motion_wake().unwrap();
        assert_eq!(confirm.due_ms(), stale.due_ms());
        ignored_wake(&mut sim, stale, confirm.due_ms());
        assert!(!sim.cancel_motion(old));
        assert_eq!(sim.motion(role).unwrap().cylinder, None);
        assert_eq!(
            sim.motion_callback(confirm, confirm.due_ms(), || (GOOD, [SIGNAL; 2])),
            Ok(true)
        );
        assert_eq!(sim.motion(role).unwrap().cylinder, Some(0));
        assert!(!sim.cancel_motion(replacement));
    }
}

#[test]
fn delayed_motion_callbacks_cannot_cross_reset_post_or_an_active_write() {
    for role in 0..2 {
        let mut sim = ready();
        let request = sim.seek(role, 1).unwrap();
        let wake = sim.motion_wake().unwrap();
        sim.reset();
        ignored_wake(&mut sim, wake, u64::MAX);
        sim.fresh_attach();
        let start = SAMPLE.observed_ms + START_GAP_MS;
        let duration = SETTLED_MS + u64::from(BENCH.index_timeout_ms);
        let mut now = start;
        for current in 0..2 {
            for offset in [0, SPIN_MS, SETTLED_MS, duration] {
                now = start + current as u64 * (duration + 1) + offset;
                sim.tick(now, GOOD, [SIGNAL; 2]).unwrap();
                assert_eq!(sim.motion_wake(), None);
                ignored_wake(&mut sim, wake, now);
                assert!(!sim.cancel_motion(request));
            }
        }
        sim.tick(now, GOOD, [sample_at(now); 2]).unwrap();
        let write = sim
            .begin(role, WRITE, TARGET.generation, SAMPLE.period_ms)
            .unwrap();
        ignored_wake(&mut sim, wake, u64::MAX);
        assert!(!sim.cancel_motion(request));
        assert!(sim.write_gate());
        assert!(sim.finish(write));
    }
}

#[test]
fn callback_resamples_authority_and_obeys_controller_shutdown_and_timeout() {
    for role in 0..2 {
        let mut sim = ready();
        let request = sim.seek(role, 1).unwrap();
        let wake = sim.motion_wake().unwrap();
        let mut revoked = [SIGNAL; 2];
        revoked[role] = NO_OWNER;
        assert_eq!(
            sim.motion_callback(wake, wake.due_ms(), || (GOOD, revoked)),
            Ok(true)
        );
        assert_eq!(sim.motion(role).unwrap().steps, 0);
        assert!(!sim.cancel_motion(request));
        let peer = sim.home(1 - role).unwrap();
        ignored_wake(&mut sim, wake, u64::MAX);
        let valid = sim.motion_wake().unwrap();
        let failed = Checks {
            memory: Outcome::Fail,
            ..GOOD
        };
        assert_eq!(
            sim.motion_callback(valid, valid.due_ms(), || (failed, [SIGNAL; 2])),
            Err(Denied::Unsafe)
        );
        assert!(!sim.cancel_motion(peer));
        assert_eq!(sim.selected_unit(), None);
        assert!(!sim.write_gate());

        let mut sim = ready();
        let request = sim.home(role).unwrap();
        let wake = sim.motion_wake().unwrap();
        let late = wake.due_ms() + u64::from(BENCH.idle_ms);
        assert_eq!(
            sim.motion_callback(wake, late, || (GOOD, [SIGNAL; 2])),
            Ok(true)
        );
        assert_eq!(sim.motion(role).unwrap().fault, Some(Fault::Timeout));
        assert!(!sim.cancel_motion(request));
        assert_eq!(sim.motion(1 - role).unwrap().fault, None);
    }
}

#[test]
fn cancelling_a_settling_seek_retires_the_pending_wake_and_keeps_step_spacing() {
    for role in 0..2 {
        let mut sim = ready();
        let request = sim.seek(role, 1).unwrap();
        let first = sim.motion_wake().unwrap();
        let mut observations = 0;
        let mut observe = || {
            observations += 1;
            (GOOD, [SIGNAL; 2])
        };
        assert_eq!(
            sim.motion_callback(first, first.due_ms() - 1, &mut observe),
            Ok(false)
        );
        assert_eq!(
            sim.motion_callback(first, first.due_ms(), &mut observe),
            Ok(true)
        );
        let settle = sim.motion_wake().unwrap();
        assert!(sim.cancel_motion(request));
        assert_eq!(sim.motion(role).unwrap().cylinder, None);
        let replacement = sim.home(role).unwrap();
        let home = sim.motion_wake().unwrap();
        assert_eq!(home.due_ms(), settle.due_ms());
        assert_eq!(
            sim.motion_callback(settle, settle.due_ms(), &mut observe),
            Ok(false)
        );
        assert_eq!(
            sim.motion_callback(home, home.due_ms() - 1, &mut observe),
            Ok(false)
        );
        assert_eq!(
            sim.motion_callback(home, home.due_ms(), &mut observe),
            Ok(true)
        );
        assert_eq!(observations, 2);
        assert_eq!(sim.motion(role).unwrap().steps, 1);
        assert!(!sim.cancel_motion(request));
        assert!(sim.cancel_motion(replacement));
    }
}

#[test]
fn motion_queue_coalesces_bursts_and_never_catches_up_in_a_loop() {
    const BURST: usize = 128;
    for role in 0..2 {
        let mut sim = ready();
        let mut queue = MotionQueue::default();
        let request = sim.seek(role, 3).unwrap();
        let first = sim.motion_wake().unwrap();
        let mut samples = 0;
        let mut observe = || {
            samples += 1;
            (GOOD, [SIGNAL; 2])
        };
        assert_eq!(
            queue.dispatch(&mut sim, first.due_ms(), &mut observe),
            Ok(Dispatch::Empty)
        );
        assert_eq!(queue.enqueue(first), Enqueue::Queued);
        for _ in 0..BURST {
            assert_eq!(queue.enqueue(first), Enqueue::Coalesced);
        }
        assert_eq!(
            queue.dispatch(&mut sim, first.due_ms() - 1, &mut observe),
            Ok(Dispatch::Early)
        );
        let late = first.due_ms() + u64::from(BENCH.step_ms) * 3;
        assert_eq!(
            queue.dispatch(&mut sim, late, &mut observe),
            Ok(Dispatch::Ran)
        );
        assert_eq!(sim.motion(role).unwrap().steps, 1);
        let second = sim.motion_wake().unwrap();
        assert_eq!(second.due_ms(), late + u64::from(BENCH.step_ms));
        assert_eq!(queue.enqueue(first), Enqueue::Queued);
        assert_eq!(queue.enqueue(second), Enqueue::ReplacedOlder);
        assert_eq!(queue.enqueue(first), Enqueue::IgnoredOlder);
        assert!(sim.cancel_motion(request));
        assert_eq!(
            queue.dispatch(&mut sim, late, &mut observe),
            Ok(Dispatch::Stale)
        );
        assert_eq!(
            queue.dispatch(&mut sim, second.due_ms(), &mut observe),
            Ok(Dispatch::Empty)
        );
        assert_eq!(samples, 1);
        assert_eq!(sim.motion(role).unwrap().steps, 1);
        assert_eq!(sim.selected_unit(), None);
    }
}

#[test]
fn newer_peer_wake_wins_even_with_an_earlier_deadline() {
    for role in 0..2 {
        for newest_first in [false, true] {
            let mut sim = ready();
            let mut queue = MotionQueue::default();
            let old = sim.seek(role, 1).unwrap();
            sim.tick(SAMPLE.observed_ms, GOOD, [SIGNAL; 2]).unwrap();
            let settle = sim.motion_wake().unwrap();
            assert!(sim.cancel_motion(old));
            let peer = 1 - role;
            let live = sim.seek(peer, 1).unwrap();
            let wake = sim.motion_wake().unwrap();
            assert!(wake.due_ms() < settle.due_ms());
            if newest_first {
                assert_eq!(queue.enqueue(wake), Enqueue::Queued);
                assert_eq!(queue.enqueue(settle), Enqueue::IgnoredOlder);
            } else {
                assert_eq!(queue.enqueue(settle), Enqueue::Queued);
                assert_eq!(queue.enqueue(wake), Enqueue::ReplacedOlder);
            }
            assert_eq!(
                queue.dispatch(&mut sim, wake.due_ms(), || (GOOD, [SIGNAL; 2])),
                Ok(Dispatch::Ran)
            );
            assert_eq!(sim.motion(peer).unwrap().steps, 1);
            assert_eq!(sim.selected_unit(), Some(role));
            assert!(!sim.cancel_motion(old));
            assert!(sim.cancel_motion(live));
        }
    }
}

#[test]
fn full_motion_queue_cannot_delay_safety_polling_or_replay_a_failed_turn() {
    for role in 0..2 {
        let mut sim = ready();
        let mut queue = MotionQueue::default();
        let request = sim.seek(role, 1).unwrap();
        let wake = sim.motion_wake().unwrap();
        assert_eq!(queue.enqueue(wake), Enqueue::Queued);
        let mut revoked = [SIGNAL; 2];
        revoked[role] = NO_OWNER;
        sim.tick(wake.due_ms(), GOOD, revoked).unwrap();
        assert!(!sim.cancel_motion(request));
        assert_eq!(
            queue.dispatch(&mut sim, u64::MAX, || panic!("revoked wake sampled")),
            Ok(Dispatch::Stale)
        );
        let peer = 1 - role;
        let peer_request = sim.home(peer).unwrap();
        let live = sim.motion_wake().unwrap();
        assert_eq!(queue.enqueue(live), Enqueue::Queued);
        let failed = Checks {
            memory: Outcome::Fail,
            ..GOOD
        };
        assert_eq!(
            queue.dispatch(&mut sim, live.due_ms(), || (failed, [SIGNAL; 2])),
            Err(Denied::Unsafe)
        );
        assert_eq!(
            queue.dispatch(&mut sim, live.due_ms(), || panic!("replayed")),
            Ok(Dispatch::Empty)
        );
        assert!(!sim.cancel_motion(peer_request));
        assert_eq!(sim.selected_unit(), None);
        assert!(!sim.write_gate());
        assert_eq!(sim.motion(role).unwrap().steps, 0);
    }
}

#[test]
fn reordered_timer_bursts_keep_only_the_live_turn_after_reset() {
    // The first two notifications are from a cancelled seek. The third
    // belongs to a replacement home, and the last is its settling turn.
    const BURST_LENGTH: u32 = 3;
    for role in 0..2 {
        let mut sim = ready();
        let seek = sim.seek(role, 1).unwrap();
        let first = sim.motion_wake().unwrap();
        sim.tick(first.due_ms(), GOOD, [SIGNAL; 2]).unwrap();
        let cancelled = sim.motion_wake().unwrap();
        assert!(sim.cancel_motion(seek));
        sim.reset();
        let home = sim.home(role).unwrap();
        let replacement = sim.motion_wake().unwrap();
        assert_eq!(cancelled.due_ms(), replacement.due_ms());
        sim.tick(replacement.due_ms(), GOOD, [SIGNAL; 2]).unwrap();
        let current = sim.motion_wake().unwrap();
        let notifications = [first, cancelled, replacement, current];
        for burst in 0..notifications.len().pow(BURST_LENGTH) {
            let mut queue = MotionQueue::default();
            let mut remaining = burst;
            let mut latest = None;
            for _ in 0..BURST_LENGTH {
                let index = remaining % notifications.len();
                remaining /= notifications.len();
                let expected = match latest {
                    None => Enqueue::Queued,
                    Some(previous) if previous == index => Enqueue::Coalesced,
                    Some(previous) if previous > index => Enqueue::IgnoredOlder,
                    Some(_) => Enqueue::ReplacedOlder,
                };
                assert_eq!(queue.enqueue(notifications[index]), expected);
                latest = latest.max(Some(index));
            }
            let expected = if latest == Some(notifications.len() - 1) {
                Dispatch::Early
            } else {
                Dispatch::Stale
            };
            assert_eq!(
                queue.dispatch(&mut sim, current.due_ms() - 1, || panic!(
                    "premature observation"
                )),
                Ok(expected)
            );
            assert_eq!(sim.motion_wake(), Some(current));
        }
        let mut queue = MotionQueue::default();
        assert_eq!(queue.enqueue(current), Enqueue::Queued);
        sim.reset();
        assert_eq!(
            queue.dispatch(&mut sim, current.due_ms(), || panic!("pre-reset timer ran")),
            Ok(Dispatch::Stale)
        );
        assert!(!sim.cancel_motion(home));
        assert_eq!(sim.motion(role).unwrap().cylinder, None);
        assert!(!sim.write_gate());
    }
}

#[test]
fn new_speed_sample_cannot_bridge_an_expired_write_observation() {
    let expiry = SAMPLE.observed_ms + u64::from(BENCH.index_timeout_ms);
    for now in [expiry - 1, expiry, expiry + 1] {
        let mut sim = ready();
        let lease = sim
            .begin(0, WRITE, TARGET.generation, BENCH.index_timeout_ms * 2)
            .unwrap();
        sim.tick(now, GOOD, [sample_at(now), SIGNAL]).unwrap();
        assert_eq!(sim.write_gate(), now < expiry);
        assert_eq!(sim.finish(lease), now < expiry);
    }
}

#[test]
fn lost_timer_foreground_poll_rearms_once_without_burst() {
    for role in 0..2 {
        let mut sim = ready();
        let mut queue = MotionQueue::default();
        let request = sim.seek(role, 2).unwrap();
        let first = sim.motion_wake().unwrap();
        let late = first.due_ms() + u64::from(BENCH.step_ms) * 5;
        sim.poll_safety(late, GOOD, [SIGNAL; 2]).unwrap();
        assert_eq!(sim.motion(role).unwrap().steps, 0);
        assert_eq!(
            queue.poll(&mut sim, late, GOOD, [SIGNAL; 2]),
            Ok(Poll::Recovered)
        );
        assert_eq!(sim.motion(role).unwrap().steps, 1);
        let next = sim.motion_wake().unwrap();
        assert_eq!(queue.enqueue(first), Enqueue::IgnoredOlder);
        let away = Signals {
            track_zero: Some(false),
            ..SIGNAL
        };
        assert_eq!(
            queue.poll(&mut sim, next.due_ms() - 1, GOOD, [away; 2]),
            Ok(Poll::Regular)
        );
        assert_eq!(
            queue.poll(&mut sim, next.due_ms(), GOOD, [away; 2]),
            Ok(Poll::Due)
        );
        let settle = sim.motion_wake().unwrap();
        sim.poll_safety(settle.due_ms(), GOOD, [away; 2]).unwrap();
        assert_eq!(sim.selected_unit(), Some(1 - role));
        assert_eq!(
            queue.poll(&mut sim, settle.due_ms(), GOOD, [away; 2]),
            Ok(Poll::Due)
        );
        assert!(!sim.cancel_motion(request));
        assert_eq!(sim.motion(role).unwrap().steps, 2);
        assert_eq!(sim.selected_unit(), None);
    }
}

#[test]
fn independent_safety_turn_revokes_during_stall_without_starting_work() {
    let mut sim = pair();
    sim.poll_safety(0, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.selected_unit(), None);
    sim.tick(0, GOOD, [SIGNAL; 2]).unwrap();
    sim.poll_safety(SPIN_MS, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(0).unwrap().motor, Motor::Starting);
    sim.tick(SPIN_MS, GOOD, [SIGNAL; 2]).unwrap();
    sim.poll_safety(SETTLED_MS, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(0).unwrap().motor, Motor::Settling);

    for role in 0..2 {
        for inhibit in [
            Signals {
                physical_wp: Some(true),
                ..SIGNAL
            },
            NO_OWNER,
            Signals {
                generation: None,
                ..SIGNAL
            },
        ] {
            let mut sim = ready();
            let lease = sim
                .begin(role, WRITE, TARGET.generation, SAMPLE.period_ms)
                .unwrap();
            let mut inputs = [SIGNAL; 2];
            inputs[role] = inhibit;
            sim.poll_safety(SAMPLE.observed_ms + 1, GOOD, inputs)
                .unwrap();
            assert!(!sim.write_gate());
            sim.tick(SAMPLE.observed_ms + 2, GOOD, [SIGNAL; 2]).unwrap();
            assert!(!sim.finish(lease));
            let peer = sim
                .begin(1 - role, Access::Read, TARGET.generation, SAMPLE.period_ms)
                .unwrap();
            assert!(sim.finish(peer));
        }
    }
}

#[test]
fn safety_timeout_and_shutdown_retire_pending_timers() {
    let mut sim = ready();
    let mut queue = MotionQueue::default();
    let home = sim.home(0).unwrap();
    let wake = sim.motion_wake().unwrap();
    assert_eq!(queue.enqueue(wake), Enqueue::Queued);
    sim.poll_safety(wake.due_ms() + 1, GOOD, [SIGNAL; 2])
        .unwrap();
    assert_eq!(sim.motion_wake(), Some(wake));
    let late = wake.due_ms() + u64::from(BENCH.idle_ms);
    sim.poll_safety(late, GOOD, [SIGNAL; 2]).unwrap();
    assert_eq!(sim.motion(0).unwrap().fault, Some(Fault::Timeout));
    assert_eq!(sim.motion(0).unwrap().steps, 0);
    assert!(!sim.cancel_motion(home));
    let failed = Checks {
        clock: Outcome::Fail,
        ..GOOD
    };
    assert_eq!(
        queue.poll(&mut sim, late, failed, [SIGNAL; 2]),
        Err(Denied::Unsafe)
    );
    assert_eq!(
        queue.dispatch(&mut sim, late, || panic!("stale turn")),
        Ok(Dispatch::Empty)
    );
}

#[test]
fn assembled_pair_rechecks_both_connectors_before_admission() {
    use mountweazle_core::snapshot::{File, ProfileFile, assemble};
    let file = |bytes| File { revision: 7, bytes };
    let mut scratch = [0; 512];
    let settings = assemble(7,file(b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=1\ninstance_id=first\nprofile=lab\n[drive_b]\nphysical_unit=0\ninstance_id=second\nprofile=lab\n[drive_b.overrides]\nhead_settle_ms=15"),
        &[ProfileFile{name:"lab",file:file(b"head_settle_ms=12")}], &mut scratch,&[Some(8..=20),Some(8..=20)]).unwrap();
    let catalog = [("lab", MECHANISM)];
    let evidence = [
        Some(FixtureEvidence {
            instance: "second",
            mechanism: Mechanism {
                settle_ms: 15,
                ..MECHANISM
            },
        }),
        Some(FixtureEvidence {
            instance: "first",
            mechanism: MECHANISM,
        }),
    ];
    let bind = |limit, records| bind_candidate(&settings, &catalog, [limit, Some(LIMIT)], records);
    let pair = bind(Some(LIMIT), evidence).unwrap().map(Option::unwrap);
    assert_eq!(pair.map(Profile::unit), [1, 0]);
    assert_eq!(pair.map(|profile| profile.declared().settle_ms), [12, 15]);
    assert!(pair.iter().all(|profile| profile.write_capable()));
    assert!(
        bind(Some(LIMIT), [evidence[1], evidence[0]])
            .unwrap()
            .iter()
            .flatten()
            .all(|profile| !profile.tested())
    );
    assert_eq!(bind(None, evidence), Err(Invalid::Topology));
    assert_eq!(
        bind(
            Some(Envelope {
                max_settle_ms: 14,
                ..LIMIT
            }),
            evidence
        ),
        Err(Invalid::Timing)
    );
}

#[test]
fn intended_side_must_match_the_observation_even_when_both_are_valid() {
    let other = WriteTarget { head: 1, ..TARGET };
    for role in 0..2 {
        let mut sim = ready();
        assert_eq!(
            sim.begin(role, Access::Write(other), TARGET.generation, 10),
            Err(Denied::Unsafe)
        );
        let mut signals = [SIGNAL; 2];
        signals[role].write_sample = Some(WriteSample {
            target: other,
            ..SAMPLE
        });
        sim.poll_safety(SAMPLE.observed_ms, GOOD, signals).unwrap();
        assert_eq!(
            sim.begin(role, WRITE, TARGET.generation, 10),
            Err(Denied::Unsafe)
        );
        let ticket = sim
            .begin(role, Access::Write(other), TARGET.generation, 10)
            .unwrap();
        sim.poll_safety(SAMPLE.observed_ms, GOOD, [SIGNAL; 2])
            .unwrap();
        assert!(!sim.write_gate());
        assert!(!sim.finish(ticket));
    }
}

#[test]
fn losing_home_during_post_spin_or_index_quarantines_only_the_selected_drive() {
    for phase in POST_PHASES
        .into_iter()
        .filter(|phase| *phase != PostPhase::Homing)
    {
        for role in 0..2 {
            for track_zero in [None, Some(false)] {
                let (mut sim, now) = interrupt_at(role, phase);
                let mut signals = [INDEX_EDGE; 2];
                signals[role].track_zero = track_zero;
                sim.poll_safety(now + 1, GOOD, signals).unwrap();
                let state = sim.motion(role).unwrap();
                assert_eq!(state.fault, Some(Fault::Sensor));
                assert_eq!((state.cylinder, state.motor), (None, Motor::Off));
                assert_eq!(sim.motion(1 - role).unwrap().fault, None);
                assert_eq!(sim.selected_unit(), None);
                assert!(!sim.write_gate());
            }
        }
    }
}

#[test]
fn matching_request_and_sensor_cannot_override_the_physical_envelope() {
    for target in [
        WriteTarget {
            generation: TARGET.generation + 1,
            ..TARGET
        },
        WriteTarget {
            media: Recording {
                double_step: true,
                cylinders: MEDIA.cylinders / 2,
                ..MEDIA
            },
            ..TARGET
        },
        WriteTarget {
            cylinder: 1,
            ..TARGET
        },
        WriteTarget {
            head: MEDIA.heads,
            ..TARGET
        },
    ] {
        let mut sim = ready();
        let signal = Signals {
            write_sample: Some(WriteSample { target, ..SAMPLE }),
            ..SIGNAL
        };
        sim.tick(SAMPLE.observed_ms, GOOD, [signal; 2]).unwrap();
        assert_eq!(
            sim.begin(0, Access::Write(target), TARGET.generation, 10),
            Err(Denied::Unsafe)
        );
        assert!(!sim.write_gate());
    }
}

#[test]
fn early_poll_during_home_confirmation_and_clock_loss_never_grant_motion() {
    for role in 0..2 {
        let mut sim = ready();
        let request = sim.home(role).unwrap();
        sim.tick(SAMPLE.observed_ms, GOOD, [SIGNAL; 2]).unwrap();
        let confirmation = sim.motion_wake().unwrap();
        let mut queue = MotionQueue::default();
        let early = confirmation.due_ms() - 1;
        assert_eq!(
            queue.poll(&mut sim, early, GOOD, [SIGNAL; 2]),
            Ok(Poll::Regular)
        );
        assert_eq!(sim.motion_wake(), Some(confirmation));
        assert_eq!(
            sim.poll_safety(early - 1, GOOD, [SIGNAL; 2]),
            Err(Denied::Clock)
        );
        assert!(!sim.cancel_motion(request));
        sim.fresh_attach();
        assert_eq!(sim.request_motor(role), Err(Denied::Unsafe));
        assert_eq!(
            queue.poll(&mut sim, confirmation.due_ms(), GOOD, [SIGNAL; 2]),
            Err(Denied::Clock)
        );
        assert!(!sim.write_gate());
    }
}

#[test]
fn transient_loss_of_home_during_settling_cannot_be_hidden_by_a_later_sample() {
    for role in 0..2 {
        for track_zero in [None, Some(false)] {
            let mut sim = ready();
            sim.home(role).unwrap();
            sim.tick(SAMPLE.observed_ms, GOOD, [SIGNAL; 2]).unwrap();
            let confirm = sim.motion_wake().unwrap();
            let mut signals = [SIGNAL; 2];
            signals[role].track_zero = track_zero;
            sim.poll_safety(confirm.due_ms() - 1, GOOD, signals)
                .unwrap();
            sim.tick(confirm.due_ms(), GOOD, [SIGNAL; 2]).unwrap();
            let motion = sim.motion(role).unwrap();
            assert_eq!(motion.fault, Some(Fault::Sensor));
            assert_eq!(motion.cylinder, None);
            assert_eq!(motion.home, Outcome::Fail);
        }
    }
}

#[test]
fn observed_home_during_stall_exhausts_inward_travel_even_if_signal_then_drops() {
    for role in 0..2 {
        let (mut sim, now) = interrupt_at(role, PostPhase::Homing);
        let due = now + u64::from(BENCH.step_ms);
        sim.poll_safety(due, GOOD, [SIGNAL; 2]).unwrap();
        let away = Signals {
            track_zero: Some(false),
            ..SIGNAL
        };
        sim.tick(due + 1, GOOD, [away; 2]).unwrap();
        let motion = sim.motion(role).unwrap();
        assert_eq!(motion.steps, 1);
        assert_eq!(motion.fault, Some(Fault::Travel));
    }
}

#[test]
fn swapped_connectors_revoke_only_the_affected_write_during_stalls() {
    for role in 0..2 {
        for unavailable in [
            None,
            Some(NO_OWNER),
            Some(Signals {
                physical_wp: Some(true),
                ..SIGNAL
            }),
        ] {
            let mut sim = ready();
            let ticket = sim
                .begin(role, WRITE, TARGET.generation, SAMPLE.period_ms)
                .unwrap();
            let mut connectors = [Some(SIGNAL); 2];
            connectors[1 - role] = unavailable;
            sim.poll_safety_units(SAMPLE.observed_ms + 1, GOOD, &connectors)
                .unwrap();
            assert!(!sim.write_gate());
            assert!(!sim.finish(ticket));
            let peer = sim
                .begin(1 - role, Access::Read, TARGET.generation, SAMPLE.period_ms)
                .unwrap();
            assert!(sim.finish(peer));
        }
    }
}

#[test]
fn mapped_timer_and_fallback_sample_the_selected_connector_only_when_due() {
    for role in 0..2 {
        for fallback in [false, true] {
            let mut sim = ready();
            let mut queue = MotionQueue::default();
            let request = sim.seek(role, 3).unwrap();
            let wake = sim.motion_wake().unwrap();
            let mut connectors = [Some(SIGNAL); 2];
            connectors[1 - role] = Some(NO_OWNER);
            assert_eq!(queue.enqueue(wake), Enqueue::Queued);
            assert_eq!(
                queue.dispatch_units(&mut sim, wake.due_ms() - 1, || panic!("early sample")),
                Ok(Dispatch::Early)
            );
            if fallback {
                assert_eq!(
                    queue.poll_units(&mut sim, wake.due_ms(), GOOD, &connectors),
                    Ok(Poll::Due)
                );
            } else {
                assert_eq!(
                    queue.dispatch_units(&mut sim, wake.due_ms(), || (GOOD, &connectors)),
                    Ok(Dispatch::Ran)
                );
            }
            assert_eq!(sim.selected_unit(), None);
            assert_eq!(sim.motion(role).unwrap().steps, 0);
            assert!(!sim.cancel_motion(request));
            assert_eq!(queue.enqueue(wake), Enqueue::Queued);
            assert_eq!(
                queue.dispatch_units(&mut sim, wake.due_ms(), || panic!("stale sample")),
                Ok(Dispatch::Stale)
            );
        }
    }
}

// Shared fixture follows the core crate's column formatter.
#[rustfmt::skip]
#[path = "../../core/tests/support/journal_nor.rs"]
mod journal_nor;

#[test]
fn shared_flash_timeout_revokes_write_before_the_next_motion_tick() {
    use journal_nor::{FILTER, Nor, event, pools};
    use mountweazle_core::{
        events::Kind,
        flash_service::{Fault as FlashFault, State},
        record::PAGE_BYTES,
    };

    for kind in [Kind::BotReset, Kind::UsbControllerFault] {
        let mut owner = pools();
        let mut nor = Nor::default();
        let mut page = [0; PAGE_BYTES];
        let mut sim = ready();
        let write = sim.begin(0, WRITE, 7, 10).unwrap();
        let unknown = Checks {
            journal: Outcome::Skipped,
            ..GOOD
        };
        assert!(
            !unknown
                .with_journal_state(owner.diagnostic_state())
                .durable()
        );
        assert_eq!(owner.enqueue(event(kind, 1), &FILTER), Some(true));
        owner.poll(0, true, &mut nor, &mut page).unwrap();
        nor.stuck = true;
        for delay in 1..=3 {
            owner.poll(delay, false, &mut nor, &mut page).unwrap();
            let state = owner.diagnostic_state();
            assert!(!unknown.with_journal_state(state).durable());
            sim.poll_safety_units(
                2025 + delay,
                GOOD.with_journal_state(state),
                &[Some(SIGNAL); 2],
            )
            .unwrap();
            assert_eq!(sim.write_gate(), state == State::Pending);
        }
        assert_eq!(
            owner.diagnostic_state(),
            State::VolatileOnly(FlashFault::BusyTimeout)
        );
        assert!(!sim.finish(write));
        assert!(sim.volatile_only());
        assert_eq!(sim.begin(0, WRITE, 7, 10), Err(Denied::Unsafe));
        let read = sim.begin(0, Access::Read, 7, 10).unwrap();
        assert!(sim.finish(read));
        sim.reset();
        assert!(sim.volatile_only());
        assert!(!sim.finish(write));
    }
}

#[test]
fn repeated_bus_resets_retire_both_roles_even_with_same_deadline() {
    // Replay the observed indication count as a stress bound. No simulated
    // time passes until the final callback, so timestamps cannot identify it.
    const RESET_INDICATIONS: usize = 794;
    let mut sim = ready();
    let mut queue = MotionQueue::default();
    let mut retired = Vec::new();
    for turn in 0..RESET_INDICATIONS {
        let request = sim.home(turn % 2).unwrap();
        let wake = sim.motion_wake().unwrap();
        assert_eq!(
            queue.enqueue(wake),
            if turn == 0 {
                Enqueue::Queued
            } else {
                Enqueue::ReplacedOlder
            }
        );
        sim.reset();
        assert!(!sim.cancel_motion(request));
        assert_eq!(sim.selected_unit(), None);
        assert!(!sim.write_gate());
        retired.push(wake);
    }
    sim.home(0).unwrap();
    let current = sim.motion_wake().unwrap();
    assert_eq!(queue.enqueue(current), Enqueue::ReplacedOlder);
    for wake in retired.into_iter().rev() {
        assert_eq!(wake.due_ms(), current.due_ms());
        assert_eq!(queue.enqueue(wake), Enqueue::IgnoredOlder);
    }
    let due = current.due_ms();
    assert_eq!(
        queue.dispatch_units(&mut sim, due, || (GOOD, &[Some(SIGNAL); 2])),
        Ok(Dispatch::Ran)
    );
    assert_eq!(queue.enqueue(current), Enqueue::Queued);
    assert_eq!(
        queue.dispatch_units(&mut sim, due, || panic!("duplicate sample")),
        Ok(Dispatch::Stale)
    );
    assert_eq!(sim.motion(1).unwrap().steps, 0);
}

#[test]
fn reboot_preserves_relative_event_order_without_inheriting_host_time() {
    use journal_nor::{CRITICAL_PAGES, FILTER, Nor, pools};
    use mountweazle_core::{
        events::Kind,
        flash_service::State,
        record::{PAGE_BYTES, Store, inspect},
    };
    let mut nor = Nor::default();
    let mut scratch = [0; PAGE_BYTES];
    for boot in [21u32, 22] {
        let id = Identity {
            controller: 17,
            boot: boot.into(),
            attach: 1,
            mechanism: 3,
            media_session: Some(71),
        };
        let mut timeline = Timeline::default();
        let mut log = pools();
        let mut expected = Vec::new();
        for (sequence, ms, wall) in [
            (1u32, 0u64, None),
            (2, 10, Some(9000)),
            (3, 10, Some(2000)),
            (4, 11, None),
        ] {
            if sequence > 1 {
                assert!(timeline.synchronize(ms, id, wall));
            }
            let stamp = timeline
                .stamp(
                    ms,
                    id,
                    Privacy {
                        controller: true,
                        mechanism: true,
                        media_session: true,
                    },
                )
                .unwrap();
            assert_eq!(stamp.host_utc_ms, wall);
            let event = stamp.journal_event(Kind::BotReset).unwrap();
            assert_eq!(log.enqueue(event, &FILTER), Some(true));
            expected.extend((Kind::BotReset as u16).to_le_bytes());
            expected.extend(boot.to_le_bytes());
            expected.extend(sequence.to_le_bytes());
            expected.extend((ms * 1000).to_le_bytes());
        }
        for tick in 0..12 {
            log.poll(tick, true, &mut nor, &mut scratch).unwrap();
            if log.diagnostic_state() == State::Idle {
                break;
            }
        }
        assert_eq!(log.diagnostic_state(), State::Idle);
        let page = CRITICAL_PAGES + (boot - 21) as usize;
        let batch = inspect(&nor.pages[page], Store::Events).unwrap().unwrap();
        assert_eq!(batch.generation, boot - 20);
        assert_eq!(batch.payload, expected);
        // Reject synchronization for a different boot.
        assert!(!timeline.synchronize(
            20,
            Identity {
                boot: id.boot + 1,
                ..id
            },
            Some(100)
        ));
    }
    let old = inspect(&nor.pages[CRITICAL_PAGES], Store::Events)
        .unwrap()
        .unwrap();
    assert_eq!(&old.payload[2..6], &21u32.to_le_bytes());
}

#[path = "simulation/phy.rs"]
mod phy;

#[test]
fn a_single_edge_after_reselection_cannot_reinstate_contradicted_write_evidence() {
    let mut sim = ready();
    let edge = Signals {
        index_edge: true,
        ..SIGNAL
    };
    let write = sim.begin(0, WRITE, 7, 1000).unwrap();
    sim.tick(2100, GOOD, [edge, SIGNAL]).unwrap();
    sim.tick(2267, GOOD, [edge, SIGNAL]).unwrap();
    assert!(!sim.finish(write));
    assert_eq!(sim.begin(0, WRITE, 7, 100), Err(Denied::Unsafe));

    let read = sim.begin(0, Access::Read, 7, 1000).unwrap();
    sim.tick(2434, GOOD, [edge, SIGNAL]).unwrap();
    assert!(sim.finish(read));
    assert_eq!(sim.begin(0, WRITE, 7, 100), Err(Denied::Unsafe));

    // An overlapping period remains invalid even after the old display clears.
    for observed_ms in [2466, 2467] {
        let refresh = Signals {
            write_sample: Some(WriteSample {
                observed_ms,
                ..SAMPLE
            }),
            ..SIGNAL
        };
        sim.poll_safety(observed_ms, GOOD, [refresh, SIGNAL])
            .unwrap();
        let request = sim.begin(0, WRITE, 7, 100);
        if observed_ms == 2466 {
            assert_eq!(request, Err(Denied::Unsafe));
        } else {
            assert!(sim.finish(request.unwrap()));
        }
    }
}

#[test]
fn fresh_write_sample_must_also_agree_with_the_visible_index_period() {
    for (period, expected) in [(167, false), (200, true)] {
        let mut sim = ready();
        let read = sim.begin(0, Access::Read, 7, 1000).unwrap();
        let edge = Signals {
            index_edge: true,
            ..SIGNAL
        };
        sim.tick(2100, GOOD, [edge, SIGNAL]).unwrap();
        sim.tick(2100 + period, GOOD, [edge, SIGNAL]).unwrap();
        assert!(sim.finish(read));
        let refresh = Signals {
            write_sample: Some(WriteSample {
                observed_ms: 2500,
                ..SAMPLE
            }),
            ..SIGNAL
        };
        sim.tick(2500, GOOD, [refresh, SIGNAL]).unwrap();
        let result = sim.begin(0, WRITE, 7, 100);
        if expected {
            assert!(sim.finish(result.unwrap()));
        } else {
            assert_eq!(result, Err(Denied::Unsafe));
        }
    }
}
