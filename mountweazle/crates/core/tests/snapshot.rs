// SPDX-License-Identifier: MIT
use mountweazle_core::{
    settings::{self, Limits},
    snapshot::*,
};
const CFG: &[u8] =
    b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=test\nprofile=p";
const LIMIT: Limits = [Some(8..=20), None];
fn file(bytes: &[u8]) -> File<'_> {
    File { revision: 7, bytes }
}
fn profile(bytes: &[u8]) -> ProfileFile<'_> {
    ProfileFile {
        name: "p",
        file: file(bytes),
    }
}
fn committed(generation: u32) -> [u8; 256] {
    let mut scratch = [0; 256];
    let candidate = assemble(
        7,
        file(CFG),
        &[profile(b"head_settle_ms=12")],
        &mut scratch,
        &LIMIT,
    )
    .unwrap();
    let mut slot = [0xff; 256];
    candidate.prepare(&mut slot, generation).unwrap();
    slot[254..].fill(0);
    slot
}
#[test]
fn isolated_files_and_directory_revisions() {
    let mut scratch = [0; 256];
    let p = profile(b"head_settle_ms=12");
    assert_eq!(
        assemble(7, file(CFG), &[], &mut scratch, &LIMIT).unwrap_err(),
        Error::Invalid(settings::Invalid {
            line: 3,
            problem: settings::Problem::MissingProfile
        })
    );
    for item in [
        ProfileFile { name: "../p", ..p },
        profile(b"[drive_b]\nphysical_unit=1"),
        profile(b"[profile.p]\nhead_settle_ms=12"),
    ] {
        assert_eq!(
            assemble(7, file(CFG), &[item], &mut scratch, &LIMIT).unwrap_err(),
            Error::File
        );
    }
    assert_eq!(
        assemble(8, file(CFG), &[p], &mut scratch, &LIMIT).unwrap_err(),
        Error::Revision
    );
    assert_eq!(
        assemble(
            7,
            file(CFG),
            &[ProfileFile {
                file: File {
                    revision: 8,
                    ..p.file
                },
                ..p
            }],
            &mut scratch,
            &LIMIT
        )
        .unwrap_err(),
        Error::Revision
    );
    assert_eq!(
        assemble(7, file(CFG), &[p], &mut scratch[..20], &LIMIT).unwrap_err(),
        Error::Size
    );
    assert!(assemble(7, file(CFG), &[p, p], &mut scratch, &LIMIT).is_err());
    assert_eq!(
        assemble(7, file(b"[profile.p]"), &[], &mut scratch, &LIMIT).unwrap_err(),
        Error::File
    );
}
#[test]
fn backup_round_trip_file_readback_and_portable_destination_generation() {
    let a = committed(42);
    let empty = [0xff; 256];
    let mut scratch = [0; 512];
    let image = export([&a, &empty], [7; 12], &LIMIT, &mut scratch).unwrap();
    let path = std::env::temp_dir().join(format!("mw-backup-{}", std::process::id()));
    let mut f = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut f, image).unwrap();
    f.sync_all().unwrap();
    drop(f);
    let copy = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let origin = verify_readback(image, &copy, &LIMIT).unwrap();
    assert_eq!(
        origin,
        Origin {
            controller: [7; 12],
            generation: 42
        }
    );
    let imported = import(&copy, &LIMIT).unwrap();
    let mut dest = empty;
    imported.candidate.prepare(&mut dest, 3).unwrap();
    dest[254..].fill(0);
    let (destination_generation, set) = settings::recover(&dest, &empty, &LIMIT).unwrap().unwrap();
    assert_eq!(destination_generation, 3);
    assert_eq!(set.drives(), imported.candidate.drives());
    let mut buffer = [0; 512];
    let fresh = export([&committed(43), &a], [7; 12], &LIMIT, &mut buffer).unwrap();
    assert_eq!(verify_readback(fresh, &copy, &LIMIT), Err(Error::Readback));
    assert!(matches!(
        import(&copy, &[Some(13..=20), None]),
        Err(Error::Invalid(_))
    ));
    for end in 0..copy.len() {
        assert!(import(&copy[..end], &LIMIT).is_err());
    }
    for i in 0..copy.len() {
        let mut changed = copy.clone();
        changed[i] ^= 1;
        assert!(import(&changed, &LIMIT).is_err());
    }
    let mut extended = copy.clone();
    extended.push(0);
    assert!(import(&extended, &LIMIT).is_err());
    assert_eq!(
        export([&empty, &empty], [0; 12], &LIMIT, &mut buffer),
        Err(Error::NoActiveSet)
    );
}

#[test]
fn previous_settings_slot_is_exportable_and_origin_is_independent_of_settings() {
    // Prior MWCF v1 layout. Header and checksum are independent wire fixtures.
    let cfg = [CFG, b"\n[profile.p]\nhead_settle_ms=12"].concat();
    let mut slot = [0xff; 256];
    slot[..12].copy_from_slice(&[
        b'M',
        b'W',
        b'C',
        b'F',
        1,
        0,
        cfg.len() as u8,
        0,
        42,
        0,
        0,
        0,
    ]);
    slot[12..12 + cfg.len()].copy_from_slice(&cfg);
    slot[250..254].copy_from_slice(&0x205ac4bbu32.to_le_bytes());
    slot[254..].fill(0);
    let erased = [0xff; 256];
    let mut out_a = [0; 256];
    let mut out_b = [0; 256];
    let a = export([&slot, &erased], [1; 12], &LIMIT, &mut out_a).unwrap();
    let b = export([&slot, &erased], [2; 12], &LIMIT, &mut out_b).unwrap();
    assert_eq!(
        import(a, &LIMIT).unwrap().candidate.drives(),
        import(b, &LIMIT).unwrap().candidate.drives()
    );
    assert_eq!(verify_readback(b, a, &LIMIT), Err(Error::Readback));
    assert!(matches!(import(&slot, &LIMIT), Err(Error::Format)));
    assert!(matches!(
        import(&[1, 4, 7, 0, 0, 0, 2, 1], &LIMIT),
        Err(Error::Format)
    )); // M0 simulation tuple
}

#[test]
fn separate_profile_replacement_is_visible_as_one_directory_revision() {
    let cfg = [
        CFG,
        b"\n[drive_b]\nphysical_unit=1\ninstance_id=second\nprofile=q",
    ]
    .concat();
    let p = profile(b"head_settle_ms=12");
    let q = ProfileFile {
        name: "q",
        file: file(b"head_settle_ms=16"),
    };
    let mut scratch = [0; 512];
    let limits = [Some(8..=20), Some(12..=20)];
    let set = assemble(7, file(&cfg), &[q, p], &mut scratch, &limits).unwrap();
    let bindings = set.drives();
    assert_eq!(bindings[0].unwrap().head_settle_ms, 12);
    assert_eq!(bindings[1].unwrap().head_settle_ms, 16);
    let alias = ProfileFile { name: "P", ..q };
    assert_eq!(
        assemble(7, file(&cfg), &[p, alias], &mut scratch, &limits).unwrap_err(),
        Error::File
    );
    let new = ProfileFile {
        file: File {
            revision: 8,
            bytes: b"head_settle_ms=18",
        },
        ..q
    };
    assert_eq!(
        assemble(7, file(&cfg), &[p, new], &mut scratch, &limits).unwrap_err(),
        Error::Revision
    );
    let config = File {
        revision: 8,
        bytes: &cfg,
    };
    let unchanged = ProfileFile {
        file: File {
            revision: 8,
            ..p.file
        },
        ..p
    };
    let set = assemble(8, config, &[unchanged, new], &mut scratch, &limits).unwrap();
    assert_eq!(set.drives()[1].unwrap().head_settle_ms, 18);
}
