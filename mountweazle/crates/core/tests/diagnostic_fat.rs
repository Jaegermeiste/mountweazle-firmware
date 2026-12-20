// SPDX-License-Identifier: MIT
use mountweazle_core::diagnostic_fat::{Error, SECTORS, Sector, Volume};

fn read(v: &Volume<'_>, lba: u32) -> Sector {
    let mut b = [0; 512];
    v.read(lba, &mut b).unwrap();
    b
}
fn fat12(b: &mut Sector, c: usize, n: u16) {
    let at = c * 3 / 2;
    if c.is_multiple_of(2) {
        b[at] = n as u8;
        b[at + 1] = (b[at + 1] & 0xf0) | ((n >> 8) as u8);
    } else {
        b[at] = (b[at] & 0xf) | ((n << 4) as u8);
        b[at + 1] = (n >> 4) as u8;
    }
}
fn file(d: &mut [u8], name: &[u8; 11], first: u16, size: u32) {
    d[..32].fill(0);
    d[..11].copy_from_slice(name);
    d[11] = 0x20;
    d[26..28].copy_from_slice(&first.to_le_bytes());
    d[28..32].copy_from_slice(&size.to_le_bytes());
}

#[path = "support/receipt.rs"]
mod receipt;
#[test]
fn editor_temp_rename_across_sectors_preserves_frozen_active() {
    let active = [0x77; 1800];
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut v = Volume::new(b"generation=7", &active, &mut workspace).unwrap();
    let boot = read(&v, 0);
    assert_eq!(u16::from_le_bytes([boot[19], boot[20]]) as u32, SECTORS);
    let mut root = read(&v, 2);
    file(&mut root[160..], b"SAVE    TMP", 7, 520);
    v.write(2, &root).unwrap();
    v.write(8, &[0x51; 512]).unwrap();
    v.write(10, &[0x39; 512]).unwrap();
    let mut fat = read(&v, 1);
    fat12(&mut fat, 7, 9);
    fat12(&mut fat, 9, 0xfff);
    v.write(1, &fat).unwrap();
    let mut out = [0; 600];
    assert_eq!(v.candidate(&mut out), Ok(0));
    root[96] = 0xe5;
    root[160..171].copy_from_slice(b"CONFIG  INI");
    v.write(2, &root).unwrap();
    assert_eq!(v.candidate(&mut out), Ok(520));
    assert_eq!(out[..512], [0x51; 512]);
    assert_eq!(out[512..520], [0x39; 8]);
    assert_eq!(read(&v, 4), [0x77; 512]);
    assert_eq!(&read(&v, 7)[..264], &[0x77; 264]);
}
#[test]
fn corruption_and_rebuild_never_modify_independent_stores() {
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut v = Volume::new(b"fault 3", b"known good", &mut workspace).unwrap();
    for lba in [0, 3, 4, 7, u32::MAX, SECTORS] {
        assert!(v.write(lba, &[0; 512]).is_err());
    }
    let mut bad = read(&v, 2);
    bad[26] = 7;
    assert_eq!(v.write(2, &bad), Err(Error::Protected));
    let mut root = read(&v, 2);
    file(&mut root[96..], b"CONFIG  INI", 7, 513);
    v.write(2, &root).unwrap();
    for next in [0, 2, 7, 15, 0xff7, 0xfff] {
        let mut fat = read(&v, 1);
        fat12(&mut fat, 7, next);
        v.write(1, &fat).unwrap();
        let mut out = [0xaa; 1024];
        assert_eq!(v.candidate(&mut out), Err(Error::Corrupt));
        assert_eq!(out, [0xaa; 1024]);
    }
    v.write(8, &[0x42; 512]).unwrap();
    v.regenerate();
    assert_eq!(v.candidate(&mut []), Ok(0));
    assert_eq!(read(&v, 8), [0; 512]);
    assert_eq!(&read(&v, 3)[..7], b"fault 3");
    assert_eq!(&read(&v, 4)[..10], b"known good");
}

#[test]
fn frozen_fat_config_and_profile_commit_only_valid_complete_snapshot() {
    use mountweazle_core::{
        persistence::replacement,
        settings,
        snapshot::{File, ProfileFile, assemble},
    };
    let limits = [Some(2..=8), None];
    let config =
        b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=p\n";
    let profile = b"head_settle_ms=4\n";
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut v = Volume::new(b"M1", b"prior active", &mut workspace).unwrap();
    let mut root = read(&v, 2);
    file(&mut root[96..], b"CONFIG  INI", 7, config.len() as u32);
    file(&mut root[160..], b"P       INI", 8, profile.len() as u32);
    let mut fat = read(&v, 1);
    fat12(&mut fat, 7, 0xfff);
    fat12(&mut fat, 8, 0xfff);
    v.write(1, &fat).unwrap();
    v.write(2, &root).unwrap();
    for (lba, data) in [(8, config.as_slice()), (9, profile.as_slice())] {
        let mut sector = [0; 512];
        sector[..data.len()].copy_from_slice(data);
        v.write(lba, &sector).unwrap();
    }
    let (mut cfg, mut prof, mut assembly, mut image) =
        ([0; 512], [0; 512], [0; 2030], [0xff; 2048]);
    let len = v.candidate(&mut cfg).unwrap();
    let plen = v.staged_file(b"P       INI", &mut prof).unwrap();
    let active = [0xff; 2048];
    let set = assemble(
        1,
        File {
            revision: 1,
            bytes: &cfg[..len],
        },
        &[ProfileFile {
            name: "p",
            file: File {
                revision: 1,
                bytes: &prof[..plen],
            },
        }],
        &mut assembly,
        &limits,
    )
    .unwrap();
    let change = replacement([&active, &active], None, &set, &limits, &mut image).unwrap();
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
    for (name, c) in [
        (b"config  ini", 8),
        (b"BAD     TMP", 2),
        (b"BAD     TMP", 7),
    ] {
        let mut broken = root;
        file(&mut broken[192..], name, c, 1);
        v.write(2, &broken).unwrap();
        assert_eq!(v.candidate(&mut cfg), Err(Error::Corrupt));
    }
    let mut orphan = root;
    orphan[160] = 0xe5;
    v.write(2, &orphan).unwrap();
    assert_eq!(v.candidate(&mut cfg), Err(Error::Corrupt));
    v.regenerate();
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
    let reports = Reports {
        boot_id: 11,
        generation: 7,
        files: expected,
    };
    let mut workspace = Workspace::empty();
    let mut volume = Volume::with_reports(b"mounted", b"active", reports, &mut workspace).unwrap();
    let root = read(&volume, 2);
    assert_eq!(&root[64..75], b"REPORTS    ");
    let cluster = u16::from_le_bytes([root[90], root[91]]);
    let dir = u32::from(cluster) + 1;
    let entries = read(&volume, dir);
    assert_eq!(&entries[64..75], b"SNAPSHOTBIN");
    assert_eq!(&read(&volume, dir + 1)[..12], b"MWS1\x0b\0\0\0\x07\0\0\0");
    for (i, bytes) in expected.iter().enumerate() {
        let e = &entries[(i + 3) * 32..];
        assert_eq!(e[11], 1);
        assert_eq!(
            u32::from_le_bytes(e[28..32].try_into().unwrap()) as usize,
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
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut v = Volume::new(b"boot=7", b"stable", &mut workspace).unwrap();
    let request = receipt::REQUEST;
    let submission = receipt::submit(7, 1, 9, receipt::INITIAL);
    let blank = [0xff; 64];
    let [left, right] = receipt::provision::<64>([&blank, &blank], receipt::INITIAL);
    let mut root = read(&v, 2);
    file(&mut root[128..], b"COMMAND INI", 7, request.len() as u32);
    file(&mut root[160..], b"SUBMIT  BIN", 8, submission.len() as u32);
    v.write(2, &root).unwrap();
    let mut fat = read(&v, 1);
    fat12(&mut fat, 7, 0xfff);
    fat12(&mut fat, 8, 0xfff);
    v.write(1, &fat).unwrap();
    let mut page = [0; 512];
    page[..submission.len()].copy_from_slice(&submission);
    v.write(9, &page).unwrap();
    let mut req = [0; 64];
    let mut trigger = submission;
    let erased = [0xff; 64];
    let mut receipt = [0; 64];
    let trigger_len = v.staged_file(b"SUBMIT  BIN", &mut trigger).unwrap();
    let n = v.staged_file(b"COMMAND INI", &mut req).unwrap();
    assert_eq!(
        prepare_receipt(
            &req[..n],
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
    v.write(8, &page).unwrap();
    let n = v.staged_file(b"COMMAND INI", &mut req).unwrap();
    assert_eq!(
        prepare_receipt(&req[..n], &trigger, 7, 9, [&left, &right], &mut receipt),
        Ok(0)
    );
    let mut staged = [0; 64];
    assert!(matches!(
        stage_status(&v, 7, 9, [&erased, &erased], &mut staged),
        Err(SubmitError::Unrecoverable)
    ));
    assert_eq!(read(&v, 2), root);
    let plan = stage_status(&v, 7, 9, [&left, &right], &mut staged).unwrap();
    assert_eq!((plan.index, plan.generation), (0, 1));
    assert_eq!(plan.prepared(), receipt);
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
        stage_status(&v, 7, 9, [&committed, &right], &mut staged),
        Err(SubmitError::Replay)
    ));
    assert_eq!(
        prepare_receipt(
            &req[..n],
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
            &req[..n],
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
        prepare_receipt(&req[..n], &trigger, 7, 9, [&left, &right], &mut receipt),
        Err(SubmitError::Integrity)
    );
}
