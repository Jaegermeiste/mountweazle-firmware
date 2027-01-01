// SPDX-License-Identifier: MIT
//! Model physical head positions independently of the controller's estimate.
use super::*;

fn fixture(spec: Mechanism, first: Option<&str>, second: &str) -> Bus {
    let ini = PAIR
        .replacen(
            "post_seek=Minimal\n",
            &first.map_or(String::new(), |mode| format!("post_seek={mode}\n")),
            1,
        )
        .replace(
            "physical_unit=0\npost_seek=Minimal",
            &format!("physical_unit=0\npost_seek={second}"),
        );
    let ini = ini.replace(
        "head_settle_ms=12",
        &format!("head_settle_ms={}", spec.settle_ms),
    );
    Bus::recover(
        [&page(1, &ini), &[0xff; PAGE_BYTES]],
        &[("lab", spec)],
        [Some(LIMIT); 2],
        ["second", "first"].map(|instance| {
            Some(FixtureEvidence {
                instance,
                mechanism: spec,
            })
        }),
        GOOD,
    )
    .unwrap()
}

fn sensors(position: [u16; 2]) -> [Pins; 2] {
    position.map(|track| Pins {
        track_zero_n: u8::from(track != 0),
        ..CLEAR
    })
}

#[test]
fn classic_uses_physical_geometry_and_settles_each_final_step() {
    for (cylinders, extent, step_ms, settle_ms) in [
        (80, 48u16, 4, 12),
        (40, 32, 9, 20),
        (8, 7, 6, 8),
        (1, 0, 4, 12),
    ] {
        let mut bus = fixture(
            Mechanism {
                cylinders,
                step_ms,
                settle_ms,
                ..BENCH
            },
            None,
            "Minimal",
        );
        assert_eq!(bus.profiles()[0].unwrap().post_seek(), PostSeek::Classic);
        let mut position = [0, 0];
        let mut pulses = Vec::new();
        let mut second_start = None;
        for now in 0..5000 {
            let job = tick(&mut bus, now, sensors(position));
            assert_eq!(job.transfer, 0);
            if job.motors & 1 != 0 && second_start.is_none() {
                assert_eq!(position, [0, 0]);
                assert_eq!(bus.controller().motion(0).unwrap().home, Outcome::Pass);
                second_start = Some(now);
            }
            if job.step != 0 {
                assert_eq!(job.select, 2);
                assert_eq!(job.motors, 2);
                match job.step {
                    2 => position[1] += 1,
                    1 => position[1] -= 1,
                    _ => unreachable!(),
                }
                assert!(position[1] < cylinders);
                pulses.push((now, position[1]));
            }
            if !bus.controller().post_pending() {
                break;
            }
        }
        assert!(!bus.controller().post_pending());
        assert!(second_start.is_some());
        assert_eq!(pulses.len(), 2 * usize::from(extent));
        for (index, &(time, track)) in pulses.iter().enumerate() {
            assert!(time >= 500 + u64::from(settle_ms));
            assert_eq!(track, extent - extent.abs_diff(index as u16 + 1));
            if let Some(&(next, _)) = pulses.get(index + 1) {
                let cadence = u64::from(step_ms.max(6));
                let delay = if track == extent {
                    cadence + u64::from(settle_ms) + 1
                } else if index >= usize::from(extent) && track <= 10 {
                    cadence + u64::from(settle_ms)
                } else {
                    cadence
                };
                assert_eq!(next - time, delay);
            }
        }
        let motion = bus.controller().motion(0).unwrap();
        assert_eq!(motion.steps, 2 * u32::from(extent));
        assert_eq!(motion.cylinder, Some(0));
        assert_eq!(motion.home, Outcome::Pass);
        assert_eq!(bus.controller().motion(1).unwrap().steps, 0);
    }
}

#[test]
fn disabled_skips_automatic_motion_and_classic_homes_from_unknown_position() {
    let mut bus = fixture(BENCH, Some("Disabled"), "Classic");
    let mut position = [3, 0];
    for now in 0..3000 {
        let job = tick(&mut bus, now, sensors(position));
        assert_eq!((job.motors | job.select) & 2, 0);
        match job.step {
            2 => position[0] += 1,
            1 => position[0] -= 1,
            0 => (),
            _ => unreachable!(),
        }
        if !bus.controller().post_pending() {
            break;
        }
    }
    assert!(!bus.controller().post_pending());
    let first = bus.controller().motion(0).unwrap();
    assert_eq!((first.starts, first.steps, first.cylinder), (0, 0, None));
    let second = bus.controller().motion(1).unwrap();
    assert_eq!((second.steps, second.cylinder), (99, Some(0)));
    assert_eq!(second.home, Outcome::Pass);
}

#[test]
fn classic_sensor_faults_stop_before_another_pulse_and_allow_peer() {
    for bad_step in [1, 48, 49, 86, 95, 96] {
        let mut bus = fixture(BENCH, None, "Minimal");
        let mut position = [0, 0];
        let mut steps = 0;
        for now in 0..4000 {
            let mut pins = sensors(position);
            if steps == bad_step {
                pins[1].track_zero_n ^= 1;
            }
            let job = tick(&mut bus, now, pins);
            if job.step != 0 {
                assert!(steps < bad_step);
                if job.step == 2 {
                    position[1] += 1;
                } else {
                    position[1] -= 1;
                }
                steps += 1;
            }
            if !bus.controller().post_pending() {
                break;
            }
        }
        let failed = bus.controller().motion(0).unwrap();
        assert_eq!(failed.fault, Some(Fault::Sensor));
        assert_eq!(failed.home, Outcome::Fail);
        assert_eq!(failed.motor, Motor::Off);
        assert_eq!(bus.controller().motion(1).unwrap().home, Outcome::Pass);
    }
}

#[test]
fn classic_reset_cancel_and_timeout_revoke_position_without_replay() {
    for command in [Command::Reset, Command::Stop(0), Command::Safety] {
        let mut bus = fixture(BENCH, None, "Disabled");
        for now in [0, 500, 512] {
            tick(&mut bus, now, BOTH);
        }
        assert_eq!(tick(&mut bus, 513, BOTH).step, 2);
        let pins = sensors([0, 1]);
        let timeout = matches!(command, Command::Safety);
        let now = if timeout { 10000 } else { 514 };
        assert_eq!(run(&mut bus, now, GOOD, pins, command).0, OFF);
        assert_eq!(tick(&mut bus, now + 1, pins), OFF);
        let stopped = bus.controller().motion(0).unwrap();
        assert_eq!(stopped.cylinder, None);
        assert_eq!(stopped.fault, timeout.then_some(Fault::Timeout));
        assert_eq!(stopped.steps, 1);
    }
}

#[test]
fn classic_pair_reports_real_steps_and_requires_fresh_index_after_return() {
    use mountweazle_drive_sim::mechanism::{Monitor, Thresholds};
    let mut bus = fixture(BENCH, None, "Classic");
    let mut position = [0, 0];
    let mut starts = [None; 2];
    let mut returned = [None; 2];
    let mut traces = [0; 2];
    for now in 0..5000 {
        let pins = sensors(position);
        let inputs = core::array::from_fn(|unit| {
            let elapsed = starts[unit].map(|start| now - start).unwrap_or(0);
            // Two edges during travel and two after the return.
            Some((
                pins[unit],
                Signals {
                    index_edge: matches!(elapsed, 600 | 800 | 1400 | 1600),
                    ..SIGNAL
                },
            ))
        });
        let mut job = OFF;
        bus.turn(now, GOOD, inputs, Command::Tick, &mut |output| {
            #[cfg(mw_phy_abi)]
            assert_eq!(dispatch(output, pins), output);
            job = output;
            true
        })
        .unwrap();
        assert_eq!(job.transfer, 0);
        if job.select != 0 {
            let unit = usize::from(job.select == 2);
            assert_eq!(job.select, 1 << unit);
            starts[unit].get_or_insert(now);
            match job.step {
                1 => position[unit] -= 1,
                2 => position[unit] += 1,
                0 => continue,
                _ => unreachable!(),
            }
            traces[unit] += 1;
            if position[unit] == 0 {
                returned[unit] = Some(now);
            }
        }
        if !bus.controller().post_pending() {
            break;
        }
    }
    assert_eq!(starts, [Some(1601), Some(0)]);
    assert!(returned.iter().all(Option::is_some));
    assert_eq!(traces, [96, 96]);
    assert!(!bus.controller().post_pending());
    for role in 0..2 {
        let identity = Identity {
            controller: 11,
            boot: 1,
            attach: 1,
            mechanism: role as u64 + 1,
            media_session: Some(7),
        };
        let limits = Thresholds {
            max_spin_up_ms: 700,
            max_jitter_ms: 1,
            min_samples: 2,
            min_failures: 2,
        };
        let report = Monitor::new(role, identity, None)
            .report(
                bus.controller(),
                &mut Timeline::default(),
                Privacy::default(),
                limits,
            )
            .unwrap();
        assert_eq!(report.lifetime.steps, 96);
        assert_eq!(report.home, Outcome::Pass);
        assert_eq!(report.spin_up, Reading::Derived(600));
        assert_eq!(report.rotation_post, Outcome::Pass);
        assert_eq!(report.speed, Reading::Unavailable);
    }
}

#[test]
fn classic_contradictory_safety_poll_cannot_be_undone() {
    let mut bus = fixture(BENCH, None, "Disabled");
    for now in [0, 500, 512, 513] {
        tick(&mut bus, now, BOTH);
    }
    assert_eq!(run(&mut bus, 519, GOOD, BOTH, Command::Safety).0, OFF);
    assert_eq!(tick(&mut bus, 520, sensors([0, 1])), OFF);
    assert_eq!(
        bus.controller().motion(0).unwrap().fault,
        Some(Fault::Sensor)
    );
}

#[test]
fn reference_cadence_uses_profile_spin_and_never_steps_past_zero() {
    let mut bus = fixture(
        Mechanism {
            spin_ms: 750,
            settle_ms: 15,
            ..BENCH
        },
        None,
        "Disabled",
    );
    for now in [0, 749, 750, 764, 765] {
        assert_eq!(tick(&mut bus, now, BOTH).step, 0);
    }
    for track in 0..48 {
        let now = 766 + 6 * u64::from(track);
        assert_eq!(tick(&mut bus, now, sensors([0, track])).step, 2);
    }
    let turnaround = sensors([0, 48]);
    assert_eq!(tick(&mut bus, 1068, turnaround).step, 0);
    assert_eq!(tick(&mut bus, 1069, turnaround).step, 0);
    for offset in 0..38 {
        let now = 1070 + 6 * u64::from(offset);
        assert_eq!(tick(&mut bus, now, sensors([0, 48 - offset])).step, 1);
    }
    for offset in 0..10 {
        let now = 1313 + 21 * u64::from(offset);
        let pins = sensors([0, 10 - offset]);
        assert_eq!(tick(&mut bus, now - 1, pins).step, 0);
        assert_eq!(tick(&mut bus, now, pins).step, 1);
    }
    assert_eq!(tick(&mut bus, 1522, BOTH).step, 0);
    assert_eq!(bus.controller().motion(0).unwrap().home, Outcome::Skipped);
    assert_eq!(tick(&mut bus, 1523, BOTH).step, 0);
    assert_eq!(bus.controller().motion(0).unwrap().home, Outcome::Pass);
    for now in [2023, 2024] {
        assert_eq!(tick(&mut bus, now, BOTH).step, 0);
    }
    assert!(!bus.controller().post_pending());
    assert_eq!(run(&mut bus, 2025, GOOD, BOTH, Command::Reset).0, OFF);
    assert_eq!(tick(&mut bus, 5000, BOTH), OFF);
}
