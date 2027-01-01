// SPDX-License-Identifier: MIT
use super::*;
use mountweazle_drive_sim::health::checkpoint::{BLANK, Error, Origin, Pair, Slot, Step, Usage};

const NEXT: Identity = Identity {
    boot: ID.boot + 1,
    attach: ID.attach + 1,
    media_session: None,
    ..ID
};
const KEY: u64 = 0x0726_d8bc_f51a_39e2;
const BODY: usize = 70;

fn no_write(_: Step, _: &mut Slot) -> bool {
    panic!("unexpected synthetic slot operation")
}

fn save(monitor: &mut Monitor, bus: &Bus, slots: &mut Pair) -> Result<u32, Error> {
    monitor.checkpoint(bus.controller(), slots, |_, _| true)
}

fn reboot(slots: &Pair) -> Result<(Report, Option<Origin>), Error> {
    let (monitor, origin) = Monitor::recover(0, NEXT, None, slots)?;
    Ok((report(&monitor, &cold(), &mut Timeline::default()), origin))
}

fn attempt(monitor: &mut Monitor, bus: &mut Bus, now: u64, generation: u64, result: ReadResult) {
    let ticket = read(bus, now, generation);
    assert!(monitor.begin(bus.controller(), ticket));
    assert!(monitor.complete(bus.controller(), ticket, result));
    let levels = Signals {
        generation: Some(generation),
        ..SIGNAL
    };
    bus.turn(
        now,
        GOOD,
        [Some((CLEAR, SIGNAL)), Some((CLEAR, levels))],
        Command::Finish(ticket),
        &mut |job| {
            #[cfg(mw_phy_abi)]
            assert_eq!(dispatch(job, BOTH), job);
            job.transfer == 0
        },
    )
    .unwrap();
}

fn failed_once() -> (Bus, Monitor) {
    let mut bus = started();
    let mut monitor = Monitor::new(0, ID, Some(KEY));
    attempt(&mut monitor, &mut bus, 2025, 7, ReadResult::Unreadable);
    (bus, monitor)
}

#[test]
fn every_cut_recovers_a_complete_generation_or_identifies_interrupted_initialization() {
    assert_eq!(size_of::<Slot>(), 72);
    for prior in 0..=2 {
        for cut in std::iter::once(Step::Erase)
            .chain((0..BODY).step_by(2).map(Step::Halfword))
            .chain([Step::Commit])
        {
            let (mut bus, mut monitor) = failed_once();
            let mut slots = BLANK;
            if prior >= 1 {
                assert_eq!(save(&mut monitor, &bus, &mut slots), Ok(1));
                attempt(&mut monitor, &mut bus, 2030, 7, ReadResult::Success);
            }
            if prior == 2 {
                assert_eq!(save(&mut monitor, &bus, &mut slots), Ok(2));
                assert_eq!(monitor.reset_stats().unwrap().counts(), (2, 1));
            }
            let target = prior % 2;
            let other = slots[1 - target];
            assert_eq!(
                monitor.checkpoint(bus.controller(), &mut slots, |step, _| step != cut),
                Err(Error::Interrupted)
            );
            assert_eq!(slots[1 - target], other);
            if prior == 0 && matches!(cut, Step::Halfword(_)) {
                assert_eq!(reboot(&slots).unwrap_err(), Error::Incomplete);
                continue;
            }
            let expected = prior + usize::from(cut == Step::Commit);
            let (snapshot, origin) = reboot(&slots).unwrap();
            assert_eq!(
                origin.map_or(0, |value| value.generation as usize),
                expected
            );
            assert_eq!(
                (snapshot.history.samples, snapshot.history.failures),
                [(0, 0), (1, 1), (2, 1), (0, 0)][expected]
            );
            assert_eq!(
                snapshot.lifetime.runtime_ms,
                [0, 2025, 2030, 2030][expected]
            );
            assert_eq!(snapshot.history.session_samples, 0);
            assert_eq!(snapshot.last_read_ms, None);
            if cut == Step::Commit {
                assert_eq!(
                    monitor.checkpoint(bus.controller(), &mut slots, no_write),
                    Err(Error::Stale)
                );
            }
        }
    }
}

#[test]
fn correlation_survives_without_keys_and_usage_is_added_once_per_boot() {
    let (mut bus, mut monitor) = failed_once();
    let mut slots = BLANK;
    assert_eq!(save(&mut monitor, &bus, &mut slots), Ok(1));
    assert_eq!(
        monitor.checkpoint(bus.controller(), &mut slots, no_write),
        Ok(1)
    );
    let previous = slots[0];
    monitor
        .change_session(
            Identity {
                media_session: Some(8),
                ..ID
            },
            Some(KEY + 1),
        )
        .unwrap();
    attempt(&mut monitor, &mut bus, 2050, 8, ReadResult::Unreadable);
    assert_eq!(save(&mut monitor, &bus, &mut slots), Ok(2));
    assert_eq!(slots[0], previous);
    for slot in slots {
        for key in [KEY, KEY + 1] {
            assert!(!slot.windows(8).any(|bytes| bytes == key.to_le_bytes()));
        }
    }
    let (snapshot, origin) = reboot(&slots).unwrap();
    assert_eq!(
        origin,
        Some(Origin {
            generation: 2,
            boot: ID.boot,
            attach: ID.attach,
            unfinished_peer: false,
        })
    );
    assert_eq!(snapshot.history.stamp.boot, NEXT.boot);
    assert_eq!(snapshot.history.stamp.host_utc_ms, None);
    assert_eq!(snapshot.history.stamp.media_session, None);
    assert_eq!(snapshot.history.trend, Trend::MultipleMediaFailures);
    assert_eq!(
        snapshot.lifetime,
        Usage {
            runtime_ms: 2050,
            starts: 1,
            steps: 0
        }
    );
    assert_eq!(snapshot.runtime_ms, 0);

    // Cold recovery retains the warning but has no current disk session.
    let (recovered, _) = Monitor::recover(0, NEXT, None, &slots).unwrap();
    let peer = Monitor::new(
        1,
        Identity {
            mechanism: NEXT.mechanism + 1,
            ..NEXT
        },
        None,
    );
    let mut output = mountweazle_drive_sim::health::export::Workspace::empty();
    let frozen = output
        .freeze(
            &cold(),
            [Some(&recovered), Some(&peer)],
            &mut Timeline::default(),
            Privacy::default(),
            LIMITS,
        )
        .unwrap();
    let (stats, media) = super::export::mounted(
        frozen,
        &mut mountweazle_core::diagnostic_fat::Workspace::empty(),
    );
    assert!(stats.contains("\t1\t0\t2050\r\n"));
    assert!(media.contains("A\t-\t-\t-\t2\t2\tmulti-disk\t-"));
    for key in [KEY, KEY + 1] {
        assert!(!media.contains(&key.to_string()));
    }

    let (mut new_monitor, _) = Monitor::recover(
        0,
        Identity {
            media_session: Some(7),
            ..NEXT
        },
        Some(KEY + 2),
        &slots,
    )
    .unwrap();
    let mut new_bus = started();
    assert_eq!(save(&mut new_monitor, &new_bus, &mut slots), Ok(3));
    tick(&mut new_bus, 2030, BOTH);
    assert_eq!(save(&mut new_monitor, &new_bus, &mut slots), Ok(4));
    let (third, _) = Monitor::recover(0, Identity { boot: 6, ..NEXT }, None, &slots).unwrap();
    let snapshot = report(&third, &cold(), &mut Timeline::default());
    assert_eq!(
        snapshot.lifetime,
        Usage {
            runtime_ms: 4080,
            starts: 2,
            steps: 0
        }
    );
    assert_eq!(snapshot.history.samples, 2);
}

#[test]
fn failed_save_preserves_volatile_results_and_cannot_invent_a_second_disk() {
    let (mut bus, mut monitor) = failed_once();
    let mut slots = BLANK;
    assert_eq!(save(&mut monitor, &bus, &mut slots), Ok(1));
    let lease = read(&mut bus, 2026, 7);
    assert!(monitor.begin(bus.controller(), lease));
    assert_eq!(
        monitor.checkpoint(bus.controller(), &mut slots, no_write),
        Err(Error::Busy)
    );
    assert!(monitor.complete(bus.controller(), lease, ReadResult::Success));
    assert_eq!(
        run(&mut bus, 2030, GOOD, BOTH, Command::Finish(lease)).1,
        Ok(None)
    );
    let result = monitor.checkpoint(bus.controller(), &mut slots, |step, slot| {
        assert_ne!(step, Step::Commit);
        if step == Step::Halfword(10) {
            slot[0] ^= 1;
        }
        true
    });
    assert_eq!(result, Err(Error::Readback));
    assert_eq!(
        report(&monitor, &bus, &mut Timeline::default())
            .history
            .samples,
        2
    );
    assert_eq!(reboot(&slots).unwrap().0.history.samples, 1);
    let mut resumed_bus = started();
    let (mut resumed, _) = Monitor::recover(
        0,
        Identity {
            media_session: Some(7),
            ..NEXT
        },
        Some(KEY + 1),
        &slots,
    )
    .unwrap();
    attempt(
        &mut resumed,
        &mut resumed_bus,
        2030,
        7,
        ReadResult::Unreadable,
    );
    assert_eq!(
        report(&resumed, &resumed_bus, &mut Timeline::default())
            .history
            .trend,
        Trend::Marginal
    );
    let result = resumed.checkpoint(resumed_bus.controller(), &mut slots, |step, slot| {
        if step == Step::Commit {
            slot[9] ^= 1;
        }
        true
    });
    assert_eq!(result, Err(Error::Readback));
    assert_eq!(reboot(&slots).unwrap_err(), Error::Corrupt);
    attempt(&mut resumed, &mut resumed_bus, 2040, 7, ReadResult::Success);
}

fn seal(slot: &mut Slot) {
    let crc = record::checksum(&slot[..66]);
    slot[66..70].copy_from_slice(&crc.to_le_bytes());
}

#[test]
fn malformed_records_conflicts_and_exhaustion_fail_before_modifying_either_slot() {
    let (bus, mut monitor) = failed_once();
    let mut slots = BLANK;
    assert_eq!(save(&mut monitor, &bus, &mut slots), Ok(1));
    let [record, erased] = slots;
    for (offset, value, error) in [
        (0, 0, Error::Unsupported),
        (4, 2, Error::Unsupported),
        (5, 2, Error::Corrupt),
        (5, 1, Error::Corrupt),
        (6, 0, Error::Corrupt),
        (10, 12, Error::WrongOwner),
        (18, 18, Error::WrongOwner),
        (46, 2, Error::Corrupt),
    ] {
        let mut bad = record;
        bad[offset] = value;
        seal(&mut bad);
        assert_eq!(reboot(&[bad, erased]).unwrap_err(), error);
        assert_eq!(reboot(&[record, bad]).unwrap_err(), error);
    }
    assert_eq!(reboot(&[record, record]).unwrap().0.history.samples, 1);
    assert_eq!(reboot(&[erased, record]).unwrap().0.history.samples, 1);
    let mut conflict = record;
    conflict[42] = 2;
    seal(&mut conflict);
    assert_eq!(reboot(&[record, conflict]).unwrap_err(), Error::Conflict);
    assert_eq!(
        Monitor::recover(0, ID, None, &slots).err(),
        Some(Error::Stale)
    );
    let mut wrong = Monitor::new(
        0,
        Identity {
            media_session: None,
            ..ID
        },
        None,
    );
    assert_eq!(
        wrong.checkpoint(bus.controller(), &mut slots, no_write),
        Err(Error::Stale)
    );
    assert_eq!(slots, [record, erased]);
    slots[0][6..10].fill(0xff);
    seal(&mut slots[0]);
    let before = slots;
    let (mut exhausted, _) = Monitor::recover(0, NEXT, None, &slots).unwrap();
    exhausted.reset_stats().unwrap();
    assert_eq!(
        exhausted.checkpoint(cold().controller(), &mut slots, no_write),
        Err(Error::Exhausted)
    );
    assert_eq!(slots, before);
}

#[test]
fn a_damaged_reset_never_silently_resurrects_the_previous_counts() {
    let (bus, mut monitor) = failed_once();
    let mut slots = BLANK;
    assert_eq!(save(&mut monitor, &bus, &mut slots), Ok(1));
    monitor.reset_stats().unwrap();
    assert_eq!(save(&mut monitor, &bus, &mut slots), Ok(2));
    for byte in 0..size_of::<Slot>() {
        for bit in 0..8 {
            let mut damaged = slots;
            damaged[1][byte] ^= 1 << bit;
            if byte < BODY {
                assert_eq!(reboot(&damaged).unwrap_err(), Error::Corrupt);
            } else {
                // A partial marker and a torn save are indistinguishable.
                let (snapshot, origin) = reboot(&damaged).unwrap();
                let source = origin.unwrap();
                assert!(source.unfinished_peer);
                assert_eq!(source.generation, 1);
                assert_eq!(snapshot.history.failures, 1);
            }
        }
    }
}

#[test]
fn mechanism_use_stays_with_the_instance_after_a_role_swap() {
    let mut bus = started();
    let mut first = Monitor::new(0, ID, None);
    let second_id = Identity {
        mechanism: 18,
        ..ID
    };
    let mut second = Monitor::new(1, second_id, None);
    let mut first_slots = BLANK;
    let mut second_slots = BLANK;
    assert_eq!(
        run(&mut bus, 2025, GOOD, BOTH, Command::Seek(0, 1)).1,
        Ok(None)
    );
    assert_eq!(tick(&mut bus, 2025, BOTH).step, 2);
    let mut away = BOTH;
    away[1].track_zero_n = 1;
    assert_eq!(tick(&mut bus, 2037, away).select, 0);
    assert_eq!(save(&mut first, &bus, &mut first_slots), Ok(1));
    assert_eq!(save(&mut second, &bus, &mut second_slots), Ok(1));
    let swapped = Identity {
        mechanism: 18,
        ..NEXT
    };
    assert_eq!(
        Monitor::recover(0, swapped, None, &first_slots).err(),
        Some(Error::WrongOwner)
    );
    let (new_a, _) = Monitor::recover(0, swapped, None, &second_slots).unwrap();
    let (new_b, _) = Monitor::recover(1, NEXT, None, &first_slots).unwrap();
    let new_bus = cold();
    let mut clock = Timeline::default();
    let role_a = report(&new_a, &new_bus, &mut clock);
    let role_b = report(&new_b, &new_bus, &mut clock);
    assert_eq!(
        role_a.lifetime,
        Usage {
            steps: 0,
            starts: 1,
            runtime_ms: 1024
        }
    );
    assert_eq!(
        role_b.lifetime,
        Usage {
            steps: 1,
            starts: 1,
            runtime_ms: 2037
        }
    );
    assert_eq!(role_b.home, Outcome::Skipped);
    assert_eq!(role_b.speed, Reading::Unavailable);
    let replacement = Identity {
        mechanism: 19,
        ..NEXT
    };
    let (new_unit, origin) = Monitor::recover(1, replacement, None, &BLANK).unwrap();
    assert_eq!(origin, None);
    assert_eq!(
        report(&new_unit, &new_bus, &mut clock).lifetime,
        Usage::default()
    );
}

#[test]
fn restored_counters_saturate_without_rolling_back_or_crossing_sessions() {
    let (bus, mut monitor) = failed_once();
    let mut slots = BLANK;
    save(&mut monitor, &bus, &mut slots).unwrap();
    slots[0][42..66].fill(0xff);
    seal(&mut slots[0]);
    let (mut recovered, _) = Monitor::recover(
        0,
        Identity {
            media_session: Some(7),
            ..NEXT
        },
        None,
        &slots,
    )
    .unwrap();
    let mut next_bus = started();
    attempt(
        &mut recovered,
        &mut next_bus,
        2025,
        7,
        ReadResult::Unreadable,
    );
    let snapshot = report(&recovered, &next_bus, &mut Timeline::default());
    assert_eq!(snapshot.history.samples, u32::MAX);
    assert_eq!(snapshot.history.failures, u32::MAX);
    assert_eq!(snapshot.history.session_samples, 1);
    assert_eq!(snapshot.lifetime.runtime_ms, u64::MAX);
    assert_eq!(snapshot.lifetime.starts, u32::MAX);
    assert_eq!(
        recovered.checkpoint(next_bus.controller(), &mut slots, no_write),
        Ok(1)
    );
}
