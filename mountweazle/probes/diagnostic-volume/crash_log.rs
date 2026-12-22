// SPDX-License-Identifier: MIT
//! Host checks for the opt-in crash probe. No board or persistence implied.
mod crash;
use crash::{CrashLog, REPORT_BYTES};
use mountweazle_core::diagnostic_fat::{Error, Reports, Sector, Volume, Workspace};

#[test]
fn named_invariant_is_checked_once_even_in_release() {
    let     log    = CrashLog::empty();
    let mut buffer = [0; REPORT_BYTES];
    let mut calls  = 0;
    let mut valid  = || {
        calls += 1;
        calls == 1
    };
    controller_assert!(
        log,
        named_invariant_is_checked_once_even_in_release,
        valid()
    );
    assert!(log.report(&mut buffer).is_empty());
    // Only the host test harness unwinds.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                     controller_assert!(
                         log,
                         named_invariant_is_checked_once_even_in_release,
                         valid()
                     );
                 }));
    assert!(result.is_err());
    assert_eq!(calls, 2);
    let record = std::str::from_utf8(log.report(&mut buffer)).unwrap();
    assert!(record.starts_with("CRITICAL Rust assert boot=? last_uptime_s=?\r\ncrash_log.rs:"));
    assert!(record.ends_with(" in named_invariant_is_checked_once_even_in_release\r\n"));
}

#[test]
fn bounded_names_and_extreme_samples_preserve_framing() {
    let log = CrashLog::empty();
    log.sample(u32::MAX - 1, u32::MAX - 1);
    log.assertion("fault\r\nforged line and a deliberately oversized label which must be clipped");
    let mut buffer = [0; REPORT_BYTES];
    let     text   = std::str::from_utf8(log.report(&mut buffer)).unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(text.contains("boot=4294967294 last_uptime_s=4294967294"));
    assert!(text.contains(" in fault??forged?"));
    assert!(text.ends_with("~\r\n"));
}

#[test]
fn racing_writers_publish_one_complete_record() {
    let log = CrashLog::empty();
    log.sample(9, 0);
    std::thread::scope(|scope| {
        for name in ["alpha", "beta"] {
            let shared = &log;
            scope.spawn(move || shared.assertion(name));
        }
    });
    let mut first   = [0; REPORT_BYTES];
    let     message = log.report(&mut first);
    assert!(message.starts_with(b"CRITICAL Rust assert boot=9 last_uptime_s=0\r\n"));
    assert!(message.ends_with(b" in alpha\r\n") || message.ends_with(b" in beta\r\n"));
    log.sample(9, 15);
    log.assertion("later");
    assert_eq!(log.report(&mut [0; REPORT_BYTES]), message);
}

#[test]
fn captured_record_is_read_only_in_a_synthetic_snapshot() {
    const CRASH_SLOT     : usize =  6;
    const DIRECTORY_ENTRY: usize = 32;
    const CLUSTER_OFFSET : usize = 26;
    let log = CrashLog::empty();
    log.sample(3, 45);
    log.assertion("synthetic");
    let mut buffer  = [0; REPORT_BYTES];
    let     message = log.report(&mut buffer);
    let mut reports = Reports::default();
    reports.files[CRASH_SLOT] = message;
    let mut workspace = Workspace::empty();
    let mut volume    = Volume::with_reports(b"", b"", reports, &mut workspace).unwrap();
    let mut block     = [0; size_of::<Sector>()];
    let     lookup    = |block: &Sector, name: &[u8; 11]| {
        let entry = block
                        .as_chunks::<DIRECTORY_ENTRY>()
                        .0
                        .iter()
                        .find(|entry| entry.starts_with(name))
                        .unwrap();
        // One sector per cluster. Cluster two begins at sector three.
        1 + u32::from(u16::from_le_bytes([
            entry[CLUSTER_OFFSET],
            entry[CLUSTER_OFFSET + 1],
        ]))
    };
    volume.read(2, &mut block).unwrap();
    let directory = lookup(&block, b"REPORTS    ");
    volume.read(directory, &mut block).unwrap();
    let crash = lookup(&block, b"CRASH   TXT");
    assert_eq!(
        volume.write(crash, &[0xff; size_of::<Sector>()]),
        Err(Error::Protected)
    );
    volume.read(crash, &mut block).unwrap();
    assert_eq!(&block[..message.len()], message);
    assert!(block[message.len()..].iter().all(|&byte| byte == 0));
}
