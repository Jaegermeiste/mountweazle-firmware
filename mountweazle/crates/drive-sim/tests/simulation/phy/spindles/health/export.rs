// SPDX-License-Identifier: MIT
use super::*;
use mountweazle_core::diagnostic_fat::{self, Reports, Sector, Volume};
use mountweazle_drive_sim::health::export::{Error, Workspace};

const FIRST: Identity = Identity {
    controller: 567812345678,
    mechanism: 904984736294,
    media_session: Some(783214650947),
    ..ID
};
const SECOND: Identity = Identity {
    mechanism: 312456987123,
    media_session: Some(942381234758),
    ..FIRST
};
const KEY: u64 = 831245775902;
const FULL: Privacy = Privacy {
    controller: true,
    mechanism: true,
    media_session: true,
};

fn configured() -> Bus {
    let mut bus = started();
    let units = [SECOND, FIRST].map(|id| {
        Some((
            CLEAR,
            Signals {
                generation: id.media_session,
                ..SIGNAL
            },
        ))
    });
    bus.turn(2030, GOOD, units, Command::Safety, &mut |job| {
        job.select == 0
    })
    .unwrap();
    bus
}

fn sector(volume: &Volume<'_>, lba: u32) -> Sector {
    let mut bytes = [0xa5; 512];
    volume.read(lba, &mut bytes).unwrap();
    bytes
}

fn file(volume: &mut Volume<'_>, dir: &Sector, name: &[u8; 11]) -> Vec<u8> {
    let entry = dir
        .as_chunks::<32>()
        .0
        .iter()
        .find(|entry| &entry[..11] == name)
        .unwrap();
    assert_eq!(entry[11], 1);
    let size = u32::from_le_bytes(entry[28..32].try_into().unwrap()) as usize;
    let lba = u32::from(u16::from_le_bytes([entry[26], entry[27]])) + 1;
    let bytes = sector(volume, lba);
    assert!(bytes[size..].iter().all(|byte| *byte == 0));
    assert_eq!(
        volume.write(lba, &[0x42; 512]),
        Err(diagnostic_fat::Error::Protected)
    );
    bytes[..size].to_vec()
}

pub(super) fn mounted(
    reports: Reports<'_>,
    memory: &mut diagnostic_fat::Workspace,
) -> (String, String) {
    let mut volume = Volume::with_reports(b"", b"", reports, memory).unwrap();
    let root = sector(&volume, 2);
    assert_eq!(&root[64..75], b"REPORTS    ");
    let lba = u32::from(u16::from_le_bytes([root[90], root[91]])) + 1;
    let directory = sector(&volume, lba);
    let header = file(&mut volume, &directory, b"SNAPSHOTBIN");
    assert_eq!(&header[..4], b"MWS1");
    assert_eq!(&header[4..8], &reports.boot_id.to_le_bytes());
    assert_eq!(&header[8..], &reports.generation.to_le_bytes());
    let stats = file(&mut volume, &directory, b"STATS   TXT");
    let media = file(&mut volume, &directory, b"MEDIA   TXT");
    volume.regenerate();
    assert_eq!(sector(&volume, lba), directory);
    assert_eq!(file(&mut volume, &directory, b"STATS   TXT"), stats);
    assert_eq!(file(&mut volume, &directory, b"MEDIA   TXT"), media);
    (
        String::from_utf8(stats).unwrap(),
        String::from_utf8(media).unwrap(),
    )
}

#[test]
fn every_privacy_combination_survives_mount_and_regeneration_without_sector_residue() {
    let bus = configured();
    let first = Monitor::new(0, FIRST, Some(KEY));
    let second = Monitor::new(1, SECOND, Some(KEY + 1));
    let mut clock = Timeline::default();
    assert!(clock.synchronize(2000, FIRST, Some(5000)));
    let mut output = Workspace::empty();
    let mut memory = diagnostic_fat::Workspace::empty();
    // End with all identifiers disabled, reusing both buffers throughout.
    for mask in (0..8).rev() {
        let privacy = Privacy {
            controller: mask & 1 != 0,
            mechanism: mask & 2 != 0,
            media_session: mask & 4 != 0,
        };
        let snapshot = output
            .freeze(
                &bus,
                [Some(&first), Some(&second)],
                &mut clock,
                privacy,
                LIMITS,
            )
            .unwrap();
        assert_eq!(snapshot.generation, 8 - mask);
        assert_eq!(snapshot.boot_id, 4);
        for (slot, bytes) in snapshot.files.iter().enumerate() {
            assert_eq!(bytes.is_empty(), !matches!(slot, 3 | 4));
        }
        let (stats, media) = mounted(snapshot, &mut memory);
        let prefix = format!("MW1 boot=4 snapshot={} uptime_ms=2030\r\n", 8 - mask);
        assert!(stats.starts_with(&prefix) && media.starts_with(&prefix));
        assert!(stats.contains("host_utc_ms=5030\r\n"));
        assert!(stats.contains("PASS\tPASS\tPASS\tPASS\tPASS\tPASS\tPASS\tPASS"));
        for (value, visible) in [
            (FIRST.controller, privacy.controller),
            (FIRST.mechanism, privacy.mechanism),
            (SECOND.mechanism, privacy.mechanism),
        ] {
            assert_eq!(stats.contains(&value.to_string()), visible);
            assert!(!media.contains(&value.to_string()));
        }
        for id in [FIRST, SECOND] {
            let value = id.media_session.unwrap().to_string();
            assert_eq!(media.contains(&value), privacy.media_session);
            assert!(!stats.contains(&value));
        }
        for text in [&stats, &media] {
            assert!(!text.contains(&KEY.to_string()));
            assert!(!text.contains(&(KEY + 1).to_string()));
            assert!(text.is_ascii());
            assert!(text.ends_with("\r\n"));
        }
    }
    assert_eq!(first.into_history().counts(), (0, 0));
    assert_eq!(second.into_history().counts(), (0, 0));
}

#[test]
fn mixed_origins_stale_roles_and_wide_boot_are_rejected_before_clock_publication() {
    let bus = configured();
    let first = Monitor::new(0, FIRST, None);
    let second = Monitor::new(1, SECOND, None);
    let mut output = Workspace::empty();
    let mut clock = Timeline::default();
    for (id, expected) in [
        (Identity { boot: 9, ..SECOND }, Error::Binding),
        (
            Identity {
                controller: 1,
                ..SECOND
            },
            Error::Binding,
        ),
        (
            Identity {
                attach: 8,
                ..SECOND
            },
            Error::Binding,
        ),
        (
            Identity {
                mechanism: FIRST.mechanism,
                ..SECOND
            },
            Error::Binding,
        ),
        (
            Identity {
                media_session: None,
                ..SECOND
            },
            Error::Observation,
        ),
    ] {
        let wrong = Monitor::new(1, id, None);
        assert_eq!(
            output
                .freeze(
                    &bus,
                    [Some(&first), Some(&wrong)],
                    &mut clock,
                    Privacy::default(),
                    LIMITS
                )
                .err(),
            Some(expected)
        );
    }
    for roles in [[Some(&first), None], [Some(&second), Some(&first)]] {
        assert_eq!(
            output.freeze(&bus, roles, &mut clock, FULL, LIMITS).err(),
            Some(Error::Binding)
        );
    }
    let too_wide = Monitor::new(
        0,
        Identity {
            boot: u64::from(u32::MAX) + 1,
            ..FIRST
        },
        None,
    );
    assert_eq!(
        output
            .freeze(
                &bus,
                [Some(&too_wide), Some(&second)],
                &mut clock,
                FULL,
                LIMITS
            )
            .err(),
        Some(Error::Width)
    );
    let snapshot = output
        .freeze(
            &bus,
            [Some(&first), Some(&second)],
            &mut clock,
            Privacy::default(),
            LIMITS,
        )
        .unwrap();
    assert_eq!(snapshot.generation, 1);
    assert!(clock.synchronize(2031, FIRST, None));
    assert_eq!(
        output
            .freeze(
                &bus,
                [Some(&first), Some(&second)],
                &mut clock,
                FULL,
                LIMITS
            )
            .err(),
        Some(Error::Observation)
    );
}

#[test]
fn a_live_change_cannot_rewrite_a_frozen_mount() {
    let mut bus = started();
    let mut first = Monitor::new(0, ID, Some(KEY));
    let second = Monitor::new(
        1,
        Identity {
            mechanism: 18,
            ..ID
        },
        None,
    );
    let mut output = Workspace::empty();
    let mut clock = Timeline::default();
    let mut memory = diagnostic_fat::Workspace::empty();
    let prior = output
        .freeze(
            &bus,
            [Some(&first), Some(&second)],
            &mut clock,
            Privacy::default(),
            LIMITS,
        )
        .unwrap();
    let frozen = mounted(prior, &mut memory);
    let lease = read(&mut bus, 2026, 7);
    assert!(first.begin(bus.controller(), lease));
    tick(&mut bus, 2051, BOTH);
    assert!(first.complete(bus.controller(), lease, ReadResult::Unreadable));
    assert_eq!(
        run(&mut bus, 2051, GOOD, BOTH, Command::Finish(lease)).1,
        Ok(None)
    );
    assert_eq!(mounted(prior, &mut memory), frozen);
    let new = output
        .freeze(
            &bus,
            [Some(&first), Some(&second)],
            &mut clock,
            Privacy::default(),
            LIMITS,
        )
        .unwrap();
    let (stats, media) = mounted(new, &mut memory);
    assert!(stats.contains("host_utc_ms=-"));
    assert!(media.contains("A\t-\t1\t1\t1\t1\tunknown\t25\t-\t-\t-\tNA\tNA"));
    assert!(media.contains("B\t-\t0\t0\t0\t0\tunknown"));
    assert_eq!(new.generation, 2);
}

#[test]
fn a_single_configured_role_does_not_fabricate_its_peer() {
    let bus = boot([&page(1, CONFIG), &[0xff; PAGE_BYTES]]).unwrap();
    let first = Monitor::new(
        0,
        Identity {
            media_session: None,
            ..FIRST
        },
        None,
    );
    let mut output = Workspace::empty();
    let reports = output
        .freeze(
            &bus,
            [Some(&first), None],
            &mut Timeline::default(),
            FULL,
            LIMITS,
        )
        .unwrap();
    let (stats, media) = mounted(reports, &mut diagnostic_fat::Workspace::empty());
    assert!(stats.contains("\r\nA\t") && !stats.contains("\r\nB\t"));
    assert!(media.contains("\r\nA\t-\t-\t-\t0\t0") && !media.contains("\r\nB\t"));
}

#[test]
fn short_buffers_never_publish_a_partial_pair_or_consume_a_sequence() {
    use mountweazle_drive_sim::health::export::freeze_into;
    let bus = configured();
    let first = Monitor::new(0, FIRST, None);
    let second = Monitor::new(1, SECOND, None);
    let monitors = [Some(&first), Some(&second)];
    let mut clock = Timeline::default();
    let mut reference = Workspace::empty();
    let expected = reference
        .freeze(&bus, monitors, &mut Timeline::default(), FULL, LIMITS)
        .unwrap();
    let mut stats = [0; 512];
    let mut media = [0; 512];
    for (stats_limit, media_limit) in [
        (0, 512),
        (60, 512),
        (130, 512),
        (expected.files[3].len() - 1, 512),
        (512, 0),
        (512, expected.files[4].len() - 1),
    ] {
        let result = freeze_into(
            [&mut stats[..stats_limit], &mut media[..media_limit]],
            &bus,
            monitors,
            &mut clock,
            FULL,
            LIMITS,
        );
        assert!(matches!(result, Err(Error::Capacity)));
    }
    let actual = freeze_into(
        [&mut stats, &mut media],
        &bus,
        monitors,
        &mut clock,
        FULL,
        LIMITS,
    )
    .unwrap();
    assert_eq!(actual.generation, 1);
    assert_eq!(actual.files, expected.files);
}

#[path = "status.rs"]
mod status;
