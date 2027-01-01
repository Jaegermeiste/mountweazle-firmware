// SPDX-License-Identifier: MIT
//! Identical decoded BOT matrix for native and Thumb. No target I/O.
use mountweazle_core::{
    bot::{self, HostTransfer},
    record::{self, PAGE_BYTES, Store},
    scsi::{BLOCK, Medium, floppy::Sector},
    settings,
    split_usb::{Attachment, SPLIT_PMA_BYTES},
};
use mountweazle_drive_sim::{
    bridge::{Engine, Input, Progress},
    controller::{Signals, WriteSample, WriteTarget},
    health::{Checks, Outcome},
    media::{Disk, Slot},
    phy::{Bus, Frame, Job, Pins},
    profile::{BENCH, Envelope, FixtureEvidence, Mechanism, Recording},
};

pub const MATRIX: &str =
    include_str!("../../../../../../../docs/mountweazle/engineering/command-compliance.csv");
pub const GOOD: Checks = Checks {
    clock: Outcome::Pass,
    memory: Outcome::Pass,
    config: Outcome::Pass,
    storage: Outcome::Pass,
    journal: Outcome::Pass,
    transport: Outcome::Pass,
    compatibility: Outcome::Pass,
    write_gate_control: Outcome::Pass,
};
const TEST: Mechanism = Mechanism {
    writable: true,
    ..BENCH
};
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
pub const SCSI: &str = "[system]\nschema_version=2\n[usb]\nfloppy_subclass=SCSI\n[drive_a]\nphysical_unit=1\npost_seek=Minimal\ninstance_id=first\nprofile=lab\n[drive_b]\nphysical_unit=0\npost_seek=Minimal\ninstance_id=second\nprofile=lab\n[profile.lab]\nhead_settle_ms=12\n";
pub const UFI: &str = "[system]\nschema_version=2\n[usb]\nfloppy_subclass=UFI\n[drive_a]\nphysical_unit=1\npost_seek=Minimal\ninstance_id=first\nprofile=lab\n[drive_b]\nphysical_unit=0\npost_seek=Minimal\ninstance_id=second\nprofile=lab\n[profile.lab]\nhead_settle_ms=12\n";

pub fn bus(ufi: bool) -> Bus {
    let mut page = [0xff; PAGE_BYTES];
    record::prepare(
        &mut page,
        Store::Settings,
        1,
        if ufi { UFI } else { SCSI }.as_bytes(),
    )
    .unwrap();
    page[PAGE_BYTES - record::MARKER_BYTES..].fill(0);
    Bus::recover(
        [&page, &[0xff; PAGE_BYTES]],
        &[("lab", TEST)],
        [Some(LIMIT); 2],
        ["second", "first"].map(|instance| {
            Some(FixtureEvidence {
                instance,
                mechanism: TEST,
            })
        }),
        GOOD,
    )
    .unwrap()
}
pub fn engine<'a>(ufi: bool, first: &'a mut [Slot], second: &'a mut [Slot]) -> Engine<Disk<'a>> {
    Engine::new(
        bus(ufi),
        [
            Some(Disk::new(Medium::Synthetic720, 8, second).unwrap()),
            Some(Disk::new(Medium::Synthetic1440, 7, first).unwrap()),
        ],
    )
    .unwrap()
}

pub fn frame(now_ms: u64) -> Frame {
    let units = [8, 7].map(|generation| {
        Some((
            Pins {
                track_zero_n: 0,
                protected_n: 1,
                enable_n: 0,
            },
            Signals {
                generation: Some(generation),
                writable_media: true,
                policy_allows: true,
                owner_confirmed: true,
                write_sample: Some(WriteSample {
                    target: WriteTarget {
                        generation,
                        media: Recording {
                            cylinders: 80,
                            heads: 2,
                            double_step: false,
                        },
                        cylinder: 0,
                        head: 0,
                    },
                    period_ms: 200,
                    observed_ms: now_ms,
                }),
                ..Signals::default()
            },
        ))
    });
    Frame {
        now_ms,
        checks: GOOD,
        units,
    }
}

pub fn vector(opcode: u8, width: u8, lun: u8, data: &mut [u8; BLOCK]) -> [u8; 31] {
    let mut packet = [0; 31];
    packet[..4].copy_from_slice(b"USBC");
    packet[4] = opcode;
    packet[13] = lun;
    packet[14] = width;
    let cdb = &mut packet[15..];
    cdb[0] = opcode;
    let size: u32 = match opcode {
        0 | 1 | 0x1e | 0x35 => 0,
        3 => {
            cdb[4] = 18;
            18
        }
        4 => {
            cdb[1] = 0x17;
            cdb[4] = 1;
            cdb[8] = 12;
            data[1] = 0xb0;
            data[3] = 8;
            data[4..8].copy_from_slice(&[2880u32, 1440][usize::from(lun)].to_be_bytes());
            data[10] = 2;
            12
        }
        0x12 => {
            cdb[4] = 36;
            36
        }
        0x1a => {
            cdb[2] = 5;
            cdb[4] = 36;
            36
        }
        0x1b => {
            cdb[4] = 1;
            0
        }
        0x1d => {
            cdb[1] = 4;
            0
        }
        0x23 => {
            cdb[8] = 12;
            12
        }
        0x25 => 8,
        0x2b => {
            cdb[5] = 8;
            0
        }
        0x28 | 0x2a | 0x2e | 0xa8 | 0xaa => {
            cdb[if opcode >= 0xa8 { 9 } else { 8 }] = 1;
            data.fill(opcode + lun);
            512
        }
        0x2f => {
            cdb[8] = 1;
            0
        }
        0x55 => {
            cdb[1] = 0x10;
            0
        }
        0x5a => {
            cdb[2] = 5;
            cdb[8] = 40;
            40
        }
        _ => panic!("unknown matrix opcode"),
    };
    packet[8..12].copy_from_slice(&size.to_le_bytes());
    if size != 0 && !matches!(opcode, 4 | 0x2a | 0x2e | 0xaa) {
        packet[12] = 128;
    }
    packet
}

pub fn matrix(ufi: bool, apply: &mut dyn FnMut(Job) -> bool) -> usize {
    let mut first = [Slot::EMPTY; 1];
    let mut second = [Slot::EMPTY; 1];
    let mut engine = engine(ufi, &mut first, &mut second);
    let settings = settings::validate(
        if ufi { UFI } else { SCSI }.as_bytes(),
        &[Some(8..=20), Some(8..=20)],
    )
    .unwrap();
    let media = [Medium::Synthetic1440, Medium::Synthetic720];
    let attachment = Attachment::plan(
        &settings,
        media.map(Some),
        [1; 16],
        [2; 16],
        false,
        SPLIT_PMA_BYTES,
    )
    .unwrap();
    let mut now = 0;
    while engine.controller().post_pending() {
        engine.turn(frame(now), Input::Idle, apply).unwrap();
        now += 10;
        assert!(now < 4000);
    }
    let mut cases = 0;
    for lun in [0, 1] {
        let mut slots = [Sector::EMPTY; 1];
        let mut reference = attachment
            .ram_floppy(lun, media[usize::from(lun)], false, &mut slots)
            .unwrap();
        for row in MATRIX.lines().skip(1) {
            let mut fields = row.split(',');
            let opcode = u8::from_str_radix(fields.next().unwrap(), 16).unwrap();
            if fields.nth(1).unwrap() == "-" && ufi {
                continue;
            }
            let width = if ufi {
                12
            } else {
                fields.next().unwrap().parse().unwrap()
            };
            let mut block = [0; BLOCK];
            let packet = vector(opcode, width, lun, &mut block);
            let command = bot::decode(&packet, 1).unwrap();
            let size = match command.transfer {
                HostTransfer::None => 0,
                HostTransfer::In(size) | HostTransfer::Out(size) => size as usize,
            };
            let mut expected = block;
            // Vary the declared CDB width and final reserved/padding byte
            // separately. Each error must be retrievable on its own LUN.
            let mut short = packet;
            short[14] -= 1;
            let mut reserved = packet;
            reserved[14 + usize::from(width)] = 0xff;
            for invalid in [short, reserved] {
                let request = bot::decode(&invalid, 1).unwrap();
                let error = reference
                    .execute(&request, &mut expected[..size])
                    .unwrap_err();
                let length = if size == BLOCK { 0 } else { size };
                now += 1;
                assert_eq!(
                    engine
                        .turn(
                            frame(now),
                            Input::Submit(&request, &mut block[..length]),
                            apply
                        )
                        .unwrap(),
                    Progress::Failed(error, 0)
                );
                assert!(!engine.controller().write_gate());
                assert!(block == expected);
                let mut sense = [0; 18];
                let mut expected = [0; 18];
                let wrapper = vector(3, if ufi { 12 } else { 6 }, lun, &mut block);
                let query = bot::decode(&wrapper, 1).unwrap();
                assert_eq!(reference.execute(&query, &mut expected), Ok(18));
                assert_eq!(
                    engine
                        .turn(frame(now), Input::Submit(&query, &mut sense), apply)
                        .unwrap(),
                    Progress::Complete(18)
                );
                assert_eq!(sense, error.fixed());
                assert_eq!(sense, expected);
            }
            assert_eq!(reference.execute(&command, &mut expected[..size]), Ok(size));
            now += 1;
            let control = if size == BLOCK { 0 } else { size };
            let mut progress = engine
                .turn(
                    frame(now),
                    Input::Submit(&command, &mut block[..control]),
                    apply,
                )
                .unwrap();
            let deadline = now + 3000;
            while let Progress::Pending(key) = progress {
                now += 5;
                assert!(now < deadline);
                progress = engine
                    .turn(frame(now), Input::Poll(key, &mut block), apply)
                    .unwrap();
            }
            assert_eq!(progress, Progress::Complete(size), "opcode {opcode}");
            if matches!(command.transfer, HostTransfer::In(_)) {
                assert_eq!(&block[..size], &expected[..size]);
            }
            assert!(!engine.controller().write_gate());
            cases += 1;
        }
    }
    cases
}
