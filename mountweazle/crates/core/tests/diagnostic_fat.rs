// SPDX-License-Identifier: MIT
use mountweazle_core::diagnostic_fat::{Error, SECTORS, Sector, Volume};

fn read(volume: &Volume<'_>, lba: u32) -> Sector {
    let mut sector = [0; 512];
    volume.read(lba, &mut sector).unwrap();
    sector
}

fn fat12(fat: &mut Sector, cluster: usize, next_cluster: u16) {
    let at = cluster * 3 / 2;

    if cluster.is_multiple_of(2) {
        fat[at]     = next_cluster as u8;
        fat[at + 1] = (fat[at + 1] & 0xf0) | ((next_cluster >> 8) as u8);
    } else {
        fat[at]     = (fat[at] & 0xf) | ((next_cluster << 4) as u8);
        fat[at + 1] = (next_cluster >> 4) as u8;
    }
}

fn file(directory: &mut [u8], name: &[u8; 11], first_cluster: u16, file_bytes: u32) {
    directory[..32].fill(0);
    directory[..11].copy_from_slice(name);
    directory[11] = 0x20;
    directory[26..28].copy_from_slice(&first_cluster.to_le_bytes());
    directory[28..32].copy_from_slice(&file_bytes.to_le_bytes());
}

#[path = "support/diagnostic_root.rs"]
pub mod diagnostic_root;
#[path = "support/receipt.rs"]
mod receipt;
use diagnostic_root::{COMMAND_ENTRY, CONFIG_ENTRY, EXTRA_ENTRY};

#[test]
fn editor_temp_rename_across_sectors_preserves_frozen_active() {
    let     active    = [0x77; 1800];
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume    = Volume::new(b"generation=7", &active, &mut workspace).unwrap();
    let     boot      = read(&volume, 0);
    assert_eq!(u16::from_le_bytes([boot[19], boot[20]]) as u32, SECTORS);
    let mut root = read(&volume, 2);
    file(&mut root[EXTRA_ENTRY..], b"SAVE    TMP", 7, 520);
    volume.write(2, &root).unwrap();
    volume.write(8, &[0x51; 512]).unwrap();
    volume.write(10, &[0x39; 512]).unwrap();
    let mut fat = read(&volume, 1);
    fat12(&mut fat, 7, 9);
    fat12(&mut fat, 9, 0xfff);
    volume.write(1, &fat).unwrap();
    let mut out = [0; 600];
    assert_eq!(volume.candidate(&mut out), Ok(0));
    root[CONFIG_ENTRY] = 0xe5;
    root[EXTRA_ENTRY..EXTRA_ENTRY + 11].copy_from_slice(b"CONFIG  INI");
    volume.write(2, &root).unwrap();
    assert_eq!( volume.candidate(&mut out),  Ok(520));
    assert_eq!( out[..512],                  [0x51; 512]);
    assert_eq!( out[512..520],               [0x39; 8]);
    assert_eq!( read(&volume, 4),            [0x77; 512]);
    assert_eq!(&read(&volume, 7)[..264],    &[0x77; 264]);
}

#[test]
fn corruption_and_rebuild_never_modify_independent_stores() {
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume    = Volume::new(b"fault 3", b"known good", &mut workspace).unwrap();

    for lba in [0, 3, 4, 7, u32::MAX, SECTORS] {
        assert!(volume.write(lba, &[0; 512]).is_err());
    }

    let mut bad = read(&volume, 2);
    bad[26] = 7;
    assert_eq!(volume.write(2, &bad), Err(Error::Protected));
    let mut root = read(&volume, 2);
    file(&mut root[CONFIG_ENTRY..], b"CONFIG  INI", 7, 513);
    volume.write(2, &root).unwrap();

    for next in [0, 2, 7, 15, 0xff7, 0xfff] {
        let mut fat = read(&volume, 1);
        fat12(&mut fat, 7, next);
        volume.write(1, &fat).unwrap();
        let mut out = [0xaa; 1024];
        assert_eq!(volume.candidate(&mut out), Err(Error::Corrupt));
        assert_eq!(out,                        [0xaa; 1024]);
    }

    volume.write(8, &[0x42; 512]).unwrap();
    volume.regenerate();
    assert_eq!( volume.candidate(&mut []), Ok(0));
    assert_eq!( read(&volume, 8),          [0; 512]);
    assert_eq!(&read(&volume, 3)[..7],     b"fault 3");
    assert_eq!(&read(&volume, 4)[..10],    b"known good");
}

#[test]
fn frozen_fat_config_and_profile_commit_only_valid_complete_snapshot() {
    use mountweazle_core::{
        persistence::replacement,
        settings,
        snapshot::{File, ProfileFile, assemble},
    };
    let     limits    = [Some(2..=8), None];
    let     config    =
        b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=p\n";
    let     profile   = b"head_settle_ms=4\n";
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume    = Volume::new(b"M1", b"prior active", &mut workspace).unwrap();
    let mut root      = read(&volume, 2);
    file(
        &mut root[CONFIG_ENTRY..],
        b"CONFIG  INI",
        7,
        config.len() as u32,
    );
    file(
        &mut root[EXTRA_ENTRY..],
        b"P       INI",
        8,
        profile.len() as u32,
    );
    let mut fat = read(&volume, 1);
    fat12(&mut fat, 7, 0xfff);
    fat12(&mut fat, 8, 0xfff);
    volume.write(1, &fat).unwrap();
    volume.write(2, &root).unwrap();

    for (lba, data) in [(8, config.as_slice()), (9, profile.as_slice())] {
        let mut sector = [0; 512];
        sector[..data.len()].copy_from_slice(data);
        volume.write(lba, &sector).unwrap();
    }

    let (mut cfg, mut prof, mut assembly, mut image) =
        ([0; 512], [0; 512], [0; 2030], [0xff; 2048]);
    let len                                          = volume.candidate(&mut cfg).unwrap();
    let plen                                         =
        volume.staged_file(b"P       INI", &mut prof).unwrap();
    let active                                       = [0xff; 2048];
    let set                                          = assemble(
                                                           1,
                                                           File {
                                                               revision: 1,
                                                               bytes   : &cfg[..len],
                                                           },
                                                           &[ProfileFile {
                                                               name: "p",
                                                               file: File {
                                                                   revision: 1,
                                                                   bytes   : &prof[..plen],
                                                               },
                                                           }],
                                                           &mut assembly,
                                                           &limits,
                                                       )
                                                       .unwrap();
    let     change    = replacement([&active, &active], None, &set, &limits, &mut image).unwrap();
    let mut committed = [0xff; 2048];
    committed.copy_from_slice(change.prepared());
    change.verify_before_marker(&committed).unwrap();
    committed[2046..].fill(0);
    change.verify_after_marker(&committed).unwrap();
    assert_eq!(
        settings::recover(&active, &committed, &limits)
            .unwrap()
            .unwrap()
            .0,
        1
    );

    // A duplicate name, protected-cluster alias, or lost chain blocks every
    // import. The independently committed settings remain recoverable.
    for (name, first_cluster) in [
        (b"config  ini", 8),
        (b"BAD     TMP", 2),
        (b"BAD     TMP", 7),
    ] {
        let mut broken = root;
        file(&mut broken[EXTRA_ENTRY + 32..], name, first_cluster, 1);
        volume.write(2, &broken).unwrap();
        assert_eq!(volume.candidate(&mut cfg), Err(Error::Corrupt));
    }

    let mut orphan = root;
    orphan[EXTRA_ENTRY] = 0xe5;
    volume.write(2, &orphan).unwrap();
    assert_eq!(volume.candidate(&mut cfg), Err(Error::Corrupt));
    volume.regenerate();
    assert_eq!(
        settings::recover(&active, &committed, &limits)
            .unwrap()
            .unwrap()
            .0,
        1
    );
}

#[test]
fn all_report_files_are_snapshot_bound_and_sector_protected() {
    use mountweazle_core::diagnostic_fat::{Reports, Workspace};
    let expected: [&[u8]; 8] = [
        b"readme",
        b"candidate invalid",
        b"id=4 partial=0",
        b"status=unknown",
        b"drives=none",
        b"event 7",
        b"",
        b"software-fixture",
    ];
    let reports              = Reports {
        boot_id   : 11,
        generation: 7,
        files     : expected,
    };
    let mut workspace = Workspace::empty();
    let mut volume    =
        Volume::with_reports(b"mounted", b"active", reports, &mut workspace).unwrap();
    let     root      = read(&volume, 2);
    assert_eq!(&root[64..75], b"REPORTS    ");
    let cluster = u16::from_le_bytes([root[90], root[91]]);
    let dir     = u32::from(cluster) + 1;
    let entries = read(&volume, dir);
    assert_eq!(&entries[64..75],              b"SNAPSHOTBIN");
    assert_eq!(&read(&volume, dir + 1)[..12], b"MWS1\x0b\0\0\0\x07\0\0\0");

    for (i, bytes) in expected.iter().enumerate() {
        let entry = &entries[(i + 3) * 32..];
        assert_eq!(entry[11], 1);
        assert_eq!(
            u32::from_le_bytes(entry[28..32].try_into().unwrap()) as usize,
            bytes.len()
        );
        let data = read(&volume, dir + 2 + i as u32);
        assert_eq!(&data[..bytes.len()], *bytes);
        assert_eq!(
            volume.write(dir + 2 + i as u32, &[0x42; 512]),
            Err(Error::Protected)
        );
    }
}

#[test]
fn explicit_live_status_submission_rejects_reordered_stale_and_replayed_files() {
    use mountweazle_core::status_submission::{
        Error as SubmitError, prepare_receipt, stage_status,
    };
    let mut workspace     = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume        = Volume::new(b"boot=7", b"stable", &mut workspace).unwrap();
    let     request       = receipt::REQUEST;
    let     submission    = receipt::submit(7, 1, 9, receipt::INITIAL);
    let     blank         = [0xff; 64];
    let     [left, right] = receipt::provision::<64>([&blank, &blank], receipt::INITIAL);
    let mut root          = read(&volume, 2);
    file(
        &mut root[COMMAND_ENTRY..],
        b"COMMAND INI",
        7,
        request.len() as u32,
    );
    file(
        &mut root[EXTRA_ENTRY..],
        b"SUBMIT  BIN",
        8,
        submission.len() as u32,
    );
    volume.write(2, &root).unwrap();
    let mut fat = read(&volume, 1);
    fat12(&mut fat, 7, 0xfff);
    fat12(&mut fat, 8, 0xfff);
    volume.write(1, &fat).unwrap();
    let mut page = [0; 512];
    page[..submission.len()].copy_from_slice(&submission);
    volume.write(9, &page).unwrap();
    let mut req           = [0; 64];
    let mut trigger       = submission;
    let     erased        = [0xff; 64];
    let mut receipt       = [0; 64];
    let     trigger_len   = volume.staged_file(b"SUBMIT  BIN", &mut trigger).unwrap();
    let     request_bytes = volume.staged_file(b"COMMAND INI", &mut req).unwrap();
    assert_eq!(
        prepare_receipt(
            &req[..request_bytes],
            &trigger[..trigger_len],
            7,
            9,
            [&left, &right],
            &mut receipt
        ),
        Err(SubmitError::Request)
    );
    page.fill(0);
    page[..request.len()].copy_from_slice(request);
    volume.write(8, &page).unwrap();
    let request_bytes = volume.staged_file(b"COMMAND INI", &mut req).unwrap();
    assert_eq!(
        prepare_receipt(
            &req[..request_bytes],
            &trigger,
            7,
            9,
            [&left, &right],
            &mut receipt
        ),
        Ok(0)
    );
    let mut staged = [0; 64];
    assert!(matches!(
        stage_status(&volume, 7, 9, [&erased, &erased], &mut staged),
        Err(SubmitError::Unrecoverable)
    ));
    assert_eq!(read(&volume, 2), root);
    let plan = stage_status(&volume, 7, 9, [&left, &right], &mut staged).unwrap();
    assert_eq!((plan.index, plan.generation), (0, 1));
    assert_eq!(plan.prepared(),               receipt);

    for cut in 0..64 {
        let mut torn = erased;
        torn[..cut].copy_from_slice(&receipt[..cut]);

        if cut == 63 {
            torn[62] = 0;
        }

        assert!(plan.verify_after_marker(&torn).is_err());
    }

    plan.verify_before_marker(&receipt).unwrap();
    let mut committed = receipt;
    committed[62..].fill(0);
    plan.verify_after_marker(&committed).unwrap();
    assert!(matches!(
        stage_status(&volume, 7, 9, [&committed, &right], &mut staged),
        Err(SubmitError::Replay)
    ));
    assert_eq!(
        prepare_receipt(
            &req[..request_bytes],
            &trigger,
            7,
            9,
            [&committed, &right],
            &mut receipt
        ),
        Err(SubmitError::Replay)
    );
    assert_eq!(
        prepare_receipt(
            &req[..request_bytes],
            &trigger,
            8,
            9,
            [&committed, &right],
            &mut receipt
        ),
        Err(SubmitError::Context)
    );
    trigger[20] ^= 1;
    assert_eq!(
        prepare_receipt(
            &req[..request_bytes],
            &trigger,
            7,
            9,
            [&left, &right],
            &mut receipt
        ),
        Err(SubmitError::Integrity)
    );
}

mod device_attempts {
    use super::*;
    use mountweazle_core::{
        device_recovery::{Attempt, DeviceSource, Error as Failure, SUSPENDED, Unavailable},
        diagnostic_fat::Workspace,
        diagnostic_store::{self, Bank},
        record::{MARKER_BYTES, PAGE_BYTES},
        status_submission::{Context, History, history},
    };
    const ERASED    : Bank       = [[0xff; PAGE_BYTES]; 3];
    const EMPTY     : [&Bank; 2] = [&ERASED, &ERASED];
    const NO_HISTORY: [&[u8]; 2] = [&[0xff; 64]; 2];
    struct Fixture(Option<[Context; 2]>);
    impl DeviceSource for Fixture {
        fn take_pair(&mut self) -> Option<[Context; 2]> {
            self.0.take()
        }
    }

    fn source(tag: u8) -> Fixture {
        Fixture(Some([[tag; 16], [tag + 1; 16]]))
    }

    fn save(line: &[u8], prior: Option<&Bank>) -> Bank {
        let mut memory = Workspace::empty();
        let mut volume = Volume::new(SUSPENDED, b"known good", &mut memory).unwrap();
        let mut root   = read(&volume, 2);
        file(
            &mut root[EXTRA_ENTRY..],
            b"CONFIRM TXT",
            7,
            line.len() as u32,
        );
        volume.write(2, &root).unwrap();
        let mut fat = read(&volume, 1);
        fat12(&mut fat, 7, 0xfff);
        volume.write(1, &fat).unwrap();
        let mut data = [0; 512];
        data[..line.len()].copy_from_slice(line);
        volume.write(8, &data).unwrap();
        let mut bank = ERASED;
        diagnostic_store::prepare(
            &volume,
            [prior.unwrap_or(&ERASED), &ERASED],
            prior.map(|_| 1),
            &mut bank,
        )
        .unwrap();
        bank[2][PAGE_BYTES - MARKER_BYTES..].fill(0);
        bank
    }

    #[test]
    fn no_source_preserves_diagnostics_and_does_not_issue_a_prompt() {
        let mut memory = Workspace::empty();
        let     volume = Volume::new(SUSPENDED, b"known good", &mut memory).unwrap();
        assert!(matches!(
            Attempt::start(NO_HISTORY, EMPTY, &mut Unavailable),
            Err(Failure::Source)
        ));
        assert_eq!(&read(&volume, 3)[..SUSPENDED.len()], SUSPENDED);
        assert_eq!(&read(&volume, 4)[..10],              b"known good");

        for bad in [[[0; 16], [1; 16]], [[1; 16], [0xff; 16]], [[7; 16]; 2]] {
            assert!(matches!(
                Attempt::start(NO_HISTORY, EMPTY, &mut Fixture(Some(bad))),
                Err(Failure::Source)
            ));
        }

        let mut one     = source(12);
        let     attempt = Attempt::start(NO_HISTORY, EMPTY, &mut one).unwrap();
        let _ = attempt.prompt();
        assert!(Attempt::start(NO_HISTORY, EMPTY, &mut one).is_err());
        let mut damaged = ERASED;
        damaged[0][0] = 0;
        assert!(matches!(
            Attempt::start(NO_HISTORY, [&damaged, &ERASED], &mut source(2)),
            Err(Failure::Staging)
        ));
    }

    #[test]
    fn file_confirmation_requires_new_durable_bytes_and_fresh_attempt() {
        let     start     = |tag| Attempt::start(NO_HISTORY, EMPTY, &mut source(tag)).unwrap();
        let     attempt   = start(11);
        let     line      = attempt.prompt();
        let     bank      = save(&line, None);
        let mut scratch   = Workspace::empty();
        let mut out       = [0x77; 64];
        let     committed = [&bank, &ERASED];
        assert!(matches!(
            start(31).confirm(committed, &mut scratch, &mut out),
            Err(Failure::Confirmation)
        ));
        let stale = Attempt::start(NO_HISTORY, committed, &mut source(41)).unwrap();
        assert!(matches!(
            stale.confirm(committed, &mut scratch, &mut out),
            Err(Failure::Stale)
        ));
        let     next = Attempt::start(NO_HISTORY, committed, &mut source(51)).unwrap();
        let mut torn = save(&next.prompt(), Some(&bank));
        torn[2][PAGE_BYTES - 1] = 0xff;
        assert!(matches!(
            next.confirm([&bank, &torn], &mut scratch, &mut out),
            Err(Failure::Stale)
        ));

        for cut in 0..line.len() {
            let partial = save(&line[..cut], None);
            assert!(
                start(11)
                    .confirm([&partial, &ERASED], &mut scratch, &mut out)
                    .is_err()
            );
        }

        assert_eq!(out, [0x77; 64]);
        let     action = attempt.confirm(committed, &mut scratch, &mut out).unwrap();
        let mut first  = action.first().prepared().to_vec();
        first[64 - MARKER_BYTES..].fill(0);
        let mut second = [0; 64];
        let     plan   = action.second(&first, &mut second).unwrap();
        assert_eq!(plan.index, 1);
        second[64 - MARKER_BYTES..].fill(0);
        assert_eq!(
            history([&first, &second]),
            History::Ready {
                context: [12; 16],
                last: 0,
                replace: 0
            }
        );
        assert!(matches!(
            Attempt::start([&first, &second], committed, &mut source(11)),
            Err(Failure::State)
        ));
    }
}

#[test]
fn committed_directory_is_the_only_source_for_selected_profiles() {
    use mountweazle_core::{
        diagnostic_fat::Workspace,
        diagnostic_store::{self, Bank},
        record::{MARKER_BYTES, MAX_PAYLOAD, PAGE_BYTES},
        settings::{self, Problem},
        snapshot::{self, StagedError},
    };
    const EMPTY: Bank = [[0xff; PAGE_BYTES]; 3];
    const CONFIG: &[u8] = b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=left\n[drive_b]\nphysical_unit=1\ninstance_id=b\nprofile=right\n";
    const LEFT : &[u8] = b"head_settle_ms=4\n";
    const RIGHT: &[u8] = b"head_settle_ms=6\n";
    let     limits = [Some(2..=5), Some(4..=8)];
    let mut live   = Workspace::empty();
    let mut volume = Volume::new(b"", b"", &mut live).unwrap();
    let mut root   = read(&volume, 2);
    let mut fat    = read(&volume, 1);

    for (offset, name, cluster, data) in [
        (CONFIG_ENTRY,     b"CONFIG  INI", 7u16, CONFIG),
        (EXTRA_ENTRY,      b"LEFT    INI",    8, LEFT),
        (EXTRA_ENTRY + 32, b"RIGHT   INI",    9, RIGHT),
    ] {
        file(&mut root[offset..], name, cluster, data.len() as u32);
        fat12(&mut fat, usize::from(cluster), 0xfff);
        let mut sector = [0; size_of::<Sector>()];
        sector[..data.len()].copy_from_slice(data);
        volume.write(u32::from(cluster) + 1, &sector).unwrap();
    }

    volume.write(1, &fat).unwrap();
    volume.write(2, &root).unwrap();
    let mut first = EMPTY;
    diagnostic_store::prepare(&volume, [&EMPTY; 2], None, &mut first).unwrap();
    first.as_flattened_mut()[size_of::<Bank>() - MARKER_BYTES..].fill(0);
    let mut scratch   = Workspace::empty();
    let mut files     = [0; MAX_PAYLOAD];
    let mut assembled = [0; MAX_PAYLOAD];
    let     names     = ["left", "right"];
    let mut check     = |second: &Bank, expected, stems: &[&str]| {
        snapshot::from_staging(
            [&first, second],
            expected,
            stems,
            &limits,
            &mut scratch,
            &mut files,
            &mut assembled,
        )
        .map(|candidate| {
            candidate
                .drives()
                .map(|drive| drive.unwrap().head_settle_ms)
        })
    };
    assert_eq!(check(&EMPTY, 1, &names), Ok([4, 6]));

    for bad in ["COMMAND", "ACTIVE", "config", "too_long_name", "../a", ""] {
        assert_eq!(check(&EMPTY, 1, &[bad]), Err(StagedError::ProfileName));
    }

    assert_eq!(
        check(&EMPTY, 1, &["left", "missing"]),
        Err(StagedError::Directory(Error::Missing))
    );
    assert_eq!(
        check(&EMPTY, 1, &["left", "LEFT"]),
        Err(StagedError::Bundle(snapshot::Error::File))
    );
    assert!(matches!(
        check(&EMPTY, 1, &["left"]),
        Err(StagedError::Bundle(snapshot::Error::Invalid(
            settings::Invalid {
                problem: Problem::MissingProfile,
                ..
            }
        )))
    ));
    let mut changed = read(&volume, 10);
    changed[RIGHT.len() - 2] = b'9';
    volume.write(10, &changed).unwrap();
    let mut second = EMPTY;
    diagnostic_store::prepare(&volume, [&first, &EMPTY], Some(1), &mut second).unwrap();

    for bytes in 0..MARKER_BYTES {
        second.as_flattened_mut()[size_of::<Bank>() - MARKER_BYTES..][..bytes].fill(0);
        assert_eq!(check(&second, 1, &names), Ok([4, 6]));
        assert_eq!(check(&second, 2, &names), Err(StagedError::Revision));
    }

    second.as_flattened_mut()[size_of::<Bank>() - MARKER_BYTES..].fill(0);
    assert_eq!(check(&second, 1, &names), Err(StagedError::Revision));
    assert!(matches!(
        check(&second, 2, &names),
        Err(StagedError::Bundle(snapshot::Error::Invalid(
            settings::Invalid {
                problem: Problem::OutsideEnvelope,
                ..
            }
        )))
    ));
    // Explicitly select the first committed bank pair for this independent
    // replacement trial. A rejected newer snapshot never requests a fallback.
    let accepted = snapshot::from_staging(
                       [&first, &EMPTY],
                       1,
                       &names,
                       &limits,
                       &mut scratch,
                       &mut files,
                       &mut assembled,
                   )
                   .unwrap();
    check_settings_cut_points(&accepted, &limits);
    check_delayed_activation(&accepted, &limits);
}

fn check_settings_cut_points(
    candidate: &mountweazle_core::settings::Candidate<'_>,
    limits   : &mountweazle_core::settings::Limits,
) {
    use mountweazle_core::{
        persistence::{self, replacement},
        record::{MARKER_BYTES, PAGE_BYTES},
        settings, snapshot,
    };
    const ACTIVE_GENERATION: u32              = 17;
    const ERASED           : [u8; PAGE_BYTES] = [0xff; PAGE_BYTES];
    const MARKER           : usize            = PAGE_BYTES - MARKER_BYTES;
    const FIXTURE_UID      : [u32; 3]         = [1, 2, 3];
    let   prior                               = settings::validate(
        b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=old\n[profile.old]\nhead_settle_ms=3\n",
        limits,
    ).unwrap();
    let mut active = ERASED;
    prior.prepare(&mut active, ACTIVE_GENERATION).unwrap();
    active[MARKER..].fill(0);

    for active_index in 0..2 {
        let mut slots = [ERASED; 2];
        slots[active_index] = active;
        let mut image  = ERASED;
        let     inputs = slots.each_ref().map(|slot| slot.as_slice());
        // The staging generation (1) cannot authorize replacing generation 17.
        assert!(matches!(
            replacement(inputs, Some(1), candidate, limits, &mut image),
            Err(persistence::Error::Stale)
        ));
        assert_eq!(image, ERASED);
        let write = replacement(
                        inputs,
                        Some(ACTIVE_GENERATION),
                        candidate,
                        limits,
                        &mut image,
                    )
                    .unwrap();
        assert_ne!(write.index, active_index);
        let mut durable = ERASED;
        durable.copy_from_slice(write.prepared());
        write.verify_before_marker(&durable).unwrap();
        durable[MARKER..].fill(0);

        // Include odd-byte cuts as a conservative logical model. No physical
        // program granularity or atomicity is assumed.
        for prefix in 0..=PAGE_BYTES {
            slots[write.index][..prefix].copy_from_slice(&durable[..prefix]);
            let complete = prefix == PAGE_BYTES;
            assert_eq!(
                write
                    .verified_settings(slots.each_ref().map(|slot| slot.as_slice()), limits)
                    .is_ok(),
                complete
            );
            assert_eq!(
                write.verify_after_marker(&slots[write.index]).is_ok(),
                complete
            );
            let (generation, recovered) = settings::recover(&slots[0], &slots[1], limits)
                                              .unwrap()
                                              .unwrap();

            if complete {
                assert_eq!( generation, ACTIVE_GENERATION + 1);
                assert_eq!(&recovered,  candidate);
            } else {
                assert_eq!(generation, ACTIVE_GENERATION);
                assert_eq!(recovered,  prior);
            }
        }

        let mut backup  = [0; PAGE_BYTES];
        let     current = slots.each_ref().map(|slot| slot.as_slice());
        let     export  = snapshot::export(current, FIXTURE_UID, limits, &mut backup).unwrap();
        let     reread  = export.to_vec();
        let     origin  = snapshot::verify_readback(export, &reread, limits).unwrap();
        assert_eq!(origin.generation, ACTIVE_GENERATION + 1);
        let imported = snapshot::import_same_controller(&reread, FIXTURE_UID, limits).unwrap();
        assert_eq!(&imported.candidate, candidate);
        assert!(matches!(
            replacement(
                current,
                Some(ACTIVE_GENERATION),
                candidate,
                limits,
                &mut image
            ),
            Err(persistence::Error::Stale)
        ));
    }
}

#[test]
fn rejection_text_is_bounded_printable_and_single_line() {
    use mountweazle_core::{
        diagnostic_fat::Reports,
        diagnostic_store,
        settings::{Invalid, Problem},
        snapshot::{Error as Bundle, StagedError},
    };
    const CONFIG_ERROR_SLOT: usize = 1;
    let mut reports = Reports::default();
    let mut check   = |error: StagedError| {
        reports.set_config_result(Err(&error));
        let text = reports.files[CONFIG_ERROR_SLOT];
        assert!(text.len() > 2 && text.len() <= size_of::<Sector>());
        assert!(text.ends_with(b"\r\n"));
        assert!(
            text[..text.len() - 2]
                .iter()
                .all(|byte| byte.is_ascii_graphic() || *byte == b' ')
        );
    };

    for problem in [
        Problem::OutsideEnvelope,
        Problem::MissingProfile,
        Problem::UnitConflict,
        Problem::InstanceConflict,
        Problem::ProfileLimit,
        Problem::Unsupported,
        Problem::Missing,
        Problem::Duplicate,
        Problem::InvalidValue,
        Problem::Syntax,
        Problem::TooLarge,
    ] {
        check(StagedError::Bundle(Bundle::Invalid(Invalid {
            line: usize::MAX,
            problem,
        })));
    }

    for error in [
        StagedError::Directory(Error::Missing),
        StagedError::Directory(Error::Size),
        StagedError::Directory(Error::Corrupt),
        StagedError::Store(diagnostic_store::Error::Unrecoverable),
        StagedError::Revision,
        StagedError::ProfileName,
        StagedError::Bundle(Bundle::Size),
        StagedError::Bundle(Bundle::File),
    ] {
        check(error);
    }
}

#[test]
fn generated_label_is_unique_protected_and_survives_rebuild() {
    use diagnostic_root::{ENTRY_BYTES, LABEL_ENTRY};
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume    = Volume::new(b"status", b"active", &mut workspace).unwrap();

    for _ in 0..2 {
        assert_eq!(&read(&volume, 0)[43..54], b"MOUNTWEAZLE");
        let root  =  read(&volume, 2);
        let label = &root[LABEL_ENTRY..CONFIG_ENTRY];
        assert_eq!(&label[..12],  b"MOUNTWEAZLE\x08");
        assert_eq!(&label[26..], &[0; 6]);
        let mut changed = root;
        changed[LABEL_ENTRY] = 0xe5;
        assert_eq!(volume.write(2, &changed), Err(Error::Protected));
        changed = root;
        changed[EXTRA_ENTRY..EXTRA_ENTRY + ENTRY_BYTES].copy_from_slice(label);
        assert_eq!(volume.write(2, &changed), Err(Error::Protected));
        assert_eq!(read(&volume, 2),          root);
        volume.regenerate();
    }
}

#[test]
fn windows_coalesced_access_dates_never_change_generated_entries() {
    use diagnostic_root::ENTRY_BYTES;
    const ROOT        : u32   =  2;
    const REPORTS     : u32   = 16;
    const LAST_ACCESS : usize = 18;
    const EDITOR_ENTRY: usize = 7 * ENTRY_BYTES;
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume    = Volume::new(b"status", b"active", &mut workspace).unwrap();

    for (lba, protected) in [(ROOT, CONFIG_ENTRY), (REPORTS, 512)] {
        let original = read(&volume, lba);

        for offset in 0..protected {
            let mut request = original;
            request[offset] ^= 1;
            let attribute = original[offset / ENTRY_BYTES * ENTRY_BYTES + 11];
            let date_only =
                attribute == 1 && (LAST_ACCESS..LAST_ACCESS + 2).contains(&(offset % ENTRY_BYTES));
            assert_eq!(
                volume.write(lba, &request),
                if date_only {
                    Ok(())
                } else {
                    Err(Error::Protected)
                }
            );
            assert_eq!(read(&volume, lba), original);
        }
    }

    let     original = read(&volume, ROOT);
    let mut proposed = original;

    for index in [0, 1, 4, 5, 6] {
        let offset = index * ENTRY_BYTES + LAST_ACCESS;
        proposed[offset..offset + 2].copy_from_slice(&0x5d95_u16.to_le_bytes());
    }

    file(&mut proposed[EXTRA_ENTRY..],  b"BENCH   INI", 0, 0);
    file(&mut proposed[EDITOR_ENTRY..], b"EDITTESTTMP", 0, 0);
    volume.write(ROOT, &proposed).unwrap();
    let stored = read(&volume, ROOT);
    assert_eq!(&stored[..CONFIG_ENTRY], &original[..CONFIG_ENTRY]);
    assert_eq!(&stored[CONFIG_ENTRY..], &proposed[CONFIG_ENTRY..]);
    proposed[0] ^= 1;
    proposed[EDITOR_ENTRY] = 0xe5;
    assert_eq!(volume.write(ROOT, &proposed), Err(Error::Protected));
    assert_eq!(read(&volume, ROOT),           stored);
}

#[test]
fn frozen_windows_index_is_removed_only_when_isolated_and_complete() {
    use mountweazle_core::diagnostic_fat::Workspace;
    const ENTRY  : usize = diagnostic_root::ENTRY_BYTES;
    const FIRST  : usize = EXTRA_ENTRY;
    const SHORT  : usize = FIRST + 2 * ENTRY;
    const DIR_LBA: u32   = 11;
    // Independently constructed UTF-16 entries with observed alias checksums.
    fn names(bytes: &mut [u8], text: &str, checksum: u8) {
        let mut chars = text
                            .encode_utf16()
                            .chain([0])
                            .chain(std::iter::repeat(u16::MAX));

        for (slot, ordinal) in [(1, 1), (0, 0x42)] {
            let entry = &mut bytes[slot * ENTRY..];
            entry[0]  = ordinal;
            entry[11] = 15;
            entry[13] = checksum;

            for offset in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30] {
                entry[offset..offset + 2].copy_from_slice(&chars.next().unwrap().to_le_bytes());
            }
        }
    }
    let mut memory         = Workspace::empty();
    let mut volume         = Volume::new(b"status", b"active", &mut memory).unwrap();
    let     clean : Vec<_> = (0..SECTORS).map(|lba| read(&volume, lba)).collect();
    assert_eq!(
        volume.normalize_editor_stage(&[b"CONFIG  INI", b"COMMAND INI"]),
        Ok(false)
    );
    let mut unknown = read(&volume, 2);
    file(&mut unknown[FIRST..], b"OTHER   TXT", 0, 0);
    volume.write(2, &unknown).unwrap();
    assert_eq!(
        volume.normalize_editor_stage(&[b"CONFIG  INI", b"COMMAND INI"]),
        Err(Error::Corrupt)
    );
    assert_eq!(read(&volume, 2), unknown);
    unknown[FIRST] = 0xe5;
    volume.write(2, &unknown).unwrap();
    volume.write(8, &[0x33; 512]).unwrap();
    assert_eq!(
        volume.normalize_editor_stage(&[b"CONFIG  INI", b"COMMAND INI"]),
        Ok(false)
    );
    assert_eq!( read(&volume, 8),                            [0; 512]);
    assert_eq!(&read(&volume, 2)[FIRST + 1..FIRST + ENTRY], &[0; ENTRY - 1]);
    volume.regenerate();
    let mut fat = read(&volume, 1);

    for cluster in 10..=12 {
        fat12(&mut fat, cluster, 0xfff);
    }

    let mut root = read(&volume, 2);
    names(&mut root[FIRST..], "System Volume Information", 0x72);
    file(&mut root[SHORT..], b"SYSTEM~1   ", 10, 0);
    root[SHORT + 11] = 0x16;
    let mut directory = [0; 512];

    for (slot, name, cluster) in [(0, b".          ", 10), (1, b"..         ", 0)] {
        file(&mut directory[slot * ENTRY..], name, cluster, 0);
        directory[slot * ENTRY + 11] = 16;
    }

    names(&mut directory[2 * ENTRY..], "IndexerVolumeGuid", 0xff);
    file(&mut directory[4 * ENTRY..], b"INDEXE~1   ", 11, 76);
    names(&mut directory[5 * ENTRY..], "WPSettings.dat", 0xce);
    file(&mut directory[7 * ENTRY..], b"WPSETT~1DAT", 12, 12);
    let mut reversed = directory;
    reversed[2 * ENTRY..8 * ENTRY].rotate_left(3 * ENTRY);

    for directory in [directory, reversed] {
        for lba in [DIR_LBA + 1, DIR_LBA + 2] {
            volume.write(lba, &[0x77; 512]).unwrap();
        }

        for (lba, offset, value) in [
            (2,       FIRST + 13,         0),
            (2,       FIRST + 1,          0),
            (2,       SHORT + 26,         2),
            (2,       SHORT + ENTRY,      1),
            (DIR_LBA, 26,                11),
            (DIR_LBA, 2 * ENTRY + 11,     0),
            (DIR_LBA, 4 * ENTRY + 26,    10),
            (DIR_LBA, 7 * ENTRY + 26,    15),
            (DIR_LBA, 8 * ENTRY,          1),
            (1,       15,                 0),
            (2,       CONFIG_ENTRY + 26, 11),
        ] {
            for (sector, mut bytes) in [(1, fat), (2, root), (DIR_LBA, directory)] {
                if sector == lba {
                    bytes[offset] = value;

                    if offset == CONFIG_ENTRY + 26 {
                        bytes[CONFIG_ENTRY + 28] = 1;
                    }
                }

                volume.write(sector, &bytes).unwrap();
            }

            let before: Vec<_> = (0..SECTORS).map(|sector| read(&volume, sector)).collect();
            assert_eq!(
                volume.normalize_editor_stage(&[b"CONFIG  INI", b"COMMAND INI"]),
                Err(Error::Corrupt)
            );

            for sector in 0..SECTORS {
                assert_eq!(read(&volume, sector), before[sector as usize]);
            }
        }

        volume.write(2, &root).unwrap();

        for source in [2, 5] {
            let mut duplicate = directory;
            let     target    = if source == 2 { 5 } else { 2 };
            duplicate.copy_within(source * ENTRY..(source + 3) * ENTRY, target * ENTRY);
            // Duplicate the name without sharing the data cluster.
            let cluster = (target + 2) * ENTRY + 26;
            duplicate[cluster..cluster + 2].copy_from_slice(&directory[cluster..cluster + 2]);
            volume.write(DIR_LBA, &duplicate).unwrap();
            assert_eq!(
                volume.normalize_editor_stage(&[b"CONFIG  INI", b"COMMAND INI"]),
                Err(Error::Corrupt)
            );
            assert_eq!(read(&volume, DIR_LBA), duplicate);
            assert_eq!(read(&volume, 1),       fat);
            assert_eq!(read(&volume, 2),       root);
        }

        volume.write(DIR_LBA, &directory).unwrap();
        assert_eq!(
            volume.normalize_editor_stage(&[b"CONFIG  INI", b"COMMAND INI"]),
            Ok(true)
        );

        for sector in 0..SECTORS {
            assert_eq!(read(&volume, sector), clean[sector as usize]);
        }
    }
}

#[test]
fn editor_seal_excludes_slack_and_unreachable_directory_bytes() {
    let mut memory = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume = Volume::new(b"", b"", &mut memory).unwrap();
    let mut root   = read(&volume, 2);
    file(&mut root[CONFIG_ENTRY..], b"CONFIG  INI", 7, 513);
    root[500] = 0x77;
    volume.write(2, &root).unwrap();
    let mut fat = read(&volume, 1);
    fat12(&mut fat,  7, 12);
    fat12(&mut fat, 12, 0xfff);
    volume.write(1, &fat).unwrap();
    volume.write(8, &[0x11; 512]).unwrap();
    volume.write(13, &[0x22; 512]).unwrap();
    assert_eq!(
        volume.normalize_editor_stage(&[b"CONFIG  INI", b"COMMAND INI"]),
        Ok(false)
    );
    assert_eq!(read(&volume, 2)[500], 0);
    assert_eq!(read(&volume, 8),      [0x11; 512]);
    let last = read(&volume, 13);
    assert_eq!( last[0],    0x22);
    assert_eq!(&last[1..], &[0; 511]);
}

#[test]
fn report_limits_and_protected_allocations_survive_empty_snapshot() {
    use mountweazle_core::{
        diagnostic_fat::{Reports, Workspace},
        record::MAX_PAYLOAD,
    };
    let mut workspace = Workspace::empty();
    let     oversized = [0; size_of::<Sector>() + 1];
    let mut reports   = Reports::default();
    reports.files[0] = &oversized;
    assert!(matches!(
        Volume::with_reports(b"", b"", reports, &mut workspace),
        Err(Error::Size)
    ));
    assert!(matches!(
        Volume::new(&oversized, b"", &mut workspace),
        Err(Error::Size)
    ));
    assert!(matches!(
        Volume::new(b"", &[0; MAX_PAYLOAD + 1], &mut workspace),
        Err(Error::Size)
    ));
    let mut volume = Volume::with_reports(b"", b"", Reports::default(), &mut workspace).unwrap();
    let     root   = read(&volume, 2);

    for entry in root
        .as_chunks::<{ diagnostic_root::ENTRY_BYTES }>()
        .0
        .iter()
        .take(2)
    {
        assert_eq!(entry[26..], [0; 6]);
    }

    let     report   = 2 * diagnostic_root::ENTRY_BYTES + 26;
    let     cluster  = u16::from_le_bytes([root[report], root[report + 1]]);
    let     original = read(&volume, 1);
    let mut reserved = original;
    reserved[0] ^= 1;
    let mut changed = original;
    fat12(&mut changed, usize::from(cluster), 0);

    for request in [reserved, changed] {
        assert_eq!(volume.write(1, &request), Err(Error::Protected));
        assert_eq!(read(&volume, 1),          original);
    }
}

#[test]
fn staged_files_cannot_shadow_generated_names_or_use_non_file_entries() {
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume    = Volume::new(b"", b"", &mut workspace).unwrap();

    for alias in [b"reports    ", b"active  ini", b"status  txt"] {
        let mut root = read(&volume, 2);
        file(&mut root[EXTRA_ENTRY..], alias, 0, 0);
        volume.write(2, &root).unwrap();
        assert_eq!(volume.candidate(&mut []), Err(Error::Corrupt));
    }

    for (field, value) in [(11, 0x10), (20, 1)] {
        let mut root = read(&volume, 2);
        file(&mut root[EXTRA_ENTRY..], b"SAVE    TMP", 0, 0);
        root[EXTRA_ENTRY + field] = value;
        volume.write(2, &root).unwrap();
        assert_eq!(volume.candidate(&mut []), Err(Error::Corrupt));
    }
}

#[test]
fn two_sector_replacement_at_zero_one_and_two_free_clusters() {
    const FIRST            : usize =  7;
    const LAST             : usize = 14;
    const SECTOR_BYTES     : usize = size_of::<Sector>();
    const REPLACEMENT_BYTES: usize = SECTOR_BYTES + 1;

    for free in 0..=2 {
        let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
        let mut volume    = Volume::new(b"ok", b"original", &mut workspace).unwrap();
        let mut root      = read(&volume, 2);
        let mut fat       = read(&volume, 1);
        // One old profile and a filler leave only the final clusters free.
        file(&mut root[CONFIG_ENTRY..], b"CONFIG  INI", FIRST as u16, 1);
        let last_used = LAST - free;
        file(
            &mut root[EXTRA_ENTRY..],
            b"HOLD    TMP",
            (FIRST + 1) as u16,
            ((last_used - FIRST) * SECTOR_BYTES) as u32,
        );

        for cluster in FIRST..=last_used {
            let terminal = cluster == FIRST || cluster == last_used;
            fat12(
                &mut fat,
                cluster,
                if terminal {
                    0xfff
                } else {
                    (cluster + 1) as u16
                },
            );
        }

        volume.write(1, &fat).unwrap();
        volume.write(2, &root).unwrap();
        volume
            .write((FIRST + 1) as u32, &[1; SECTOR_BYTES])
            .unwrap();
        let mut bytes = [0; REPLACEMENT_BYTES];
        assert_eq!(volume.candidate(&mut bytes), Ok(1));
        assert_eq!(bytes[0],                     1);
        let mut pending = fat;

        for cluster in last_used + 1..=LAST {
            volume
                .write((cluster + 1) as u32, &[2; SECTOR_BYTES])
                .unwrap();
            fat12(
                &mut pending,
                cluster,
                if cluster == LAST { 0xfff } else { LAST as u16 },
            );
        }

        volume.write(1, &pending).unwrap();

        if free > 0 {
            assert_eq!(volume.candidate(&mut bytes), Err(Error::Corrupt));
        }

        let mut replaced = root;
        file(
            &mut replaced[CONFIG_ENTRY..],
            b"CONFIG  INI",
            (LAST - 1) as u16,
            REPLACEMENT_BYTES as u32,
        );
        volume.write(2, &replaced).unwrap();
        fat12(&mut pending, FIRST, 0);
        volume.write(1, &pending).unwrap();

        if free < 2 {
            assert_eq!(volume.candidate(&mut bytes), Err(Error::Corrupt));
            // Replay the editor's rollback. The controller never activates RAM edits.
            volume.write(1, &fat).unwrap();
            volume.write(2, &root).unwrap();
            assert_eq!(volume.candidate(&mut bytes), Ok(1));
            assert_eq!(bytes[0],                     1);
        } else {
            assert_eq!(volume.candidate(&mut bytes), Ok(REPLACEMENT_BYTES));
            assert_eq!(bytes,                        [2; REPLACEMENT_BYTES]);
        }

        assert_eq!(&read(&volume, 4)[..8], b"original");
    }
}

// The staging generation, active settings generation and journal epoch are
// independent. Reuse the same controller across cancellation and log writes.
fn check_delayed_activation(
    candidate: &mountweazle_core::settings::Candidate<'_>,
    limits   : &mountweazle_core::settings::Limits,
) {
    use mountweazle_core::{
        events::{Event, Kind, Queue},
        persistence::{Commit, Controller, Error, Progress, journal_batch, replacement},
        record::{MARKER_BYTES, PAGE_BYTES},
        settings,
    };
    const MARKER    : usize            = PAGE_BYTES - MARKER_BYTES;
    const EMPTY_PAGE: [u8; PAGE_BYTES] = [0xff; PAGE_BYTES];
    const ACTIVE    : u32              = 17;
    let prior=settings::validate(
        b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=old\n[profile.old]\nhead_settle_ms=3\n",
        limits,
    ).unwrap();
    let mut active = EMPTY_PAGE;
    prior.prepare(&mut active, ACTIVE).unwrap();
    active[MARKER..].fill(0);

    for marker_durable in [false, true] {
        let mut controller = Controller::default();
        let mut scratch    = EMPTY_PAGE;
        let mut inactive   = EMPTY_PAGE;
        let mut queue      = Queue::<2>::default();
        let     plan       = replacement(
                                 [&active, &inactive],
                                 Some(ACTIVE),
                                 candidate,
                                 limits,
                                 &mut scratch,
                             )
                             .unwrap();
        assert_eq!(plan.index, 1);

        let late = {
            let (mut commit, body) = Commit::begin(&mut controller, plan).unwrap();
            inactive.copy_from_slice(commit.plan().prepared());
            assert_eq!(commit.observe(body, 1, None), Progress::Waiting);
            assert!(queue.push(Event {
                boot_id: 1,
                sequence: 1,
                uptime_us: 1,
                kind: Kind::SettingsValidated
            }));
            let Progress::ProgramMarker(marker) = commit.observe(body, 1, Some(Ok(&inactive)))
            else {
                panic!("missing marker ticket");
            };

            if marker_durable {
                inactive[MARKER..].fill(0);
            }

            commit.cancel();
            assert!(!commit.drain_cancelled(false));
            assert!(commit.drain_cancelled(true));
            marker
        };

        // A delayed settings callback must neither publish a journal page
        // nor remove the queued event. Only verified log readback releases it.
        let mut payload        = EMPTY_PAGE;
        let     (batch, count) = journal_batch(
                                     &[&EMPTY_PAGE, &EMPTY_PAGE],
                                     &queue,
                                     &mut payload,
                                     &mut scratch,
                                 )
                                 .unwrap();
        assert_eq!(count, 1);
        let     index = batch.index;
        let mut page  = EMPTY_PAGE;

        {
            let (mut commit, body) = Commit::begin(&mut controller, batch).unwrap();
            page.copy_from_slice(commit.plan().prepared());
            assert_eq!(
                commit.observe(late, index, Some(Ok(&inactive))),
                Progress::Waiting
            );
            let Progress::ProgramMarker(marker) = commit.observe(body, index, Some(Ok(&page)))
            else {
                panic!("missing journal ticket");
            };
            page[MARKER..].fill(0);
            assert_eq!(
                commit.observe(late, index, Some(Ok(&page))),
                Progress::Waiting
            );
            assert_eq!(
                commit.observe(marker, index, Some(Ok(&page))),
                Progress::Verified
            );
        }

        assert_eq!(queue.pop().unwrap().kind, Kind::SettingsValidated);
        let (generation, recovered) = settings::recover(&active, &inactive, limits)
                                          .unwrap()
                                          .unwrap();

        if marker_durable {
            assert_eq!( generation, ACTIVE + 1);
            assert_eq!(&recovered,  candidate);
            assert!(matches!(
                replacement(
                    [&active, &inactive],
                    Some(ACTIVE),
                    candidate,
                    limits,
                    &mut scratch
                ),
                Err(Error::Stale)
            ));
        } else {
            assert_eq!(generation, ACTIVE);
            assert_eq!(recovered,  prior);
        }
    }
}
