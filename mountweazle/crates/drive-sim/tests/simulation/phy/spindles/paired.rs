// SPDX-License-Identifier: MIT
//! Closed-loop Classic POST. The two simulated mechanisms stay on their
//! connectors when the INI swaps the logical roles.
use super::*;

const LARGE: Mechanism = Mechanism {
    rpm: 360,
    start_gap_ms: 2200,
    ..BENCH
};
const SMALL: Mechanism = Mechanism {
    cylinders: 40,
    step_ms: 9,
    settle_ms: 18,
    spin_ms: 650,
    start_gap_ms: 2300,
    ..BENCH
};

fn bind(first: usize, evidence: [Option<FixtureEvidence<'_>>; 2]) -> Result<Bus, Invalid> {
    let names = ["large", "small"];
    let mut ini = String::from("[system]\nschema_version=2\n");
    for (role, unit) in [("a", first), ("b", 1 - first)] {
        let name = names[unit];
        ini +=
            &format!("[drive_{role}]\nphysical_unit={unit}\ninstance_id={name}\nprofile={name}\n");
    }
    ini += "[profile.large]\nhead_settle_ms=12\n[profile.small]\nhead_settle_ms=18\n";
    Bus::recover(
        [&page(1, &ini), &[0xff; PAGE_BYTES]],
        &[("small", SMALL), ("large", LARGE)],
        [
            Some(Envelope { rpm: 360, ..LIMIT }),
            Some(Envelope {
                cylinders: 40,
                min_step_ms: 9,
                min_spin_ms: 650,
                ..LIMIT
            }),
        ],
        evidence,
        GOOD,
    )
}

const VERIFIED: [Option<FixtureEvidence<'static>>; 2] = [
    Some(FixtureEvidence {
        instance: "large",
        mechanism: LARGE,
    }),
    Some(FixtureEvidence {
        instance: "small",
        mechanism: SMALL,
    }),
];

// Start off track zero. A pulse changes the sensor only when the modeled
// mechanism has responded. Never copy the scheduler's estimated cylinder.
struct Head {
    track: u16,
    pending: Option<(u64, u16)>,
    latency_ms: u64,
    extent: u16,
    pulses: u32,
    start_ms: Option<u64>,
    returned_ms: Option<u64>,
}

impl Head {
    fn new(track: u16, latency_ms: u64) -> Self {
        Self {
            track,
            pending: None,
            latency_ms,
            extent: track,
            pulses: 0,
            start_ms: None,
            returned_ms: None,
        }
    }

    fn pins(&mut self, now: u64) -> Pins {
        if let Some((due, track)) = self.pending
            && now >= due
        {
            self.track = track;
            self.pending = None;
            self.extent = self.extent.max(track);
            if track == 0 && self.start_ms.is_some() {
                self.returned_ms = Some(now);
            }
        }
        Pins {
            track_zero_n: u8::from(self.track != 0),
            protected_n: 0,
            enable_n: 1,
        }
    }

    fn step(&mut self, now: u64, direction: u8, cylinders: u16) {
        assert!(self.pending.is_none(), "pulse before mechanical response");
        let next = match direction {
            1 => self.track.checked_sub(1).expect("stepped past TRACK 0"),
            2 => self.track + 1,
            _ => panic!("invalid direction"),
        };
        assert!(next < cylinders);
        self.pulses += 1;
        self.pending = Some((now + self.latency_ms, next));
    }
}

struct Pair {
    rig: Rig,
    heads: [Head; 2],
    order: [usize; 2],
}

impl Pair {
    fn new(first: usize) -> Self {
        Self {
            rig: Rig::with_bus(bind(first, VERIFIED).unwrap(), [360, 300]),
            heads: [Head::new(3, 4), Head::new(2, 9)],
            order: [first, 1 - first],
        }
    }

    fn turn(&mut self, now: u64, command: Command) -> Result<Option<Ticket>, Denied> {
        let pins = self.heads.each_mut().map(|head| head.pins(now));
        let previous = self.rig.job.motors;
        let result = self.rig.respond(now, command, None, pins);
        let job = self.rig.job;
        assert!(!self.rig.bus.controller().write_gate());
        assert_eq!(job.transfer, 0);
        assert!(job.select <= 2);
        let rising = job.motors & !previous;
        assert!(rising.count_ones() <= 1);
        if rising != 0 {
            let unit = rising.trailing_zeros() as usize;
            assert_eq!(job.select, rising);
            assert_eq!(self.heads[unit].track, 0);
            assert!(self.heads[unit].start_ms.replace(now).is_none());
        }
        if job.step != 0 {
            let unit = job.select.trailing_zeros() as usize;
            self.heads[unit].step(now, job.step, [80, 40][unit]);
        }
        result
    }

    fn finish(&mut self) -> u64 {
        for now in self.rig.last.map_or(0, |last| last + 1)..6000 {
            self.turn(now, Command::Tick).unwrap();
            if !self.rig.bus.controller().post_pending() {
                assert_eq!(self.rig.job.select, 0);
                return now;
            }
        }
        panic!("POST did not terminate");
    }

    fn motion(&self, role: usize) -> Motion {
        self.rig.bus.controller().motion(role).unwrap()
    }
}

#[test]
fn role_swap_preserves_mechanics_and_first_motor_exclusion() {
    for first in [0, 1] {
        let mut pair = Pair::new(first);
        let end = pair.finish();
        let starts = pair.heads.each_ref().map(|head| head.start_ms.unwrap());
        assert_eq!(starts[first], [12, 18][first]);
        assert_eq!(starts[1 - first] - starts[first], [2200, 2300][first]);
        for (role, unit) in pair.order.into_iter().enumerate() {
            let profile = pair.rig.bus.profiles()[role].unwrap();
            assert_eq!(profile.unit(), unit);
            assert!(profile.tested());
            assert!(!profile.write_capable());
            let head = &pair.heads[unit];
            let status = pair.motion(role);
            assert_eq!(head.track, 0);
            assert_eq!(head.extent, [48, 32][unit]);
            assert_eq!(head.pulses, [99, 66][unit]);
            assert_eq!(status.steps, head.pulses);
            assert_eq!(status.home, Outcome::Pass);
            assert_eq!(status.rotation, Outcome::Pass);
            assert_eq!(status.spin_up_ms, Some([80, 100][unit]));
            let period = status.period_ms.unwrap();
            assert!(if unit == 0 {
                matches!(period, 166 | 167)
            } else {
                period == 200
            });
            assert!(
                head.returned_ms.unwrap() + period
                    <= if role == 0 { starts[1 - first] } else { end }
            );
        }
        assert_eq!(end, [3912, 3732][first]);
    }
}

impl Pair {
    fn first_outward(&mut self) -> u64 {
        for now in 0..1500 {
            self.turn(now, Command::Tick).unwrap();
            if self.rig.job.step == 2 {
                assert_eq!(self.rig.job.select, 1 << self.order[0]);
                return now;
            }
        }
        panic!("missing first outward pulse");
    }

    fn check_peer(&self) {
        let [first, peer] = self.order;
        assert_eq!(self.motion(1).home, Outcome::Pass);
        assert_eq!(self.motion(1).rotation, Outcome::Pass);
        assert_eq!(self.heads[peer].pulses, [99, 66][peer]);
        assert!(
            self.heads[peer].start_ms.unwrap()
                >= self.heads[first].start_ms.unwrap() + [2200, 2300][first]
        );
    }
}

#[test]
fn track_zero_release_at_the_step_deadline_or_one_ms_late() {
    for first in [0, 1] {
        for delay in [0, 1] {
            let mut pair = Pair::new(first);
            let pulse = pair.first_outward();
            let due = pulse + [6, 9][first];
            pair.heads[first].pending.as_mut().unwrap().0 = due + delay;
            for now in pulse + 1..=due {
                pair.turn(now, Command::Tick).unwrap();
                if now < due {
                    assert_eq!(pair.rig.job.step, 0);
                    assert_eq!(pair.motion(0).fault, None);
                }
            }
            if delay == 1 {
                assert_eq!(pair.motion(0).fault, Some(Fault::Sensor));
                assert_eq!(pair.motion(0).motor, Motor::Off);
                assert_eq!(pair.rig.job.motors, 0);
            }
            pair.finish();
            assert_eq!(
                pair.motion(0).home,
                if delay == 0 {
                    Outcome::Pass
                } else {
                    Outcome::Fail
                }
            );
            assert_eq!(
                pair.heads[first].pulses,
                if delay == 0 {
                    [99, 66][first]
                } else {
                    [4, 3][first]
                }
            );
            pair.check_peer();
        }
    }
}

#[test]
fn missing_or_wrong_index_stays_with_the_physical_spindle() {
    for first in [0, 1] {
        for (speed, expected) in [
            (0, Outcome::Unavailable),
            ([300, 360][first], Outcome::Warning),
        ] {
            let mut pair = Pair::new(first);
            pair.rig.rpm[first] = speed;
            pair.finish();
            assert_eq!(pair.motion(0).rotation, expected);
            assert_eq!(pair.motion(0).home, Outcome::Pass);
            assert_eq!(pair.motion(0).period_ms.is_none(), speed == 0);
            pair.check_peer();
        }
    }
}

#[test]
fn competing_start_then_cancel_or_reset_during_travel() {
    for first in [0, 1] {
        for command in [Command::Stop(0), Command::Reset] {
            let mut pair = Pair::new(first);
            let pulse = pair.first_outward();
            assert_eq!(pair.turn(pulse + 1, Command::Motor(1)), Err(Denied::Busy));
            let reset = matches!(command, Command::Reset);
            pair.turn(pulse + 2, command).unwrap();
            assert_eq!(pair.rig.job.motors, 0);
            assert_eq!(pair.motion(0).cylinder, None);
            if reset {
                for now in pulse + 3..6000 {
                    pair.turn(now, Command::Tick).unwrap();
                    assert_eq!(pair.rig.job, OFF);
                }
                assert_eq!(pair.heads[1 - first].start_ms, None);
            } else {
                pair.finish();
                pair.check_peer();
            }
            assert_eq!(pair.heads[first].pulses, [4, 3][first]);
        }
    }
}

#[test]
fn fixture_credit_is_connector_specific_in_both_orders() {
    for first in [0, 1] {
        for stale in [0, 1] {
            let mut evidence = VERIFIED;
            evidence[stale] = VERIFIED[1 - stale];
            let bus = bind(first, evidence).unwrap();
            for profile in bus.profiles().iter().flatten() {
                assert_eq!(profile.tested(), profile.unit() != stale);
                assert!(!profile.write_capable());
            }
        }
    }
}

#[test]
fn absent_media_skips_the_last_index_wait_without_skipping_mechanics() {
    for first in [0, 1] {
        let second = 1 - first;
        let [empty, missing] = [None, Some(7)].map(|generation| {
            let mut pair = Pair::new(first);
            pair.rig.generation[second] = generation;
            pair.rig.rpm[second] = 0;
            let end = pair.finish();
            assert_eq!(pair.motion(0).rotation, Outcome::Pass);
            assert_eq!(pair.motion(1).home, Outcome::Pass);
            assert_eq!(pair.motion(1).rotation, Outcome::Unavailable);
            assert_eq!(pair.motion(1).period_ms, None);
            assert_eq!(pair.heads[second].pulses, [99, 66][second]);
            (pair.heads[second].returned_ms.unwrap(), end)
        });
        assert_eq!(empty.0, missing.0);
        // An empty drive exits on the next 1 ms tick after entering INDEX.
        let timeout = [LARGE, SMALL][second].index_timeout_ms;
        assert_eq!(missing.1 - empty.1, u64::from(timeout) - 1);
    }
}
