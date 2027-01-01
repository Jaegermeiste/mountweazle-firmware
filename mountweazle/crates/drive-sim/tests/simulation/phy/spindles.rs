// SPDX-License-Identifier: MIT
use super::*;

const FAST: Mechanism = Mechanism {
    rpm: 360,
    ..MECHANISM
};

fn mixed(limits: [Envelope; 2]) -> Result<Bus, Invalid> {
    let ini = PAIR.replace(
        "instance_id=second\nprofile=lab",
        "instance_id=second\nprofile=fast",
    ) + "[profile.fast]\nhead_settle_ms=12\n";
    Bus::recover(
        [&page(1, &ini), &[0xff; PAGE_BYTES]],
        &[("lab", MECHANISM), ("fast", FAST)],
        limits.map(Some),
        [
            Some(FixtureEvidence {
                instance: "second",
                mechanism: FAST,
            }),
            Some(EVIDENCE),
        ],
        GOOD,
    )
}

// Connector order, independent of the profile catalog. Zero models missing INDEX.
// Round absolute revolution times up to the next millisecond, never the period.
struct Rig {
    bus: Bus,
    rpm: [u64; 2],
    generation: [Option<u64>; 2],
    first: [Option<u64>; 2],
    last: Option<u64>,
    job: Job,
}

impl Rig {
    fn new(rpm: [u64; 2]) -> Self {
        Self::with_bus(mixed([Envelope { rpm: 360, ..LIMIT }, LIMIT]).unwrap(), rpm)
    }

    fn with_bus(bus: Bus, rpm: [u64; 2]) -> Self {
        Self {
            bus,
            rpm,
            generation: [SIGNAL.generation; 2],
            first: [None; 2],
            last: None,
            job: OFF,
        }
    }

    fn turn(
        &mut self,
        now: u64,
        command: Command,
        sample: Option<WriteSample>,
    ) -> Result<Option<Ticket>, Denied> {
        self.respond(now, command, sample, BOTH)
    }

    fn respond(
        &mut self,
        now: u64,
        command: Command,
        sample: Option<WriteSample>,
        pins: [Pins; 2],
    ) -> Result<Option<Ticket>, Denied> {
        assert!(self.last.is_none_or(|last| last <= now));
        let units = std::array::from_fn(|unit| {
            let speed = self.rpm[unit];
            let index_edge = self.last != Some(now)
                && self.first[unit]
                    .and_then(|first| now.checked_sub(first))
                    .is_some_and(|elapsed| (elapsed % 60000) * speed % 60000 < speed);
            Some((
                pins[unit],
                Signals {
                    index_edge,
                    generation: self.generation[unit],
                    write_sample: sample,
                    ..SIGNAL
                },
            ))
        });
        let mut output = None;
        let result = self.bus.turn(now, GOOD, units, command, &mut |job| {
            #[cfg(mw_phy_abi)]
            assert_eq!(dispatch(job, pins), job);
            output = Some(job);
            true
        });
        self.job = output.unwrap();
        for (unit, offset) in [80, 100].into_iter().enumerate() {
            if self.job.motors & (1 << unit) == 0 {
                self.first[unit] = None;
            } else {
                self.first[unit].get_or_insert(now + offset);
            }
        }
        self.last = Some(now);
        result
    }

    // Each millisecond is a real foreground turn in this synthetic schedule.
    // A direct turn after a gap deliberately skips any intervening edges.
    fn through(&mut self, end: u64) -> Job {
        for now in self.last.map_or(0, |last| last + 1)..=end {
            assert_eq!(self.turn(now, Command::Tick, None), Ok(None));
        }
        self.job
    }
}

fn begin(role: usize, access: Access) -> Command {
    Command::Begin {
        role,
        access,
        generation: 7,
        duration_ms: 1000,
    }
}

#[test]
fn independent_phases_follow_physical_motors_across_selection_and_idle() {
    assert!(mixed([LIMIT, Envelope { rpm: 360, ..LIMIT }]).is_err());
    let mut rig = Rig::new([360, 300]);
    assert_eq!(
        rig.through(899),
        Job {
            select: 2,
            motors: 2,
            ..OFF
        }
    );
    assert_eq!(rig.through(900).select, 0);
    assert_eq!(
        rig.through(901),
        Job {
            select: 1,
            motors: 3,
            ..OFF
        }
    );
    assert_eq!(rig.first, [Some(981), Some(100)]);
    assert_eq!(rig.through(1647).select, 1);
    assert_eq!(rig.through(1648).select, 0);
    for (role, spin, period) in [(0, 100, 200), (1, 80, 167)] {
        let state = rig.bus.controller().motion(role).unwrap();
        assert_eq!(state.rotation, Outcome::Pass);
        assert_eq!(state.spin_up_ms, Some(spin));
        assert_eq!(state.period_ms, Some(period));
    }
    let ticket = rig
        .turn(1648, begin(1, Access::Read), None)
        .unwrap()
        .unwrap();
    for (now, period) in [
        (1815, None),
        (1981, Some(166)),
        (2148, Some(167)),
        (2315, Some(167)),
    ] {
        rig.through(now);
        assert_eq!(rig.bus.controller().motion(1).unwrap().period_ms, period);
    }
    assert_eq!(
        rig.bus
            .controller()
            .motion(1)
            .unwrap()
            .read(Attribute::IndexJitterUs),
        Reading::Derived(1000)
    );
    assert_eq!(rig.turn(2315, Command::Finish(ticket), None), Ok(None));
    assert_eq!(rig.through(2899).motors, 3);
    assert_eq!(rig.through(2900).motors, 1);
    assert_eq!(rig.first, [Some(981), None]);
    assert_eq!(rig.bus.controller().motion(0).unwrap().runtime_ms, 2900);
}

#[test]
fn missing_index_and_wrong_speed_are_distinct_and_do_not_block_the_peer() {
    for (speed, expected) in [(0, Outcome::Unavailable), (360, Outcome::Warning)] {
        let mut rig = Rig::new([360, speed]);
        rig.through(2025);
        assert_eq!(rig.bus.controller().motion(0).unwrap().rotation, expected);
        assert_eq!(
            rig.bus.controller().motion(1).unwrap().rotation,
            Outcome::Pass
        );
        assert_eq!(rig.turn(2025, begin(0, WRITE), None), Err(Denied::Unsafe));
        assert_eq!(rig.job.transfer, 0);
    }
}

#[test]
fn cancellation_drops_phase_and_does_not_replay_missed_edges() {
    let mut rig = Rig::new([360, 300]);
    rig.through(101);
    assert_eq!(rig.turn(102, Command::Stop(0), None), Ok(None));
    assert_eq!(rig.first, [None, None]);
    assert_eq!(rig.turn(599, Command::Tick, None), Ok(None));
    assert_eq!(rig.job, Job { select: 1, ..OFF });
    assert_eq!(rig.turn(600, Command::Tick, None), Ok(None));
    assert_eq!(rig.first, [Some(680), None]);
    assert_eq!(rig.turn(1100, Command::Safety, None), Ok(None));
    assert_eq!(rig.bus.controller().motion(1).unwrap().spin_up_ms, None);
}

#[test]
fn contradicted_sample_stays_revoked_on_the_correct_connector() {
    // Both ready at 2025. Connector 1 now produces a faster edge train.
    let mut rig = Rig {
        generation: [SIGNAL.generation; 2],
        bus: started(),
        rpm: [300, 360],
        first: [Some(2200), Some(2100)],
        last: None,
        job: OFF,
    };
    let sample = Some(SAMPLE);
    rig.turn(2025, begin(0, WRITE), sample).unwrap().unwrap();
    assert_eq!(rig.job.select, 2);
    assert_eq!(rig.turn(2100, Command::Safety, sample), Ok(None));
    assert_ne!(rig.job.transfer, 0);
    assert_eq!(rig.turn(2267, Command::Safety, sample), Ok(None));
    assert_eq!(rig.job.transfer, 0);
    let read = rig
        .turn(2267, begin(0, Access::Read), sample)
        .unwrap()
        .unwrap();
    assert_eq!(rig.turn(2434, Command::Finish(read), sample), Ok(None));
    assert_eq!(rig.turn(2434, begin(0, WRITE), sample), Err(Denied::Unsafe));
    assert_eq!(rig.job.transfer, 0);
    rig.turn(2434, begin(1, WRITE), sample).unwrap().unwrap();
    assert_eq!(rig.job.select, 1);
    assert_ne!(rig.job.transfer, 0);
}

#[path = "spindles/health.rs"]
mod health;

#[path = "spindles/paired.rs"]
mod paired;
