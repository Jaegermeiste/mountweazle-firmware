// SPDX-License-Identifier: MIT
//! Boundary outcomes shared by the M1 synthetic controller and host fixtures.
#[path = "support/attempt.rs"]
mod attempt;
use attempt::next_attempt;
use core::num::NonZeroU32;
use mountweazle_core::{
    bot::HostTransfer,
    bulk_io::BulkIo,
    composite::Composite,
    diagnostic_fat::{self, Volume, Workspace},
    diagnostic_store::{self, Bank, Mount},
    events::{self, Kind, Queue},
    journal_pools::JournalPools,
    persistence,
    record::{self, MARKER_BYTES, PAGE_BYTES, Store},
    scsi::{self, Medium, Sense},
    settings,
    snapshot::{self, StagedError},
    telemetry::ControllerLog,
    transport::{Error, Transport},
};

#[path = "support/diagnostic_root.rs"]
pub mod diagnostic_root;
use diagnostic_root::{COMMAND_ENTRY, CONFIG_ENTRY, EXTRA_ENTRY};

#[test]
fn stopped_transport_rejects_work_before_configuration() {
    let mut io = BulkIo::default();
    let mut transport = Transport::default();
    assert!(io.drain(&mut transport, true, true, true).is_none());
    assert_eq!(io.queue_in(&mut transport, &[]), Err(Error::WrongPhase));
    assert_eq!(transport.plan(HostTransfer::In(1)), Err(Error::WrongPhase));
    assert_eq!(transport.finish(false), Err(Error::WrongPhase));
    let mut owner = Composite::default();
    let mut log = ControllerLog::new(
        7,
        JournalPools::<2, 4, 8, PAGE_BYTES>::new(NonZeroU32::MIN, 1).unwrap(),
    );
    assert!(matches!(
        log.command(&owner, &mut transport, b""),
        Err(Error::WrongPhase)
    ));
    assert!(log.configure(&mut owner, 0));
    assert!(!log.configure(&mut owner, 0));
    assert_eq!(log.runtime.pop().unwrap().kind, Kind::TransportFailure);
    assert_eq!(log.runtime.pop().unwrap().kind, Kind::UsbConfigured);
    assert_eq!(log.suppressed().0, 1);
}

#[test]
fn synthetic_geometry_cannot_alias_the_diagnostic_volume() {
    let mut sector = [0x55; scsi::BLOCK];
    for medium in [
        Medium::Scratch,
        Medium::Diagnostic,
        Medium::Synthetic720,
        Medium::Synthetic1440,
    ] {
        assert_eq!(
            medium.synthetic_sector(medium.blocks(), &mut sector),
            Err(Sense::BAD_ADDRESS)
        );
        assert_eq!(sector, [0x55; scsi::BLOCK]);
        if medium.floppy() {
            medium.synthetic_sector(2, &mut sector).unwrap();
            assert_eq!(sector, [0; scsi::BLOCK]);
            sector.fill(0x55);
        }
    }
    let mut reply = [0; scsi::REPLY_BYTES];
    scsi::prepare(
        &[0x12, 0, 0, 0, 36, 0],
        Sense::default(),
        Medium::Diagnostic,
        &mut reply,
    )
    .unwrap();
    assert_eq!(&reply[16..32], b"DIAGNOSTIC RAM  ");
    assert!(matches!(
        scsi::prepare_ufi_read(
            &[0xff; 12],
            Sense::default(),
            Medium::Synthetic720,
            &mut reply
        ),
        Err(Sense::BAD_OPCODE)
    ));
}

#[test]
fn fat_bounds_label_and_protected_clusters() {
    use diagnostic_fat::Error;
    let mut work = Workspace::empty();
    assert!(matches!(
        Volume::new(&[0; 513], b"", &mut work),
        Err(Error::Size)
    ));
    let mut volume = Volume::new(b"", b"x", &mut work).unwrap();
    let mut sector = [0xff; 512];
    volume.read(5, &mut sector).unwrap();
    assert_eq!(sector, [0; 512]);
    assert_eq!(
        volume.read(diagnostic_fat::SECTORS, &mut sector),
        Err(Error::Address)
    );
    volume.read(1, &mut sector).unwrap();
    sector[3] ^= 1;
    assert_eq!(volume.write(1, &sector), Err(Error::Protected));
    volume.read(2, &mut sector).unwrap();
    let entry = &mut sector[CONFIG_ENTRY..CONFIG_ENTRY + 32];
    entry.fill(0);
    entry[..11].copy_from_slice(b"TEST LABEL ");
    entry[11] = 8;
    assert_eq!(volume.write(2, &sector), Err(Error::Protected));
    sector[CONFIG_ENTRY] = 0xe5;
    sector[COMMAND_ENTRY..COMMAND_ENTRY + 11].copy_from_slice(b"CONFIG  INI");
    sector[EXTRA_ENTRY..EXTRA_ENTRY + 11].copy_from_slice(b"config  ini");
    volume.write(2, &sector).unwrap();
    assert_eq!(volume.candidate(&mut []), Err(Error::Corrupt));
}

fn seal(page: &mut [u8]) {
    let marker = page.len() - MARKER_BYTES;
    page[marker..].fill(0);
}
#[test]
fn invalid_history_does_not_silently_activate_or_replace_data() {
    let mut page = [0xff; 64];
    record::prepare(&mut page, Store::Settings, 1, b"old").unwrap();
    seal(&mut page);
    assert_eq!(
        record::latest_settings(&page, &page[..63]),
        Err(record::Error::Size)
    );
    const GENERATION: std::ops::Range<usize> = 8..12;
    const CRC: std::ops::Range<usize> = 58..62;
    page[GENERATION].fill(0);
    let crc = record::checksum(&page[..CRC.start]);
    page[CRC].copy_from_slice(&crc.to_le_bytes());
    assert_eq!(record::inspect(&page, Store::Settings), Ok(None));
    assert_eq!(
        events::page_report(&[], &mut []),
        Err(events::ReportError::InvalidRecord)
    );
    let mut later = page;
    record::prepare(&mut page, Store::Events, 1, b"old").unwrap();
    record::prepare(&mut later, Store::Events, 4, b"gap").unwrap();
    seal(&mut page);
    seal(&mut later);
    let mut scratch = [0; 64];
    let mut image = [0x55; 64];
    let queue = Queue::<4>::default();
    for (pages, expected) in [
        (vec![page.as_slice()], persistence::Error::Size),
        (vec![&page, &later[..63]], persistence::Error::Size),
        (vec![&page, &later], persistence::Error::Damaged),
    ] {
        assert_eq!(
            persistence::journal_batch(&pages, &queue, &mut scratch, &mut image).err(),
            Some(expected)
        );
        assert_eq!(image, [0x55; 64]);
    }
}
#[test]
fn staging_requires_consistent_seals_and_advertises_recovery() {
    let erased: Bank = [[0xff; PAGE_BYTES]; 3];
    let mut damaged = erased;
    record::prepare(&mut damaged[2], Store::DiagnosticStaging, 1, b"short").unwrap();
    seal(&mut damaged[2]);
    assert_eq!(diagnostic_store::newest([&damaged, &erased]), Ok(None));
    let mut workspace = Workspace::empty();
    let mut volume = Volume::new(b"", b"", &mut workspace).unwrap();
    let mut first = erased;
    assert_eq!(
        diagnostic_store::prepare(&volume, [&damaged, &erased], None, &mut first),
        Err(diagnostic_store::Error::Unrecoverable)
    );
    diagnostic_store::prepare(&volume, [&erased, &erased], None, &mut first).unwrap();
    seal(&mut first[2]);
    let mut log = ControllerLog::new(
        7,
        JournalPools::<2, 4, 8, PAGE_BYTES>::new(NonZeroU32::MIN, 1).unwrap(),
    );
    assert_eq!(
        log.mount(&mut volume, [&first, &erased]),
        Ok(Mount::Restored(1))
    );
    let mut root = [0; 512];
    volume.read(2, &mut root).unwrap();
    root[CONFIG_ENTRY + 26] = 2;
    root[CONFIG_ENTRY + 28] = 1;
    volume.write(2, &root).unwrap();
    diagnostic_store::prepare(&volume, [&erased, &erased], None, &mut damaged).unwrap();
    seal(&mut damaged[2]);
    assert_eq!(
        log.mount(&mut volume, [&first, &damaged]),
        Err(diagnostic_store::Error::Record(record::Error::Conflict))
    );
    assert_eq!(
        log.mount(&mut volume, [&erased, &damaged]),
        Ok(Mount::RebuiltDirectory(1))
    );
    for kind in [
        Kind::DiagnosticRestored,
        Kind::StagingLost,
        Kind::DirectoryRebuilt,
    ] {
        assert_eq!(log.runtime.pop().unwrap().kind, kind);
    }
    log.validation(Err(&StagedError::Store(
        diagnostic_store::Error::Unrecoverable,
    )));
    assert_eq!(log.runtime.pop().unwrap().kind, Kind::SettingsStoreFailed);
    assert!(matches!(
        snapshot::from_staging(
            [&first, &erased],
            1,
            &["p"; 9],
            &[None, None],
            &mut workspace,
            &mut [],
            &mut []
        ),
        Err(StagedError::Bundle(snapshot::Error::Size))
    ));
}

#[test]
fn reject_missing_configuration_and_ambiguous_profile_definitions() {
    for (bytes, expected) in [
        (
            b"[system]\nschema_version=1".as_slice(),
            settings::Problem::Missing,
        ),
        (b"[profile.p]\n[profile.p]", settings::Problem::Duplicate),
    ] {
        assert_eq!(
            settings::validate(bytes, &[None, None])
                .err()
                .unwrap()
                .problem,
            expected
        );
    }
}

#[test]
fn exhausted_generation_and_torn_confirmation_cannot_provision_receipts() {
    use mountweazle_core::device_recovery::{Attempt, DeviceSource, Error};
    struct Source;
    impl DeviceSource for Source {
        fn take_pair(&mut self) -> Option<[[u8; 16]; 2]> {
            Some([next_attempt(), next_attempt()])
        }
    }
    let empty: Bank = [[0xff; PAGE_BYTES]; 3];
    let mut work = Workspace::empty();
    let volume = Volume::new(b"", b"", &mut work).unwrap();
    let mut bank = empty;
    diagnostic_store::prepare(&volume, [&empty, &empty], None, &mut bank).unwrap();
    let receipts = [&[0xff; 64][..]; 2];
    let pending = Attempt::start(receipts, [&empty, &empty], &mut Source).unwrap();
    assert!(matches!(
        pending.confirm([&bank, &empty], &mut work, &mut [0; 64]),
        Err(Error::Staging)
    ));
    seal(&mut bank[2]);
    let payload = record::inspect(&bank[2], Store::DiagnosticStaging)
        .unwrap()
        .unwrap()
        .payload
        .to_vec();
    record::prepare(&mut bank[2], Store::DiagnosticStaging, u32::MAX, &payload).unwrap();
    seal(&mut bank[2]);
    assert!(matches!(
        Attempt::start(receipts, [&bank, &empty], &mut Source),
        Err(Error::Staging)
    ));
}

#[test]
fn successful_validation_is_visible_only_with_debug_enabled() {
    use mountweazle_core::events::Severity;
    let mut log = ControllerLog::new(
        7,
        JournalPools::<2, 4, 8, PAGE_BYTES>::new(NonZeroU32::MIN, 1).unwrap(),
    );
    let input=b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=test\nprofile=p\n[profile.p]\nhead_settle_ms=12\n";
    let set = settings::validate(input, &[Some(8..=20), None]).unwrap();
    log.validation(Ok(&set));
    assert_eq!(log.runtime.pop(), None);
    log.runtime_filter.settings = Some(Severity::Debug);
    log.validation(Ok(&set));
    assert_eq!(log.runtime.pop().unwrap().kind, Kind::SettingsValidated);
}

#[test]
fn diagnostic_media_are_fixed_and_floppy_media_are_removable() {
    const REMOVABLE_MEDIA_BIT: u8 = 1 << 7;
    const STANDARD_INQUIRY: [u8; 6] = [0x12, 0, 0, 0, 36, 0];
    let mut reply = [0; scsi::REPLY_BYTES];
    for (medium, removable) in [
        (Medium::Synthetic1440, true),
        (Medium::Diagnostic, false),
        (Medium::Synthetic720, true),
    ] {
        scsi::prepare(&STANDARD_INQUIRY, Sense::default(), medium, &mut reply).unwrap();
        assert_eq!(reply[1] & REMOVABLE_MEDIA_BIT != 0, removable);
    }
}
