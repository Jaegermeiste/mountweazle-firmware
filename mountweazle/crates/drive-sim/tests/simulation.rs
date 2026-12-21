// SPDX-License-Identifier: MIT
use mountweazle_drive_sim::{controller::*, health::*, profile::*};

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
};
const SIGNAL: Signals = Signals {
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
    Some(Profile::checked(unit, MECHANISM, LIMIT, Some(MECHANISM)).unwrap())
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
            [None, Some(MECHANISM)],
        )
    };
    let [Some(profile), None] = load(CONFIG).unwrap() else {
        panic!("expected one drive")
    };
    assert_eq!(profile.unit(), 1);
    assert!(profile.write_capable());
    let custom = load(&CONFIG.replace("12", "16")).unwrap()[0].unwrap();
    assert_eq!(custom.declared().settle_ms, 16);
    assert!(!custom.tested());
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
    sim.tick(5000, GOOD, [low, SIGNAL]).unwrap();
    assert_eq!(sim.motion(0).unwrap().fault, Some(Fault::Timeout));
    assert_eq!(sim.motion(0).unwrap().steps, 80);
    sim.tick(5001, GOOD, [Signals::default(); 2]).unwrap();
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
        let write = sim.begin(0, Access::Write, 7, 50).unwrap();
        assert!(sim.write_gate());
        assert_eq!(sim.selected_unit(), Some(1));
        assert_eq!(sim.begin(1, Access::Read, 7, 1), Err(Denied::Busy));
        sim.tick(2026, GOOD, [blocked, SIGNAL]).unwrap();
        assert!(!sim.write_gate());
        assert_eq!(sim.selected_unit(), None);
        assert!(sim.begin(0, Access::Write, 7, 1).is_err());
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
        sim.begin(0, Access::Write, 7, 2).unwrap();
        assert_eq!(sim.tick(2026, checks, [SIGNAL; 2]), Err(Denied::Unsafe));
        assert_eq!(sim.diagnostics(), checks);
        assert_eq!(sim.selected_unit(), None);
        assert!(!sim.write_gate());
        assert_eq!(sim.request_motor(0), Err(Denied::Unsafe));
    }
    for time in [2024, u64::MAX] {
        let mut sim = ready();
        sim.begin(0, Access::Write, 7, 10).unwrap();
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
    sim.begin(0, Access::Write, 7, 10).unwrap();
    sim.tick(2026, degraded, [SIGNAL; 2]).unwrap();
    assert!(sim.volatile_only());
    assert!(!sim.write_gate());
    assert_eq!(sim.begin(0, Access::Write, 7, 10), Err(Denied::Unsafe));
    let read = sim.begin(0, Access::Read, 7, 10).unwrap();
    assert!(sim.finish(read));
}

#[test]
fn expiration_cancel_reset_and_late_ack_are_independent() {
    let mut sim = ready();
    for interval in [0, u32::MAX] {
        assert_eq!(
            sim.begin(0, Access::Write, 7, interval),
            Err(Denied::Bounds)
        );
    }
    let expired = sim.begin(0, Access::Write, 7, 10).unwrap();
    sim.tick(2035, GOOD, [SIGNAL; 2]).unwrap();
    assert!(!sim.write_gate());
    let cancelled = sim.begin(0, Access::Write, 7, 10).unwrap();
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
    let old = sim.begin(0, Access::Write, 7, 10).unwrap();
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
        let profile = Profile::checked(0, spec, Envelope { rpm, ..LIMIT }, Some(spec)).unwrap();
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
        assert_eq!(sim.begin(0, Access::Write, 7, 50), Err(Denied::Unsafe));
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
    assert_eq!(sim.begin(1, Access::Write, 8, 10), Err(Denied::Unsafe));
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
    sim.request_motor(0).unwrap();
    for time in [1, 501, 513] {
        sim.tick(time, GOOD, [SIGNAL; 2]).unwrap();
    }
    assert_eq!(sim.begin(0, Access::Write, 7, 50), Err(Denied::Unsafe));
    assert_eq!(sim.seek(0, 5), Err(Denied::Unavailable));
}
