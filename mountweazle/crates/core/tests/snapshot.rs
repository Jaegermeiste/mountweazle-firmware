// SPDX-License-Identifier: MIT
use mountweazle_core::{
    settings::{self, Limits},
    snapshot::*,
};
const CFG  : &[u8]  =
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
    let mut scratch   = [0; 256];
    let     candidate = assemble(
                            7,
                            file(&[CFG, b"\npresentation=Auto"].concat()),
                            &[profile(b"head_settle_ms=12")],
                            &mut scratch,
                            &LIMIT,
                        )
                        .unwrap();
    let mut slot      = [0xff; 256];
    candidate.prepare(&mut slot, generation).unwrap();
    slot[254..].fill(0);
    slot
}

#[test]
fn isolated_files_and_directory_revisions() {
    let mut scratch      = [0; 256];
    let     profile_file = profile(b"head_settle_ms=12");
    assert_eq!(
        assemble(7, file(CFG), &[], &mut scratch, &LIMIT).unwrap_err(),
        Error::Invalid(settings::Invalid {
            line: 3,
            problem: settings::Problem::MissingProfile
        })
    );

    for item in [
        ProfileFile {
            name: "../p",
            ..profile_file
        },
        profile(b"[drive_b]\nphysical_unit=1"),
        profile(b"[profile.p]\nhead_settle_ms=12"),
    ] {
        assert_eq!(
            assemble(7, file(CFG), &[item], &mut scratch, &LIMIT).unwrap_err(),
            Error::File
        );
    }

    assert_eq!(
        assemble(8, file(CFG), &[profile_file], &mut scratch, &LIMIT).unwrap_err(),
        Error::Revision
    );
    assert_eq!(
        assemble(
            7,
            file(CFG),
            &[ProfileFile {
                file: File {
                    revision: 8,
                    ..profile_file.file
                },
                ..profile_file
            }],
            &mut scratch,
            &LIMIT
        )
        .unwrap_err(),
        Error::Revision
    );
    assert_eq!(
        assemble(7, file(CFG), &[profile_file], &mut scratch[..20], &LIMIT).unwrap_err(),
        Error::Size
    );
    assert!(
        assemble(
            7,
            file(CFG),
            &[profile_file, profile_file],
            &mut scratch,
            &LIMIT
        )
        .is_err()
    );
    assert_eq!(
        assemble(7, file(b"[profile.p]"), &[], &mut scratch, &LIMIT).unwrap_err(),
        Error::File
    );
}

#[test]
fn backup_round_trip_file_readback_and_portable_destination_generation() {
    let     previous_slot = committed(42);
    let     empty         = [0xff; 256];
    let mut scratch       = [0; 512];
    let     image         = export([&previous_slot, &empty], [7; 3], &LIMIT, &mut scratch).unwrap();
    let     path          = std::env::temp_dir().join(format!("mw-backup-{}", std::process::id()));
    let mut backup_file   = std::fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut backup_file, image).unwrap();
    backup_file.sync_all().unwrap();
    drop(backup_file);
    let copy = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let origin = verify_readback(image, &copy, &LIMIT).unwrap();
    assert_eq!(
        origin,
        Origin {
            controller: mountweazle_core::backup_identity::backup_id([7; 3]),
            generation: 42
        }
    );
    let     imported = import(&copy, &LIMIT).unwrap();
    let mut dest     = empty;
    imported.candidate.prepare(&mut dest, 3).unwrap();
    dest[254..].fill(0);
    let (destination_generation, set) = settings::recover(&dest, &empty, &LIMIT).unwrap().unwrap();
    assert_eq!(destination_generation, 3);
    assert_eq!(
        set.drives()[0].unwrap().presentation,
        settings::Presentation::Auto
    );
    assert_eq!(set.drives(), imported.candidate.drives());
    let mut buffer = [0; 512];
    let     fresh  = export(
                         [&committed(43), &previous_slot],
                         [7; 3],
                         &LIMIT,
                         &mut buffer,
                     )
                     .unwrap();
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
        export([&empty, &empty], [0; 3], &LIMIT, &mut buffer),
        Err(Error::NoActiveSet)
    );
}

#[test]
fn previous_settings_slot_is_exportable_and_origin_is_independent_of_settings() {
    // Prior MWCF v1 layout. Header and checksum are independent wire fixtures.
    let     cfg  = [CFG, b"\n[profile.p]\nhead_settle_ms=12"].concat();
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
    slot[250..254]          .copy_from_slice(&0x205ac4bbu32.to_le_bytes());
    slot[254..].fill(0);
    let     erased        = [0xff; 256];
    let mut out_a         = [0; 256];
    let mut out_b         = [0; 256];
    let     first_backup  = export([&slot, &erased], [1; 3], &LIMIT, &mut out_a).unwrap();
    let     second_backup = export([&slot, &erased], [2; 3], &LIMIT, &mut out_b).unwrap();
    assert_eq!(
        import(first_backup, &LIMIT).unwrap().candidate.drives(),
        import(second_backup, &LIMIT).unwrap().candidate.drives()
    );
    assert_eq!(
        verify_readback(second_backup, first_backup, &LIMIT),
        Err(Error::Readback)
    );
    assert!(matches!(import(&slot, &LIMIT), Err(Error::Format)));
    assert!(matches!(
        import(&[1, 4, 7, 0, 0, 0, 2, 1], &LIMIT),
        Err(Error::Format)
    )); // M0 simulation tuple
}

#[test]
fn separate_profile_replacement_is_visible_as_one_directory_revision() {
    let cfg               = [
                                CFG,
                                b"\n[drive_b]\nphysical_unit=1\ninstance_id=second\nprofile=q",
                            ]
                            .concat();
    let primary_profile   = profile(b"head_settle_ms=12");
    let secondary_profile = ProfileFile {
        name: "q",
        file: file(b"head_settle_ms=16"),
    };
    let mut scratch  = [0; 512];
    let     limits   = [Some(8..=20), Some(12..=20)];
    let     set      = assemble(
                           7,
                           file(&cfg),
                           &[secondary_profile, primary_profile],
                           &mut scratch,
                           &limits,
                       )
                       .unwrap();
    let     bindings = set.drives();
    assert_eq!(bindings[0].unwrap().head_settle_ms, 12);
    assert_eq!(bindings[1].unwrap().head_settle_ms, 16);
    let alias = ProfileFile {
        name: "P",
        ..secondary_profile
    };
    assert_eq!(
        assemble(
            7,
            file(&cfg),
            &[primary_profile, alias],
            &mut scratch,
            &limits
        )
        .unwrap_err(),
        Error::File
    );
    let new = ProfileFile {
        file: File {
            revision: 8,
            bytes   : b"head_settle_ms=18",
        },
        ..secondary_profile
    };
    assert_eq!(
        assemble(
            7,
            file(&cfg),
            &[primary_profile, new],
            &mut scratch,
            &limits
        )
        .unwrap_err(),
        Error::Revision
    );
    let config = File {
        revision: 8,
        bytes   : &cfg,
    };
    let unchanged = ProfileFile {
        file: File {
            revision: 8,
            ..primary_profile.file
        },
        ..primary_profile
    };
    let set = assemble(8, config, &[unchanged, new], &mut scratch, &limits).unwrap();
    assert_eq!(set.drives()[1].unwrap().head_settle_ms, 18);
}

#[test]
fn backup_identity_matches_independent_sha256_vectors() {
    use mountweazle_core::backup_identity::backup_id;

    // Python hashlib.sha256(DOMAIN + struct.pack("<3I", *words)).digest()[:12]
    for (words, expected) in [
        (
            [0; 3],
            [
                0xb5, 0xc9, 0x8b, 0xfe, 0x9b, 0x72, 0x11, 0x4e, 0x5d, 0x07, 0x04, 0x82,
            ],
        ),
        (
            [1, 0, 0],
            [
                0x77, 0xcb, 0xdd, 0x85, 0x9c, 0x7a, 0x94, 0xf0, 0x12, 0xd4, 0x00, 0x0a,
            ],
        ),
        (
            [0x03020100, 0x07060504, 0x0b0a0908],
            [
                0xaf, 0xc3, 0xc3, 0xa4, 0xb8, 0xc9, 0x1e, 0xa8, 0x06, 0x55, 0xc7, 0xc2,
            ],
        ),
        (
            [u32::MAX; 3],
            [
                0x0e, 0x55, 0x0b, 0xe9, 0x9f, 0x73, 0x58, 0xda, 0x13, 0x86, 0x26, 0x12,
            ],
        ),
    ] {
        assert_eq!(backup_id(words), expected);
    }
}

#[test]
fn same_controller_recovery_after_full_user_flash_erase() {
    const FACTORY: [u32; 3] = [0x03020100, 0x07060504, 0x0b0a0908];
    // The factory identity is outside user flash. Only the off-device copy
    // and immutable factory words cross the simulated power cycle.
    use mountweazle_core::{
        flash_layout::{Plan, Region},
        record::PAGE_BYTES,
    };
    const FLASH_BASE : usize = 0x0800_0000;
    const DENSITY_KIB: usize = 256;
    let mut flash      = vec![0xa5; DENSITY_KIB * 1024];
    let     plan       = Plan::checked(7, DENSITY_KIB, PAGE_BYTES, 0x0802_4800, 2, 4).unwrap();
    let     base       = plan.page(Region::Settings, 0).unwrap() - FLASH_BASE;
    let     page       = PAGE_BYTES;
    let mut assembly   = [0; 512];
    let     original   = assemble(
                             7,
                             file(CFG),
                             &[profile(b"head_settle_ms=12")],
                             &mut assembly,
                             &LIMIT,
                         )
                         .unwrap();
    let mut off_device = [0; 512];

    let off_device = {
        let (active, other) = flash[base..base + 2 * page].split_at_mut(page);
        other.fill(0xff);
        original.prepare(active, 42).unwrap();
        active[page - 2..].fill(0);
        let mut export_buffer =  [0; 512];
        let     image         =
            export([active, other], FACTORY, &LIMIT, &mut export_buffer).unwrap();
        let     copy          = &mut off_device[..image.len()];
        copy.copy_from_slice(image);
        verify_readback(image, copy, &LIMIT).unwrap();
        copy
    };

    flash.fill(0xff);
    assert!(flash.iter().all(|byte| *byte == 0xff));
    let (active, other) = flash[base..base + 2 * page].split_at_mut(page);
    assert!(settings::recover(active, other, &LIMIT).unwrap().is_none());
    assert!(matches!(
        import_same_controller(off_device, [1; 3], &LIMIT),
        Err(Error::DifferentController)
    ));
    let restored = import_same_controller(off_device, FACTORY, &LIMIT).unwrap();
    assert_eq!(restored.origin.generation, 42);
    restored.candidate.prepare(active, 1).unwrap();
    active[page - 2..].fill(0);
    let (generation, verified) = settings::recover(active, other, &LIMIT).unwrap().unwrap();
    assert_eq!(generation,                             1);
    assert_eq!(verified.drives()[0].unwrap().instance, "test");
    let mut tmp   = [0; 512];
    let     again = export([active, other], FACTORY, &LIMIT, &mut tmp).unwrap();
    assert_eq!(again[8..20], off_device[8..20]);
    // Even equal origin bytes in a legacy opaque-origin backup cannot
    // establish same-controller recovery. Its settings stay portable.
    off_device[4..6].copy_from_slice(&1u16.to_le_bytes());
    let end = off_device.len() - 4;
    let crc = mountweazle_core::record::checksum(&off_device[..end]);
    off_device[end..].copy_from_slice(&crc.to_le_bytes());
    assert!(import(off_device, &LIMIT).is_ok());
    assert!(matches!(
        import_same_controller(off_device, FACTORY, &LIMIT),
        Err(Error::UnknownSource)
    ));
}

#[test]
fn unreadable_factory_identity_never_proves_recovery_origin() {
    let     active = committed(3);
    let     erased = [0xff; 256];
    let mut buffer = [0x55; 512];

    for invalid in [[0; 3], [u32::MAX; 3]] {
        assert_eq!(
            export([&active, &erased], invalid, &LIMIT, &mut buffer),
            Err(Error::UnknownSource)
        );
        assert_eq!(buffer, [0x55; 512]);
        // Old exports may contain a digest of a failed UID read. Keep
        // portable import independent of the same-controller assertion.
        let mut scratch = [0; 512];
        let mut old     = export([&active, &erased], [1; 3], &LIMIT, &mut scratch)
                              .unwrap()
                              .to_vec();
        old[8..20].copy_from_slice(&mountweazle_core::backup_identity::backup_id(invalid));
        let end = old.len() - 4;
        let crc = mountweazle_core::record::checksum(&old[..end]);
        old[end..].copy_from_slice(&crc.to_le_bytes());
        assert!(import(&old, &LIMIT).is_ok());
        assert!(matches!(
            import_same_controller(&old, invalid, &LIMIT),
            Err(Error::UnknownSource)
        ));
    }
}

#[test]
fn oversized_components_and_zero_generation_are_rejected_before_activation() {
    use mountweazle_core::record::{MAX_PAYLOAD, checksum};
    let     oversized = [b'x'; MAX_PAYLOAD + 1];
    let mut scratch   = [0; MAX_PAYLOAD];

    for (cfg, part) in [
        (file(&oversized), profile(b"")),
        (file(CFG),        profile(&oversized)),
    ] {
        assert!(matches!(
            assemble(7, cfg, &[part], &mut scratch, &LIMIT),
            Err(Error::Size)
        ));
    }

    let mut image = export(
                        [&committed(1), &[0xff; 256]],
                        [1, 2, 3],
                        &LIMIT,
                        &mut scratch,
                    )
                    .unwrap()
                    .to_vec();
    const GENERATION: std::ops::Range<usize> = 20..24;
    image[GENERATION].fill(0);
    let end = image.len() - size_of::<u32>();
    let crc = checksum(&image[..end]);
    image[end..].copy_from_slice(&crc.to_le_bytes());
    assert!(matches!(import(&image, &LIMIT), Err(Error::Format)));
}
