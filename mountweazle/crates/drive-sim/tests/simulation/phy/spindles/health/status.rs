// SPDX-License-Identifier: MIT
use super::*;
use mountweazle_drive_sim::health::export::status::{Sample, Snapshot};

fn observed() -> Sample {
    Sample {
        controller: FIRST.controller,
        boot: FIRST.boot,
        attach: FIRST.attach,
        uptime_ms: 2030,
        values: Observations {
            reset_cause: Some(0x0c00_0000),
            idle_and_total_cycles: Some((1, 3)),
            stack_peak_bytes: Some(2048),
            dma_errors: None,
            usb_errors: Some(0),
            clock_hz: Some(216_000_000),
            flash_erases: Some(8),
        },
    }
}

fn read_mount(snapshot: &Snapshot<'_>) -> [String; 3] {
    let mut memory = diagnostic_fat::Workspace::empty();
    let mut volume =
        Volume::with_reports(snapshot.status, b"", snapshot.reports, &mut memory).unwrap();
    let root = sector(&volume, 2);
    let status = file(&mut volume, &root, b"STATUS  TXT");
    volume.regenerate();
    assert_eq!(file(&mut volume, &root, b"STATUS  TXT"), status);
    let lba = u32::from(u16::from_le_bytes([root[90], root[91]])) + 1;
    let directory = sector(&volume, lba);
    let stats = String::from_utf8(file(&mut volume, &directory, b"STATS   TXT")).unwrap();
    let media = String::from_utf8(file(&mut volume, &directory, b"MEDIA   TXT")).unwrap();
    [String::from_utf8(status).unwrap(), stats, media]
}

#[test]
fn source_units_clock_corrections_and_redaction_share_a_mount() {
    let bus = configured();
    let first = Monitor::new(0, FIRST, Some(KEY));
    let second = Monitor::new(1, SECOND, None);
    let monitors = [Some(&first), Some(&second)];
    let mut clock = Timeline::default();
    let mut sample = observed();
    let mut buffers = [[0xa5; 512]; 3];
    let mut next = [[0xa5; 512]; 3];
    let initial = sample
        .freeze(
            buffers.each_mut().map(|sector| &mut sector[..]),
            &bus,
            monitors,
            &mut clock,
            Privacy::default(),
            LIMITS,
        )
        .unwrap();
    let frozen = read_mount(&initial);
    for text in &frozen {
        assert!(text.starts_with("MW1 boot=4 snapshot=1 uptime_ms=2030\r\n"));
        for id in [
            FIRST.controller,
            FIRST.mechanism,
            FIRST.media_session.unwrap(),
            KEY,
        ] {
            assert!(!text.contains(&id.to_string()));
        }
    }
    assert!(frozen[0].contains("sync_uptime_ms=- sync_utc_ms=-\r\n"));
    assert!(frozen[0].ends_with(concat!(
        "reset_cause\tcode\tdirect\t201326592\r\n",
        "idle\tpermille\tderived\t333\r\n",
        "stack_peak\tbytes\tdirect\t2048\r\n",
        "dma_errors\tcount\tNA\t-\r\n",
        "usb_errors\tcount\tdirect\t0\r\n",
        "clock\tHz\tdirect\t216000000\r\n",
        "flash_erases\tcount\tdirect\t8\r\n",
        "temperature\tmC\tNA\t-\r\n",
        "supply\tmV\tNA\t-\r\n",
        "Role\tUnit\tProfileWrite\tMatched\r\n",
        "A\t1\tyes\tyes\r\n",
        "B\t0\tyes\tyes\r\n"
    )));
    sample.values.idle_and_total_cycles = Some((9, 8));
    for (sequence, utc) in [(2, Some(9999)), (3, Some(123)), (4, None)] {
        assert!(clock.synchronize(2030, FIRST, utc));
        let updated = sample
            .freeze(
                next.each_mut().map(|sector| &mut sector[..]),
                &bus,
                monitors,
                &mut clock,
                FULL,
                LIMITS,
            )
            .unwrap();
        let [status, stats, media] = read_mount(&updated);
        for text in [&status, &stats, &media] {
            assert!(text.starts_with(&format!(
                "MW1 boot=4 snapshot={sequence} uptime_ms=2030\r\n"
            )));
        }
        let time = utc.map_or("-".to_owned(), |value| value.to_string());
        assert!(stats.contains(&format!("host_utc_ms={time}\r\n")));
        assert!(status.contains(&format!("sync_utc_ms={time}\r\n")));
        assert!(status.contains("idle\tpermille\tNA\t-"));
        assert_eq!(read_mount(&initial), frozen);
    }
}

#[test]
fn stale_samples_and_partial_metrics_cannot_commit_a_snapshot() {
    let bus = configured();
    let first = Monitor::new(0, FIRST, None);
    let second = Monitor::new(1, SECOND, None);
    let monitors = [Some(&first), Some(&second)];
    let mut clock = Timeline::default();
    let mut status = [0; 512];
    let mut stats = [0; 512];
    let mut media = [0; 512];
    let mut attempt = |sample: Sample, size: usize, pair| {
        sample
            .freeze(
                [&mut status[..size], &mut stats, &mut media],
                &bus,
                pair,
                &mut clock,
                FULL,
                LIMITS,
            )
            .map(|snapshot| snapshot.reports.generation)
    };
    for stale in [
        Sample {
            controller: 0,
            ..observed()
        },
        Sample {
            boot: 0,
            ..observed()
        },
        Sample {
            attach: 0,
            ..observed()
        },
    ] {
        assert_eq!(attempt(stale, 512, monitors), Err(Error::Binding));
    }
    assert_eq!(
        attempt(observed(), 512, [Some(&second), Some(&first)]),
        Err(Error::Binding)
    );
    for uptime_ms in [2029, 2031] {
        assert_eq!(
            attempt(
                Sample {
                    uptime_ms,
                    ..observed()
                },
                512,
                monitors
            ),
            Err(Error::Observation)
        );
    }
    let mut reference = [[0; 512]; 3];
    let size = observed()
        .freeze(
            reference.each_mut().map(|sector| &mut sector[..]),
            &bus,
            monitors,
            &mut Timeline::default(),
            FULL,
            LIMITS,
        )
        .unwrap()
        .status
        .len();
    // Stop inside the profile header and the last drive row as well.
    for limit in [0, 44, 80, 150, 250, size - 30, size - 1] {
        assert_eq!(attempt(observed(), limit, monitors), Err(Error::Capacity));
    }
    assert_eq!(attempt(observed(), 512, monitors), Ok(1));
}

#[test]
fn maximum_counter_widths_fit_and_utc_overflow_preserves_the_source() {
    let bus = configured();
    let boot = u64::from(u32::MAX);
    let id = Identity { boot, ..FIRST };
    let first = Monitor::new(0, id, None);
    let second = Monitor::new(1, Identity { boot, ..SECOND }, None);
    let mut clock = Timeline::default();
    assert!(clock.synchronize(2029, id, Some(u64::MAX)));
    let full = Some(u32::MAX);
    let sample = Sample {
        boot,
        values: Observations {
            reset_cause: full,
            idle_and_total_cycles: Some((u32::MAX, u32::MAX)),
            stack_peak_bytes: full,
            dma_errors: full,
            usb_errors: full,
            clock_hz: full,
            flash_erases: full,
        },
        ..observed()
    };
    let mut buffers = [[0; 512]; 3];
    let snapshot = sample
        .freeze(
            buffers.each_mut().map(|sector| &mut sector[..]),
            &bus,
            [Some(&first), Some(&second)],
            &mut clock,
            FULL,
            LIMITS,
        )
        .unwrap();
    let [status, stats, _] = read_mount(&snapshot);
    assert!(status.contains("idle\tpermille\tderived\t1000"));
    assert!(status.contains("sync_uptime_ms=2029 sync_utc_ms=18446744073709551615"));
    assert!(stats.contains("host_utc_ms=-\r\n"));
    // Both four-digit uptimes can grow to 20 digits, the sequence to 10.
    let upper_bound = status.len() + 2 * (20 - 4) + (10 - 1);
    assert_eq!(upper_bound, 505);
    assert!(upper_bound <= size_of::<Sector>());
}

#[test]
fn write_declaration_and_exact_match_are_independent_of_authority() {
    for (instance, spec, evidence, row) in [
        ("first", MECHANISM, MECHANISM, "A\t1\tyes\tyes"),
        ("other", MECHANISM, MECHANISM, "A\t1\tyes\tno"),
        ("first", MECHANISM, BENCH, "A\t1\tyes\tno"),
        ("first", BENCH, BENCH, "A\t1\tno\tyes"),
        ("other", BENCH, BENCH, "A\t1\tno\tno"),
    ] {
        let settings = page(1, &CONFIG.replace("first", instance));
        let bus = Bus::recover(
            [&settings, &[0xff; PAGE_BYTES]],
            &[("lab", spec)],
            [None, Some(LIMIT)],
            [
                None,
                Some(FixtureEvidence {
                    instance: "first",
                    mechanism: evidence,
                }),
            ],
            GOOD,
        )
        .unwrap();
        let monitor = Monitor::new(
            0,
            Identity {
                media_session: None,
                ..FIRST
            },
            None,
        );
        let mut buffers = [[0; 512]; 3];
        let sample = Sample {
            uptime_ms: 0,
            ..observed()
        };
        let snapshot = sample
            .freeze(
                buffers.each_mut().map(|sector| &mut sector[..]),
                &bus,
                [Some(&monitor), None],
                &mut Timeline::default(),
                Privacy::default(),
                LIMITS,
            )
            .unwrap();
        let [status, _, _] = read_mount(&snapshot);
        assert_eq!(status.lines().last(), Some(row));
        assert!(!status.contains(instance));
        assert!(!status.contains("lab"));
    }
}
