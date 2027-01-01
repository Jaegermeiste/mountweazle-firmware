// SPDX-License-Identifier: MIT
use super::*;
use mountweazle_core::record::{self, PAGE_BYTES, Store};
use mountweazle_drive_sim::phy::{Bus, Command, Job, Pins};

type Page = [u8; PAGE_BYTES];
const PAIR: &str = "[system]\nschema_version=2\n\
    [drive_a]\nphysical_unit=1\npost_seek=Minimal\ninstance_id=first\nprofile=lab\n\
    [drive_b]\nphysical_unit=0\npost_seek=Minimal\ninstance_id=second\nprofile=lab\n\
    [profile.lab]\nhead_settle_ms=12\n";
const CLEAR: Pins = Pins {
    track_zero_n: 0,
    protected_n: 1,
    enable_n: 0,
};
const BOTH: [Pins; 2] = [CLEAR; 2];
const OFF: Job = Job {
    motors: 0,
    select: 0,
    step: 0,
    transfer: 0,
    track_zero_n: 0,
};
const EVIDENCE: FixtureEvidence<'_> = FixtureEvidence {
    instance: "first",
    mechanism: MECHANISM,
};

fn page(generation: u32, ini: &str) -> Page {
    let mut slot = [0xff; PAGE_BYTES];
    record::prepare(&mut slot, Store::Settings, generation, ini.as_bytes()).unwrap();
    slot[PAGE_BYTES - record::MARKER_BYTES..].fill(0);
    slot
}

fn boot(slots: [&Page; 2]) -> Result<Bus, Invalid> {
    Bus::recover(
        [slots[0], slots[1]],
        &[("lab", MECHANISM)],
        [Some(LIMIT); 2],
        [
            Some(FixtureEvidence {
                instance: "second",
                ..EVIDENCE
            }),
            Some(EVIDENCE),
        ],
        GOOD,
    )
}

fn cold() -> Bus {
    boot([&page(1, CONFIG), &page(2, PAIR)]).unwrap()
}

#[cfg(mw_phy_abi)]
fn dispatch(job: Job, pins: [Pins; 2]) -> Job {
    unsafe extern "C" {
        fn mw_sim_apply(job: Job, first: Pins, second: Pins) -> Job;
    }
    // SAFETY: model.h and both layout tests assert the same C byte structs.
    // All bit patterns are valid. No pointers or retained state.
    unsafe { mw_sim_apply(job, pins[0], pins[1]) }
}

fn run(
    bus: &mut Bus,
    now: u64,
    checks: Checks,
    pins: [Pins; 2],
    command: Command,
) -> (Job, Result<Option<Ticket>, Denied>) {
    let mut output = None;
    let result = bus.turn(
        now,
        checks,
        pins.map(|levels| Some((levels, SIGNAL))),
        command,
        &mut |job| {
            #[cfg(mw_phy_abi)]
            assert_eq!(dispatch(job, pins), job);
            output = Some(job);
            true
        },
    );
    (output.unwrap(), result)
}

fn tick(bus: &mut Bus, now: u64, pins: [Pins; 2]) -> Job {
    let (job, result) = run(bus, now, GOOD, pins, Command::Tick);
    assert_eq!(result, Ok(None));
    job
}

fn started() -> Bus {
    let mut bus = cold();
    for (now, select, motors) in [
        (0, 2, 2),
        (500, 2, 2),
        (512, 2, 2),
        (1012, 0, 2),
        (1013, 1, 3),
        (1513, 1, 3),
        (1525, 1, 3),
        (2025, 0, 3),
    ] {
        assert_eq!(
            tick(&mut bus, now, BOTH),
            Job {
                select,
                motors,
                ..OFF
            }
        );
    }
    bus
}

#[test]
fn abi_layout_and_host_cost() {
    use std::mem::{align_of, offset_of, size_of};
    assert_eq!((size_of::<Job>(), align_of::<Job>()), (5, 1));
    assert_eq!(
        (
            offset_of!(Job, select),
            offset_of!(Job, step),
            offset_of!(Job, transfer),
            offset_of!(Job, track_zero_n)
        ),
        (1, 2, 3, 4)
    );
    assert_eq!((size_of::<Pins>(), align_of::<Pins>()), (3, 1));
    assert_eq!(
        (offset_of!(Pins, protected_n), offset_of!(Pins, enable_n)),
        (1, 2)
    );
    println!(
        "Controller {} Bus {}",
        size_of::<Controller<2>>(),
        size_of::<Bus>()
    );
}

#[test]
fn committed_pair_is_bound_atomically_before_either_motor_can_start() {
    let old = page(1, CONFIG);
    let mut new = page(2, PAIR);
    assert_eq!(cold().generation(), 2);
    new[PAGE_BYTES - 1] = 0xff;
    let mut fallback = boot([&old, &new]).unwrap();
    assert_eq!(fallback.generation(), 1);
    assert_eq!(tick(&mut fallback, 0, BOTH).motors, 2);
    let blank = [0xff; PAGE_BYTES];
    for (first, second, reason) in [
        (blank, blank, Invalid::Settings),
        (old, page(1, PAIR), Invalid::Settings),
        (old, page(2, &PAIR.replace("=12", "=21")), Invalid::Settings),
        (
            old,
            page(2, &PAIR.replace("lab", "unknown")),
            Invalid::Profile,
        ),
    ] {
        assert_eq!(boot([&first, &second]).err(), Some(reason));
    }
    let replacement = page(3, &PAIR.replace("first", "replacement"));
    let mut bus = boot([&old, &replacement]).unwrap();
    let profile = bus.profiles()[0].unwrap();
    assert!(profile.declared().writable);
    assert!(!profile.tested());
    assert_eq!(tick(&mut bus, 0, BOTH), OFF);
    assert_eq!(tick(&mut bus, 1, BOTH).motors, 1);
}

#[test]
fn step_is_an_event_even_when_a_timer_or_poll_repeats() {
    let mut bus = started();
    assert_eq!(
        run(&mut bus, 2025, GOOD, BOTH, Command::Seek(0, 80)).1,
        Err(Denied::Bounds)
    );
    assert_eq!(
        run(&mut bus, 2025, GOOD, BOTH, Command::Seek(0, 1)).1,
        Ok(None)
    );
    assert_eq!(
        tick(&mut bus, 2025, BOTH),
        Job {
            motors: 3,
            select: 2,
            step: 2,
            transfer: 0,
            ..OFF
        }
    );
    let mut away = BOTH;
    away[1].track_zero_n = 1;
    assert_eq!(run(&mut bus, 2025, GOOD, away, Command::Safety).0.step, 0);
    assert_eq!(tick(&mut bus, 2025, away).step, 0);
    assert_eq!(tick(&mut bus, 2037, away).select, 0);
    assert_eq!(
        run(&mut bus, 2037, GOOD, away, Command::Seek(0, 0)).1,
        Ok(None)
    );
    assert_eq!(tick(&mut bus, 2037, away).step, 1);
    assert_eq!(tick(&mut bus, 2049, BOTH).select, 0);
    assert_eq!(run(&mut bus, 2050, GOOD, BOTH, Command::Reset).0, OFF);
    assert_eq!(
        run(&mut bus, 2051, GOOD, BOTH, Command::Motor(1)).1,
        Ok(None)
    );
    assert_eq!(tick(&mut bus, 2051, BOTH).motors, 1);
    let (unchanged, result) = run(&mut bus, 2052, GOOD, BOTH, Command::Stop(2));
    assert_eq!(result, Err(Denied::InvalidUnit));
    assert_eq!(unchanged.motors, 1);
    assert_eq!(run(&mut bus, 2052, GOOD, BOTH, Command::Stop(1)).0, OFF);
    assert_eq!(
        run(&mut bus, 2053, GOOD, BOTH, Command::Home(0)).1,
        Ok(None)
    );
    // Reaching zero exhausted inward travel. Reset cannot grant another pulse.
    assert_eq!(tick(&mut bus, 2053, away), OFF);
    assert_eq!(
        bus.controller().motion(0).unwrap().fault,
        Some(Fault::Travel)
    );
    let mut bus = cold();
    assert_eq!(
        tick(&mut bus, 0, away),
        Job {
            select: 2,
            step: 1,
            ..OFF
        }
    );
    assert_eq!(tick(&mut bus, 1, away).step, 0);
    assert_eq!(tick(&mut bus, 4, BOTH).motors, 2);
}

fn begin(access: Access) -> Command {
    Command::Begin {
        role: 0,
        access,
        generation: 7,
        duration_ms: 20,
    }
}

#[test]
fn write_samples_follow_the_connector_and_loss_revokes_before_dispatch() {
    for (pins, checks) in [
        (
            Pins {
                protected_n: 0,
                ..CLEAR
            },
            GOOD,
        ),
        (
            Pins {
                protected_n: 2,
                ..CLEAR
            },
            GOOD,
        ),
        (
            Pins {
                enable_n: 1,
                ..CLEAR
            },
            GOOD,
        ),
        (
            Pins {
                enable_n: 2,
                ..CLEAR
            },
            GOOD,
        ),
        (
            CLEAR,
            Checks {
                journal: Outcome::Fail,
                ..GOOD
            },
        ),
    ] {
        let mut bus = started();
        let (job, result) = run(&mut bus, 2025, GOOD, [pins, CLEAR], begin(WRITE));
        let ticket = result.unwrap().unwrap();
        assert_eq!(
            job,
            Job {
                motors: 3,
                select: 2,
                step: 0,
                transfer: 2,
                ..OFF
            }
        );
        let (job, result) = run(&mut bus, 2026, checks, [CLEAR, pins], Command::Safety);
        assert_eq!(result, Ok(None));
        assert_eq!(job.transfer, 0);
        assert_eq!(
            run(&mut bus, 2026, checks, [CLEAR, pins], begin(WRITE)).1,
            Err(Denied::Unsafe)
        );
        let (job, result) = run(&mut bus, 2026, checks, [CLEAR, pins], begin(Access::Read));
        assert_eq!(job.transfer, 1);
        let read = result.unwrap().unwrap();
        assert_eq!(
            run(&mut bus, 2027, checks, BOTH, Command::Finish(ticket)).1,
            Err(Denied::Unavailable)
        );
        assert_eq!(
            run(&mut bus, 2027, checks, BOTH, Command::Finish(read)).1,
            Ok(None)
        );
    }
}

#[test]
fn rejected_dispatch_latches_off_and_clock_loss_publishes_off() {
    let mut bus = started();
    assert_eq!(
        run(&mut bus, 1, GOOD, BOTH, Command::Tick),
        (OFF, Err(Denied::Clock))
    );
    let mut bus = started();
    assert_eq!(
        bus.turn(
            2025,
            GOOD,
            [Some((CLEAR, SIGNAL)); 2],
            begin(WRITE),
            &mut |job| {
                assert_eq!(job.transfer, 2);
                #[cfg(mw_phy_abi)]
                assert_eq!(
                    dispatch(
                        job,
                        [
                            CLEAR,
                            Pins {
                                protected_n: 0,
                                ..CLEAR
                            }
                        ]
                    ),
                    OFF
                );
                false
            }
        ),
        Err(Denied::Unsafe)
    );
    assert!(!bus.controller().write_gate());
    assert_eq!(bus.controller().diagnostics().transport, Outcome::Fail);
    for role in 0..2 {
        let motion = bus.controller().motion(role).unwrap();
        assert_eq!(motion.motor, Motor::Off);
        assert_eq!(motion.cylinder, None);
    }
    assert_eq!(
        bus.turn(2026, GOOD, [None; 2], Command::Tick, &mut |_| panic!()),
        Err(Denied::Unsafe)
    );
}

#[test]
fn selected_index_and_connector_failure_stay_local() {
    let mut bus = cold();
    for now in [0, 500, 512, 525, 725] {
        let sample = Signals {
            index_edge: now >= 525,
            ..SIGNAL
        };
        bus.turn(
            now,
            GOOD,
            [Some((CLEAR, SIGNAL)), Some((CLEAR, sample))],
            Command::Tick,
            &mut |job| {
                #[cfg(mw_phy_abi)]
                assert_eq!(dispatch(job, BOTH), job);
                assert_eq!(job.select, if now < 725 { 2 } else { 0 });
                true
            },
        )
        .unwrap();
    }
    assert_eq!(bus.controller().motion(0).unwrap().rpm(), Some(300));
    assert_eq!(bus.controller().motion(1).unwrap().rpm(), None);
    bus.turn(
        726,
        GOOD,
        [Some((CLEAR, SIGNAL)), None],
        Command::Tick,
        &mut |job| {
            assert_eq!(
                job,
                Job {
                    select: 1,
                    motors: 1,
                    ..OFF
                }
            );
            true
        },
    )
    .unwrap();
    assert_eq!(
        bus.controller().motion(0).unwrap().fault,
        Some(Fault::Mechanism)
    );
}

#[cfg(mw_phy_abi)]
#[test]
fn c_dispatch_rejects_bad_masks_directions_and_late_protection() {
    let write = Job {
        motors: 1,
        select: 1,
        transfer: 2,
        ..OFF
    };
    for bad in [
        Job { motors: 4, ..write },
        Job { select: 3, ..write },
        Job { step: 3, ..write },
        Job {
            transfer: 3,
            ..write
        },
        Job { motors: 2, ..write },
        Job { select: 0, ..write },
        Job { step: 2, ..write },
        Job {
            step: 1,
            transfer: 0,
            ..write
        },
    ] {
        assert_eq!(dispatch(bad, BOTH), OFF);
    }
    for blocked in [
        Pins {
            track_zero_n: 1,
            ..CLEAR
        },
        Pins {
            protected_n: 0,
            ..CLEAR
        },
        Pins {
            enable_n: 1,
            ..CLEAR
        },
        Pins {
            track_zero_n: 2,
            ..CLEAR
        },
        Pins {
            protected_n: 2,
            ..CLEAR
        },
        Pins {
            enable_n: 2,
            ..CLEAR
        },
    ] {
        assert_eq!(dispatch(write, [blocked, CLEAR]), OFF);
        assert_eq!(dispatch(write, [CLEAR, blocked]), write);
    }
}

#[test]
fn custom_override_needs_its_own_evidence_and_cannot_raise_a_limit() {
    let settings = |delay| {
        page(
            3,
            &format!("{PAIR}[drive_b.overrides]\nhead_settle_ms={delay}\n"),
        )
    };
    let old = page(2, PAIR);
    assert_eq!(boot([&old, &settings(21)]).err(), Some(Invalid::Settings));
    let custom = settings(15);
    let bus = boot([&old, &custom]).unwrap();
    assert!(bus.profiles()[0].unwrap().tested());
    let changed = bus.profiles()[1].unwrap();
    assert_eq!(changed.declared().settle_ms, 15);
    assert!(!changed.write_capable());
    let verified = FixtureEvidence {
        instance: "second",
        mechanism: Mechanism {
            settle_ms: 15,
            ..MECHANISM
        },
    };
    let bus = Bus::recover(
        [&old, &custom],
        &[("lab", MECHANISM)],
        [Some(LIMIT); 2],
        [Some(verified), Some(EVIDENCE)],
        GOOD,
    )
    .unwrap();
    assert!(bus.profiles()[1].unwrap().write_capable());
}

#[test]
fn unknown_track_zero_and_failed_post_block_outputs() {
    let mut bus = cold();
    assert_eq!(
        tick(
            &mut bus,
            0,
            [
                CLEAR,
                Pins {
                    track_zero_n: 255,
                    ..CLEAR
                }
            ]
        ),
        OFF
    );
    assert_eq!(
        bus.controller().motion(0).unwrap().fault,
        Some(Fault::Sensor)
    );
    assert_eq!(tick(&mut bus, 1, BOTH).motors, 1);
    let checks = Checks {
        write_gate_control: Outcome::Unavailable,
        ..GOOD
    };
    assert_eq!(
        run(&mut bus, 2, checks, BOTH, Command::Safety),
        (OFF, Err(Denied::Unsafe))
    );
}

#[path = "sampling.rs"]
mod sampling;

#[path = "phy/spindles.rs"]
mod spindles;

#[test]
fn oscillator_loss_revokes_both_roles_without_another_tick_or_replay() {
    for role in 0..2 {
        for access in [WRITE, Access::Read] {
            let mut bus = started();
            let start = || Command::Begin {
                role,
                access,
                generation: 7,
                duration_ms: 20,
            };
            let (job, result) = run(&mut bus, 2025, GOOD, BOTH, start());
            assert_eq!(job.select, 1 << (1 - role));
            assert_ne!(job.transfer, 0);
            let ticket = result.unwrap().unwrap();
            for _ in 0..2 {
                let emergency = bus.clock_loss();
                assert_eq!(emergency, OFF);
                #[cfg(mw_phy_abi)]
                assert_eq!(dispatch(emergency, BOTH), OFF);
                assert!(!bus.controller().write_gate());
                assert_eq!(bus.controller().diagnostics().clock, Outcome::Fail);
                for peer in 0..2 {
                    assert_eq!(bus.controller().motion(peer).unwrap().cylinder, None);
                }
            }
            for command in [
                Command::Finish(ticket),
                Command::Reset,
                Command::Tick,
                start(),
                Command::Motor(1 - role),
            ] {
                assert_eq!(
                    run(&mut bus, 2026, GOOD, BOTH, command),
                    (OFF, Err(Denied::Clock))
                );
            }
        }
    }
}

#[test]
fn oscillator_loss_cancels_motion_before_a_delayed_wake_can_observe_pins() {
    for role in 0..2 {
        let mut sim = ready();
        sim.seek(role, 1).unwrap();
        let mut queue = MotionQueue::default();
        assert_eq!(queue.enqueue(sim.motion_wake().unwrap()), Enqueue::Queued);
        sim.clock_loss();
        sim.fresh_attach();
        assert_eq!(
            queue.dispatch(&mut sim, u64::MAX, || panic!("obsolete wake")),
            Ok(Dispatch::Stale)
        );
        assert_eq!(sim.tick(2026, GOOD, [SIGNAL; 2]), Err(Denied::Clock));
        assert_eq!(sim.selected_unit(), None);
    }
}

#[test]
fn oscillator_loss_clears_a_step_and_stops_initial_spin_up() {
    let mut bus = cold();
    assert_ne!(tick(&mut bus, 0, BOTH).motors, 0);
    assert_eq!(bus.clock_loss(), OFF);
    assert_eq!(
        run(&mut bus, 500, GOOD, BOTH, Command::Tick),
        (OFF, Err(Denied::Clock))
    );

    for role in 0..2 {
        let mut bus = started();
        assert_eq!(
            run(&mut bus, 2025, GOOD, BOTH, Command::Seek(role, 1)).1,
            Ok(None)
        );
        assert_ne!(tick(&mut bus, 2025, BOTH).step, 0);
        assert_eq!(bus.clock_loss(), OFF);
        assert_eq!(
            run(&mut bus, 2029, GOOD, BOTH, Command::Tick),
            (OFF, Err(Denied::Clock))
        );
    }
}

#[path = "phy/classic.rs"]
mod classic;

#[path = "phy/commands.rs"]
mod commands;
