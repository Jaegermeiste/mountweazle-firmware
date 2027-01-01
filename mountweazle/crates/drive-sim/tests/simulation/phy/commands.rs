// SPDX-License-Identifier: MIT
#[cfg(mw_phy_abi)]
use super::{CLEAR, dispatch};
#[path = "commands/fixture.rs"]
mod fixture;

#[test]
fn matrix_on_both_luns() {
    for (ufi, count) in [(false, 42), (true, 38)] {
        assert_eq!(
            fixture::matrix(ufi, &mut |job| {
                #[cfg(mw_phy_abi)]
                assert_eq!(dispatch(job, [CLEAR; 2]), job);
                job.select <= 2
            }),
            count
        );
    }
}

use super::{CONFIG, EVIDENCE, GOOD, LIMIT, MECHANISM, PAIR, boot, page};
use core::task::Poll;
use fixture::{engine, frame};
use mountweazle_core::{
    bot::{Command as Cdb, HostTransfer},
    scsi::{BLOCK, Medium, Sense},
};
use mountweazle_drive_sim::{
    bridge::{Engine, Input, Key, Progress},
    controller::{Denied, Motor},
    media::{Block, Media, Slot, Work},
    phy::{Bus, Frame},
    profile::FixtureEvidence,
};

const READY: Cdb<'static> = Cdb {
    tag: [0; 4],
    lun: 0,
    cdb: &[0; 6],
    transfer: HostTransfer::None,
};
const WRITE: Cdb<'static> = Cdb {
    cdb: &[0x2a, 0, 0, 0, 0, 2, 0, 0, 1, 0],
    transfer: HostTransfer::Out(512),
    ..READY
};
const READ: Cdb<'static> = Cdb {
    cdb: &[0x28, 0, 0, 0, 0, 2, 0, 0, 1, 0],
    transfer: HostTransfer::In(512),
    ..READY
};
const STOP: Cdb<'static> = Cdb {
    cdb: &[0x1b, 0, 0, 0, 0, 0],
    ..READY
};
const START: Cdb<'static> = Cdb {
    cdb: &[0x1b, 0, 0, 0, 1, 0],
    ..READY
};

fn run<M: Media>(drive: &mut Engine<M>, sample: Frame, input: Input<'_>) -> Progress {
    drive
        .turn(sample, input, &mut |job| {
            #[cfg(mw_phy_abi)]
            assert_eq!(dispatch(job, sample.units.map(|unit| unit.unwrap().0)), job);
            job.select <= 2
        })
        .unwrap()
}
fn boot_pair<M: Media>(drive: &mut Engine<M>) {
    for now in (0..=2500).step_by(5) {
        run(drive, frame(now), Input::Idle);
    }
    assert!(!drive.controller().post_pending());
}
fn start<M: Media>(drive: &mut Engine<M>, now: u64, command: &Cdb<'_>) -> Key {
    let Progress::Pending(key) = run(drive, frame(now), Input::Submit(command, &mut [])) else {
        panic!("expected pending command")
    };
    key
}
fn fail(sense: Sense) -> Progress {
    Progress::Failed(sense, 0)
}

#[test]
fn readiness_follows_live_owner_and_insertions() {
    let mut slots = [Slot::EMPTY; 2];
    let mut drive = engine(false, &mut slots, &mut []);
    assert_eq!(
        run(&mut drive, frame(0), Input::Submit(&READY, &mut [])),
        fail(Sense::ABORTED)
    );
    boot_pair(&mut drive);
    for change in 0..8 {
        let mut sample = frame(2501);
        let (pins, signals) = sample.units[1].as_mut().unwrap();
        match change {
            0 => pins.protected_n = 0,
            1 => pins.enable_n = 1,
            2 => signals.policy_allows = false,
            3 => signals.writable_media = false,
            4 => signals.preservation = true,
            5 => sample.checks.journal = super::Outcome::Fail,
            6 => signals.owner_confirmed = false,
            _ => signals.fault = true,
        }
        assert_eq!(
            run(&mut drive, sample, Input::Submit(&WRITE, &mut [])),
            fail(if change < 6 {
                Sense::PROTECTED
            } else {
                Sense::ABORTED
            })
        );
    }
    let mut drive = engine(true, &mut slots, &mut []);
    boot_pair(&mut drive);
    let mut absent = frame(2502);
    absent.units[1].as_mut().unwrap().1.generation = None;
    assert_eq!(
        run(
            &mut drive,
            absent,
            Input::Submit(
                &Cdb {
                    cdb: &[0; 12],
                    ..READY
                },
                &mut []
            )
        ),
        fail(Sense::NoMedium)
    );
    let mut reply = [0; 18];
    for (lun, sense) in [
        (1, Sense::NoSense),
        (0, Sense::NoMedium),
        (0, Sense::NoSense),
    ] {
        let request = Cdb {
            lun,
            cdb: &[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0],
            transfer: HostTransfer::In(18),
            ..READY
        };
        assert_eq!(
            run(&mut drive, absent, Input::Submit(&request, &mut reply)),
            Progress::Complete(18)
        );
        assert_eq!(reply, sense.fixed());
    }
    let stop = Cdb {
        cdb: &[0x1b, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        ..READY
    };
    let Progress::Pending(key) = run(&mut drive, absent, Input::Submit(&stop, &mut [])) else {
        panic!()
    };
    assert_eq!(
        run(&mut drive, absent, Input::Poll(key, &mut [0; BLOCK])),
        Progress::Complete(0)
    );
}

#[test]
fn reset_cancel_stale_callback_and_interrupted_write() {
    for change in 0..8 {
        let mut slots = [Slot::EMPTY; 2];
        let mut drive = engine(false, &mut slots, &mut []);
        boot_pair(&mut drive);
        let old = start(&mut drive, 2501, &WRITE);
        run(&mut drive, frame(2502), Input::Reset);
        run(&mut drive, frame(2503), Input::Reset);
        let mut block = [9; BLOCK];
        assert_eq!(
            drive.turn(frame(2504), Input::Cancel(old), &mut |_| true),
            Err(Denied::Unavailable)
        );
        let key = start(&mut drive, 2505, &WRITE);
        for input in [
            Input::Cancel(old),
            Input::Poll(old, &mut block),
            Input::Submit(&READ, &mut []),
        ] {
            assert_eq!(
                drive.turn(frame(2506), input, &mut |_| true),
                Err(Denied::Busy)
            );
        }
        let mut now = 2507;
        while !drive.controller().write_gate() {
            assert!(now < 4000);
            assert_eq!(
                run(&mut drive, frame(now), Input::Poll(key, &mut block)),
                Progress::Pending(key)
            );
            now += 5;
        }
        let mut sample = frame(now);
        let (pins, signal) = sample.units[1].as_mut().unwrap();
        match change {
            0 => pins.protected_n = 0,
            1 => signal.generation = None,
            2 => signal.owner_confirmed = false,
            3 => signal.fault = true,
            4 => sample.now_ms += 60_000,
            5 => sample.now_ms += 500,
            6 => {
                assert_eq!(
                    run(&mut drive, sample, Input::Cancel(key)),
                    fail(Sense::ABORTED)
                );
            }
            _ => {
                assert_eq!(
                    drive.turn(sample, Input::Poll(key, &mut block), &mut |_| false),
                    Err(Denied::Unsafe)
                );
                assert_eq!(
                    drive.turn(sample, Input::Idle, &mut |_| true),
                    Err(Denied::Unsafe)
                );
            }
        }
        if change < 6 {
            assert_eq!(
                run(&mut drive, sample, Input::Poll(key, &mut block)),
                fail(if change == 1 {
                    Sense::NoMedium
                } else {
                    Sense::ABORTED
                })
            );
        }
        assert!(!drive.controller().write_gate());
    }
}

// Backpressure and replacement are independent of the controller's sensors.
struct Delayed {
    wait: bool,
    token: u64,
}
impl Media for Delayed {
    fn medium(&self) -> Medium {
        Medium::Synthetic720
    }
    fn generation(&self) -> u64 {
        self.token
    }
    fn reserve(&self, _: u32, _: u32) -> Result<(), Sense> {
        Ok(())
    }
    fn poll(&mut self, _: Work, block: &mut Block) -> Poll<Result<(), Sense>> {
        if self.wait {
            self.wait = false;
            Poll::Pending
        } else {
            self.token += 1;
            block.fill(42);
            Poll::Ready(Ok(()))
        }
    }
    fn abort(&mut self) {
        self.wait = true;
    }
}

#[test]
fn one_drive_backpressure_and_backend_replacement() {
    let config = CONFIG.replace("profile=lab", "profile=lab\npost_seek=Minimal");
    let bus = boot([&page(1, &config), &[0xff; super::PAGE_BYTES]]).unwrap();
    let mut drive = Engine::new(
        bus,
        [
            None,
            Some(Delayed {
                wait: true,
                token: 7,
            }),
        ],
    )
    .unwrap();
    boot_pair(&mut drive);
    let request = Cdb {
        cdb: &[0x28, 0, 0, 0, 0, 0, 0, 0, 2, 0],
        transfer: HostTransfer::In(1024),
        ..READY
    };
    let key = start(&mut drive, 2501, &request);
    let mut block = [0; BLOCK];
    let mut pending = 0;
    for now in 2502..3500 {
        match run(&mut drive, frame(now), Input::Poll(key, &mut block)) {
            Progress::Pending(_) => {
                pending += 1;
                assert_eq!(block, [0; BLOCK]);
            }
            Progress::Sector(_, 512) => {
                assert_eq!(block, [42; BLOCK]);
                assert!(pending >= 2);
            }
            result => {
                assert_eq!(result, Progress::Failed(Sense::NoMedium, 512));
                return;
            }
        }
    }
    panic!("replacement not detected");
}

#[test]
fn unqualified_profile_never_gains_permission() {
    for writable in [false, true] {
        let spec = super::Mechanism {
            writable,
            ..MECHANISM
        };
        let mut evidence = Some(FixtureEvidence {
            mechanism: spec,
            ..EVIDENCE
        });
        if writable {
            evidence = None;
        }
        let bus = Bus::recover(
            [&page(1, PAIR), &[0xff; super::PAGE_BYTES]],
            &[("lab", spec)],
            [Some(LIMIT); 2],
            [
                Some(FixtureEvidence {
                    instance: "second",
                    mechanism: spec,
                }),
                evidence,
            ],
            GOOD,
        )
        .unwrap();
        let mut drive =
            Engine::new(bus, [8, 7].map(|token| Some(Delayed { wait: true, token }))).unwrap();
        boot_pair(&mut drive);
        assert_eq!(
            run(&mut drive, frame(2510), Input::Submit(&WRITE, &mut [])),
            fail(Sense::PROTECTED)
        );
        if writable {
            assert_eq!(
                run(&mut drive, frame(2520), Input::Submit(&READY, &mut [])),
                fail(Sense::ABORTED)
            );
        }
    }
}

#[test]
fn motor_seek_and_multisector_handshake() {
    let mut slots = [Slot::EMPTY; 2];
    let mut drive = engine(false, &mut slots, &mut []);
    boot_pair(&mut drive);
    let mut now = 2501;
    let mut track = 0;
    let mut block = [0; BLOCK];
    for command in [
        STOP,
        START,
        Cdb {
            cdb: &[0x2b, 0, 0, 0, 0, 36, 0, 0, 0, 0],
            ..READY
        },
        Cdb {
            cdb: &[1, 0, 0, 0, 0, 0],
            ..READY
        },
        Cdb {
            cdb: &[0x2a, 0, 0, 0, 0, 2, 0, 0, 2, 0],
            transfer: HostTransfer::Out(1024),
            ..READY
        },
        Cdb {
            cdb: &[0x2f, 0, 0, 0, 0, 2, 0, 0, 2, 0],
            ..READY
        },
        Cdb {
            cdb: &[0x28, 0, 0, 0, 0, 2, 0, 0, 2, 0],
            transfer: HostTransfer::In(1024),
            ..READY
        },
    ] {
        let opcode = command.cdb[0];
        let mut first = frame(now);
        first.units[1].as_mut().unwrap().0.track_zero_n = track;
        let Progress::Pending(key) = run(&mut drive, first, Input::Submit(&command, &mut []))
        else {
            panic!()
        };
        let deadline = now + 3000;
        if opcode == 0x2a {
            block.fill(0x11);
        }
        loop {
            now += 5;
            assert!(now < deadline);
            let mut sample = frame(now);
            sample.units[1].as_mut().unwrap().0.track_zero_n = track;
            let result = drive
                .turn(sample, Input::Poll(key, &mut block), &mut |job| {
                    if job.step != 0 {
                        assert_eq!(job.select, 2);
                        track = u8::from(job.step == 2);
                    }
                    true
                })
                .unwrap();
            match result {
                Progress::Pending(_) => continue,
                Progress::Sector(_, 512) => {
                    if opcode == 0x28 {
                        assert_eq!(block, [0x11; BLOCK]);
                    }
                    block.fill(0x22);
                }
                result => {
                    assert_eq!(
                        result,
                        Progress::Complete(if matches!(opcode, 0x28 | 0x2a) {
                            1024
                        } else {
                            0
                        })
                    );
                    if opcode == 0x28 {
                        assert_eq!(block, [0x22; BLOCK]);
                    }
                    if opcode == 0x2b {
                        assert_eq!(track, 1);
                    }
                    if opcode == 0x1b {
                        assert_eq!(
                            drive.controller().motion(0).unwrap().motor,
                            if command.cdb[4] == 1 {
                                Motor::Ready
                            } else {
                                Motor::Off
                            }
                        );
                    }
                    break;
                }
            }
        }
    }
}

#[test]
fn whole_disk_format_reauthorizes_each_head() {
    let mut slots = [Slot::EMPTY; 1];
    let mut drive = engine(false, &mut slots, &mut []);
    boot_pair(&mut drive);
    let request = Cdb {
        cdb: &[4, 0x17, 0, 0, 1, 0, 0, 0, 12, 0, 0, 0],
        transfer: HostTransfer::Out(12),
        ..READY
    };
    let Progress::Pending(key) = run(
        &mut drive,
        frame(2501),
        Input::Submit(&request, &mut [0, 0xa0, 0, 8, 0, 0, 11, 64, 0, 0, 2, 0]),
    ) else {
        panic!()
    };
    let mut tracks = 0;
    let mut cylinder = 0;
    let mut waiting = true;
    for now in (2502..50000).step_by(5) {
        let mut sample = frame(now);
        let (pins, signal) = sample.units[1].as_mut().unwrap();
        pins.track_zero_n = u8::from(cylinder != 0);
        let target = &mut signal.write_sample.as_mut().unwrap().target;
        target.head = (tracks % 2) as u8;
        if now == 2507 {
            target.head = 1;
        }
        target.cylinder = cylinder;
        if waiting {
            signal.write_sample = None;
            waiting = false;
        }
        let was_writing = drive.controller().write_gate();
        let result = drive
            .turn(sample, Input::Poll(key, &mut [0; BLOCK]), &mut |job| {
                if job.step == 2 {
                    cylinder += 1;
                }
                true
            })
            .unwrap();
        if was_writing {
            tracks += 1;
        }
        if result != Progress::Pending(key) {
            assert_eq!(result, Progress::Complete(12));
            assert_eq!((tracks, cylinder), (160, 79));
            return;
        }
    }
    panic!("format stalled");
}

#[test]
fn lost_handoff_and_denied_lease_never_start_media_io() {
    let mut slots = [Slot::EMPTY; 1];
    let mut drive = engine(false, &mut slots, &mut []);
    boot_pair(&mut drive);
    let key = start(&mut drive, 2501, &WRITE);
    let mut sample = frame(2502);
    sample.units[1].as_mut().unwrap().0.protected_n = 0;
    assert_eq!(
        run(&mut drive, sample, Input::Poll(key, &mut [1; BLOCK])),
        fail(Sense::ABORTED)
    );
    let key = start(&mut drive, 2503, &READ);
    assert_eq!(
        drive.turn(frame(2504), Input::Poll(key, &mut [0; BLOCK]), &mut |_| {
            false
        }),
        Err(Denied::Unsafe)
    );
    assert!(!drive.controller().write_gate());
}

#[test]
fn lost_position_requires_homing_before_data_but_not_spinup() {
    let mut drive = engine(false, &mut [], &mut []);
    boot_pair(&mut drive);
    let mut lost = frame(2501);
    lost.units[1].as_mut().unwrap().1.owner_confirmed = false;
    run(&mut drive, lost, Input::Idle);
    assert_eq!(drive.controller().motion(0).unwrap().cylinder, None);
    let key = start(&mut drive, 2502, &START);
    for now in 2503..3200 {
        if run(&mut drive, frame(now), Input::Poll(key, &mut [0; BLOCK])) == Progress::Complete(0) {
            break;
        }
    }
    assert_eq!(drive.controller().motion(0).unwrap().cylinder, None);
    let key = start(&mut drive, 3200, &READ);
    for now in 3201..3600 {
        let status = run(&mut drive, frame(now), Input::Poll(key, &mut [0; BLOCK]));
        if status == Progress::Complete(BLOCK) {
            assert_eq!(drive.controller().motion(0).unwrap().cylinder, Some(0));
            return;
        }
        assert_eq!(status, Progress::Pending(key));
    }
    panic!("rehome failed");
}

#[test]
fn reserve_and_authorize_before_write_and_report_only_completed_sectors() {
    let mut slots = [Slot::EMPTY; 2];
    let mut drive = engine(false, &mut slots, &mut []);
    boot_pair(&mut drive);
    let mut block = [0x33; BLOCK];
    assert_eq!(
        run(&mut drive, frame(2500), Input::Submit(&WRITE, &mut block)),
        fail(Sense::ABORTED)
    );
    let short = Cdb {
        transfer: HostTransfer::Out(512),
        cdb: &[0x2a, 0, 0, 0, 0, 2, 0, 0, 2, 0],
        ..READY
    };
    assert_eq!(
        run(&mut drive, frame(2501), Input::Submit(&short, &mut [])),
        fail(Sense::ABORTED)
    );
    let too_many = Cdb {
        transfer: HostTransfer::Out(1536),
        cdb: &[0x2a, 0, 0, 0, 0, 2, 0, 0, 3, 0],
        ..READY
    };
    assert_eq!(
        run(&mut drive, frame(2502), Input::Submit(&too_many, &mut [])),
        fail(Sense::WRITE_ERROR)
    );
    let request = Cdb {
        transfer: HostTransfer::Out(1024),
        ..short
    };
    let key = start(&mut drive, 2503, &request);
    for (now, want) in [
        (2504, Progress::Pending(key)),
        (2505, Progress::Sector(key, 512)),
        (2506, Progress::Pending(key)),
    ] {
        assert_eq!(
            run(&mut drive, frame(now), Input::Poll(key, &mut block)),
            want
        );
    }
    let mut inhibit = frame(2507);
    inhibit.units[1].as_mut().unwrap().0.protected_n = 0;
    assert_eq!(
        run(&mut drive, inhibit, Input::Poll(key, &mut block)),
        Progress::Failed(Sense::ABORTED, 512)
    );
    let read = Cdb {
        transfer: HostTransfer::In(1024),
        cdb: &[0x28, 0, 0, 0, 0, 2, 0, 0, 2, 0],
        ..READY
    };
    let key = start(&mut drive, 2508, &read);
    for now in 2509..3500 {
        match run(&mut drive, frame(now), Input::Poll(key, &mut block)) {
            Progress::Pending(_) => (),
            Progress::Sector(_, 512) => assert_eq!(block, [0x33; BLOCK]),
            Progress::Complete(1024) => {
                let mut original = [0; BLOCK];
                Medium::Synthetic1440
                    .synthetic_sector(3, &mut original)
                    .unwrap();
                assert_eq!(block, original);
                return;
            }
            result => panic!("unexpected transfer {result:?}"),
        }
    }
    panic!("missing readback");
}

#[test]
fn zero_distance_seek_still_checks_track_zero() {
    let mut drive = engine(false, &mut [], &mut []);
    boot_pair(&mut drive);
    let request = Cdb {
        cdb: &[0x2b, 0, 0, 0, 0, 1, 0, 0, 0, 0],
        ..READY
    };
    let key = start(&mut drive, 2501, &request);
    let mut contradiction = frame(2502);
    contradiction.units[1].as_mut().unwrap().0.track_zero_n = 1;
    assert_eq!(
        run(&mut drive, contradiction, Input::Poll(key, &mut [0; BLOCK])),
        fail(Sense::ABORTED)
    );
    let failed = drive.controller().motion(0).unwrap();
    assert_eq!(failed.cylinder, None);
    assert_eq!(failed.motor, Motor::Off);
    assert_eq!(failed.fault, Some(super::Fault::Sensor));
    assert_eq!(
        run(
            &mut drive,
            frame(2503),
            Input::Submit(&Cdb { lun: 1, ..READY }, &mut [])
        ),
        Progress::Complete(0)
    );
}

#[test]
fn control_packets_do_not_start_post() {
    let mut first = [Slot::EMPTY; 2];
    let mut second = [Slot::EMPTY; 2];
    let mut drive = engine(false, &mut first, &mut second);
    for now in [0, 50, 250] {
        let mut calls = 0;
        let result = drive.turn(frame(now), Input::Observe, &mut |job| {
            calls += 1;
            assert_eq!(
                (job.motors, job.select, job.step, job.transfer),
                (0, 0, 0, 0)
            );
            true
        });
        assert_eq!(result, Ok(Progress::Idle));
        assert_eq!(calls, 1);
        assert!(drive.controller().post_pending());
    }
}
