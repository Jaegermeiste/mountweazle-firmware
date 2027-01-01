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
    let bus = fixture(BENCH, None, "Classic");
    paired_post(bus, [1, 0], [[600, 800, 1400, 1600]; 2]);
}

#[test]
fn combo_defaults_follow_the_faster_first_mechanism_on_unit_zero() {
    // Provisional lab timing only. Both roles default to Classic.
    let config = "[system]\nschema_version=2\n\
        [drive_a]\nphysical_unit=0\ninstance_id=large\nprofile=fast\n\
        [drive_b]\nphysical_unit=1\ninstance_id=small\nprofile=lab\n\
        [profile.fast]\nhead_settle_ms=12\n[profile.lab]\nhead_settle_ms=12\n";
    let fast = Mechanism { rpm: 360, ..BENCH };
    let bus = Bus::recover(
        [&page(1, config), &[0xff; PAGE_BYTES]],
        &[("fast", fast), ("lab", BENCH)],
        [Some(Envelope { rpm: 360, ..LIMIT }), Some(LIMIT)],
        [
            Some(FixtureEvidence {
                instance: "large",
                mechanism: fast,
            }),
            Some(FixtureEvidence {
                instance: "small",
                mechanism: BENCH,
            }),
        ],
        GOOD,
    )
    .unwrap();
    // Rounded 360 and 300 RPM intervals. A swapped INDEX source fails
    // the corresponding rotation check even with correct step counts.
    paired_post(
        bus,
        [0, 1],
        [[600, 767, 1434, 1600], [600, 800, 1400, 1600]],
    );
}

fn paired_post(mut bus: Bus, units: [usize; 2], edges: [[u64; 4]; 2]) {
    use mountweazle_drive_sim::mechanism::{Monitor, Thresholds};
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
                    index_edge: edges[unit].contains(&elapsed),
                    write_sample: None,
                    writable_media: false,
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
    assert_eq!(units.map(|unit| starts[unit]), [Some(0), Some(1601)]);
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

/// Observe actual job edges, independent of the scheduler's internal counters.
/// A logical role may be on either connector. Neither has writable media.
#[test]
fn empty_drive_post_matrix_preserves_role_order_and_motor_spacing() {
    for swapped in [false, true] {
        for first in ["Classic", "Minimal", "Disabled"] {
            for second in ["Classic", "Minimal", "Disabled"] {
                empty_pair(swapped, [first, second]);
            }
        }
    }
}

fn empty_pair(swapped: bool, modes: [&str; 2]) {
    let units = if swapped { [1, 0] } else { [0, 1] };
    let names = ["first", "second"];
    let mut ini = String::from("[system]\nschema_version=2\n");

    for (role, section) in ["drive_a", "drive_b"].iter().enumerate() {
        let unit = units[role];
        let name = names[unit];
        let mode = modes[role];
        ini.push_str(&format!(
            "[{section}]\nphysical_unit={unit}\npost_seek={mode}\ninstance_id={name}\nprofile=lab\n"
        ));
    }

    ini.push_str("[profile.lab]\nhead_settle_ms=12\n");
    let mut bus = Bus::recover(
        [&page(1, &ini), &[0xff; PAGE_BYTES]],
        &[("lab", BENCH)],
        [Some(LIMIT); 2],
        names.map(|instance| {
            Some(FixtureEvidence {
                instance,
                mechanism: BENCH,
            })
        }),
        GOOD,
    )
    .unwrap();
    let mut position = [0u16; 2];
    let mut steps = [0; 2];
    let mut previous = 0;
    let mut starts = Vec::new();

    for now in 0..5000 {
        let pins = sensors(position).map(|pin| Pins { enable_n: 1, ..pin });
        let inputs = pins.map(|pin| {
            Some((
                pin,
                Signals {
                    generation: None,
                    write_sample: None,
                    writable_media: false,
                    ..SIGNAL
                },
            ))
        });
        let mut job = None;
        bus.turn(now, GOOD, inputs, Command::Tick, &mut |out| {
            #[cfg(mw_phy_abi)]
            assert_eq!(dispatch(out, pins), out);
            job = Some(out);
            true
        })
        .unwrap();
        let job = job.unwrap();
        assert_eq!(job.transfer, 0);
        assert!(matches!(job.select, 0..=2));
        let rising = job.motors & !previous;
        previous = job.motors;
        if rising != 0 {
            assert!(matches!(rising, 1 | 2));
            starts.push((now, rising));
        }
        if job.step != 0 {
            assert_ne!(job.select, 0);
            let unit = usize::from(job.select == 2);
            steps[unit] += 1;
            match job.step {
                1 => position[unit] -= 1,
                2 => position[unit] += 1,
                _ => unreachable!(),
            }
            assert!(position[unit] <= 48);
        }
        if !bus.controller().post_pending() {
            break;
        }
    }

    assert!(!bus.controller().post_pending());
    assert_eq!(position, [0, 0]);
    let mut edges = starts.iter();
    for (role, unit) in units.into_iter().enumerate() {
        if modes[role] != "Disabled" {
            assert_eq!(edges.next().unwrap().1, 1 << unit);
            let motion = bus.controller().motion(role).unwrap();
            assert_eq!(motion.rotation, Outcome::Unavailable);
            assert_eq!(motion.home, Outcome::Pass);
            assert_eq!(motion.fault, None);
        }
        assert_eq!(steps[unit], if modes[role] == "Classic" { 96 } else { 0 });
    }
    assert!(edges.next().is_none());
    if starts.len() == 2 {
        let spacing = starts[1].0 - starts[0].0;
        assert!(spacing >= u64::from(BENCH.start_gap_ms));
        assert_eq!(spacing, if modes[0] == "Classic" { 1236 } else { 600 });
    }
}

#[test]
fn removal_during_index_wait_releases_role_but_keeps_motor_deadline() {
    let mut sim = pair();
    for now in [0, 500, 512, 520] {
        sim.tick(
            now,
            GOOD,
            [
                Signals {
                    index_edge: now == 520,
                    ..SIGNAL
                },
                SIGNAL,
            ],
        )
        .unwrap();
    }
    let absent = Signals {
        generation: None,
        write_sample: None,
        index_edge: true,
        ..SIGNAL
    };
    sim.tick(521, GOOD, [absent, SIGNAL]).unwrap();
    let first = sim.motion(0).unwrap();
    assert_eq!(first.rotation, Outcome::Unavailable);
    assert_eq!(first.period_ms, None);
    assert_eq!(first.spin_up_ms, None);
    assert_eq!(first.fault, None);
    assert_eq!(sim.selected_unit(), None);
    for (now, starts) in [(522, 0), (599, 0), (600, 1)] {
        sim.tick(now, GOOD, [absent, SIGNAL]).unwrap();
        assert_eq!(sim.motion(1).unwrap().starts, starts);
        assert!(!sim.write_gate());
    }
}
