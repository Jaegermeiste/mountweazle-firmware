// SPDX-License-Identifier: MIT
use mountweazle_core::{
    diagnostic_fat::Volume,
    diagnostic_store::{self, Bank, Error},
};

#[path = "support/diagnostic_root.rs"]
pub mod diagnostic_root;
use diagnostic_root::CONFIG_ENTRY;

#[test]
fn every_program_boundary_preserves_previous_checkpoint_until_final_marker() {
    let     erased    : Bank = [[0xff; 2048]; 3];
    let mut workspace        = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume           = Volume::new(b"old status", b"old active", &mut workspace).unwrap();
    let mut prior_bank       = erased;
    assert_eq!(
        diagnostic_store::prepare(&volume, [&erased, &erased], None, &mut prior_bank),
        Ok((0, 1))
    );
    prior_bank[2][2046..].fill(0);
    volume.write(8, &[0x51; 512]).unwrap();
    volume.write(15, &[0xc3; 512]).unwrap();
    let mut image = erased;
    assert_eq!(
        diagnostic_store::prepare(&volume, [&prior_bank, &erased], None, &mut image),
        Err(Error::Stale)
    );
    assert_eq!(
        diagnostic_store::prepare(&volume, [&prior_bank, &erased], Some(1), &mut image),
        Ok((1, 2))
    );
    let mut new_bank = erased;

    for i in 0..6144 {
        new_bank[i / 2048][i % 2048] = if i >= 6142 {
            0
        } else {
            image[i / 2048][i % 2048]
        };

        if i == 6141 {
            assert_eq!(diagnostic_store::verify(&image, &new_bank, false), Ok(()));
        }

        assert_eq!(
            diagnostic_store::newest([&prior_bank, &new_bank]).unwrap(),
            if i == 6143 {
                Some((1, 2))
            } else {
                Some((0, 1))
            }
        );
    }

    assert_eq!(diagnostic_store::verify(&image, &new_bank, true), Ok(()));
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut cold      = Volume::new(b"new status", &[0x75; 1200], &mut workspace).unwrap();
    assert_eq!(
        diagnostic_store::restore(&mut cold, [&prior_bank, &new_bank]),
        Ok(Some(2))
    );
    let mut sector = [0; 512];
    cold.read(3, &mut sector).unwrap();
    assert_eq!(&sector[..10], b"new status");
    cold.read(6, &mut sector).unwrap();
    assert_eq!(&sector[..176], &[0x75; 176]);

    for (lba, val) in [(8, 0x51), (15, 0xc3)] {
        cold.read(lba, &mut sector).unwrap();
        assert_eq!(sector, [val; 512]);
    }

    for page in 0..3 {
        new_bank[page][712] ^= 1;
        assert_eq!(
            diagnostic_store::verify(&image, &new_bank, true),
            Err(Error::Readback)
        );
        assert_eq!(
            diagnostic_store::newest([&prior_bank, &new_bank]).unwrap(),
            Some((0, 1))
        );
        new_bank[page][712] ^= 1;
    }
}

#[test]
fn empty_torn_and_conflicting_first_generation_are_distinct() {
    let     erased    = [[0xff; 2048]; 3];
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume    = Volume::new(b"", b"", &mut workspace).unwrap();
    assert_eq!(
        diagnostic_store::restore(&mut volume, [&erased, &erased]),
        Ok(None)
    );
    let mut first = erased;
    diagnostic_store::prepare(&volume, [&erased, &erased], None, &mut first).unwrap();
    assert_eq!(
        diagnostic_store::restore(&mut volume, [&first, &erased]),
        Err(Error::Unrecoverable)
    );
    first[2][2046..].fill(0);
    let mut conflicting = erased;
    volume.write(9, &[0x88; 512]).unwrap();
    diagnostic_store::prepare(&volume, [&erased, &erased], None, &mut conflicting).unwrap();
    conflicting[2][2046..].fill(0);
    assert!(diagnostic_store::newest([&first, &conflicting]).is_err());
    assert_eq!(
        diagnostic_store::newest([&first, &first]).unwrap(),
        Some((0, 1))
    );
}

#[test]
fn cold_mount_reports_lost_staging_and_keeps_independent_active_state() {
    use diagnostic_store::Mount;
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume    = Volume::new(
                            b"journal still readable",
                            b"active settings",
                            &mut workspace,
                        )
                        .unwrap();
    let     blank     = [[0xff; 2048]; 3];
    assert_eq!(
        diagnostic_store::recover_mount(&mut volume, [&blank, &blank]),
        Ok(Mount::Empty)
    );
    let mut root = [0; 512];
    volume.read(2, &mut root).unwrap();
    root[CONFIG_ENTRY + 26] = 2;
    root[CONFIG_ENTRY + 28] = 1; // candidate now claims protected status
    volume.write(2, &root).unwrap();
    let mut damaged = blank;
    diagnostic_store::prepare(&volume, [&blank, &blank], None, &mut damaged).unwrap();
    damaged[2][2046..].fill(0);
    assert_eq!(
        diagnostic_store::recover_mount(&mut volume, [&damaged, &blank]),
        Ok(Mount::RebuiltDirectory(1))
    );
    assert_eq!(volume.candidate(&mut []), Ok(0));
    damaged[2][2046] = 0xff;
    assert_eq!(
        diagnostic_store::recover_mount(&mut volume, [&damaged, &blank]),
        Ok(Mount::RebuiltAfterLoss)
    );
    volume.read(4, &mut root).unwrap();
    assert_eq!(&root[..15], b"active settings");
    volume.read(3, &mut root).unwrap();
    assert_eq!(&root[..22], b"journal still readable");
}

#[test]
fn legacy_directory_offsets_round_trip_and_overflow_stops_before_import() {
    use diagnostic_root::{ENTRY_BYTES, LABEL_ENTRY};
    use mountweazle_core::record::{self, Store};
    const ROOT: usize = 512;
    let     erased: Bank = [[0xff; record::PAGE_BYTES]; 3];
    let mut work         = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut volume       = Volume::new(b"", b"", &mut work).unwrap();
    let mut bank         = erased;
    diagnostic_store::prepare(&volume, [&erased, &erased], None, &mut bank).unwrap();
    const MARKER: usize = record::PAGE_BYTES - record::MARKER_BYTES;
    bank[2][MARKER..].fill(0);
    let old_config = ROOT + LABEL_ENTRY;
    assert_eq!(&bank[0][old_config..old_config + 11], b"CONFIG  INI");
    let mut sector = [0; 512];
    volume.read(2, &mut sector).unwrap();
    sector[CONFIG_ENTRY] = 0xe5;
    volume.write(2, &sector).unwrap();
    assert_eq!(
        diagnostic_store::restore(&mut volume, [&bank, &erased]),
        Ok(Some(1))
    );
    volume.read(2, &mut sector).unwrap();
    assert_eq!(&sector[LABEL_ENTRY..LABEL_ENTRY + 12],   b"MOUNTWEAZLE\x08");
    assert_eq!(&sector[CONFIG_ENTRY..CONFIG_ENTRY + 11], b"CONFIG  INI");
    // Seal an older directory with no spare slot. Never discard its final file.
    let mut payload = record::inspect(&bank[2], Store::DiagnosticStaging)
                          .unwrap()
                          .unwrap()
                          .payload
                          .to_vec();

    for offset in (old_config..ROOT + 512).step_by(ENTRY_BYTES) {
        bank[0][offset..offset + 11].copy_from_slice(b"FILE0000TXT");
        bank[0][offset + 4] = b'A' + ((offset - old_config) / ENTRY_BYTES) as u8;
    }

    payload[..4].copy_from_slice(&record::checksum(&bank[0]).to_le_bytes());
    record::prepare(&mut bank[2], Store::DiagnosticStaging, 1, &payload).unwrap();
    bank[2][MARKER..].fill(0);
    assert_eq!(
        diagnostic_store::recover_mount(&mut volume, [&bank, &erased]),
        Err(Error::IncompatibleDirectory)
    );
    let mut after = [0; 512];
    volume.read(2, &mut after).unwrap();
    assert_eq!(after, sector);
}
