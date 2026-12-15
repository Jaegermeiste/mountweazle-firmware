// SPDX-License-Identifier: MIT
use mountweazle_core::{
    diagnostic_fat::Volume,
    diagnostic_store::{self, Bank, Error},
};

#[test]
fn every_program_boundary_preserves_previous_checkpoint_until_final_marker() {
    let erased: Bank = [[0xff; 2048]; 3];
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut v = Volume::new(b"old status", b"old active", &mut workspace).unwrap();
    let mut a = erased;
    assert_eq!(
        diagnostic_store::prepare(&v, [&erased, &erased], None, &mut a),
        Ok((0, 1))
    );
    a[2][2046..].fill(0);
    v.write(8, &[0x51; 512]).unwrap();
    v.write(15, &[0xc3; 512]).unwrap();
    let mut image = erased;
    assert_eq!(
        diagnostic_store::prepare(&v, [&a, &erased], None, &mut image),
        Err(Error::Stale)
    );
    assert_eq!(
        diagnostic_store::prepare(&v, [&a, &erased], Some(1), &mut image),
        Ok((1, 2))
    );
    let mut b = erased;
    for i in 0..6144 {
        b[i / 2048][i % 2048] = if i >= 6142 {
            0
        } else {
            image[i / 2048][i % 2048]
        };
        if i == 6141 {
            assert_eq!(diagnostic_store::verify(&image, &b, false), Ok(()));
        }
        assert_eq!(
            diagnostic_store::newest([&a, &b]).unwrap(),
            if i == 6143 {
                Some((1, 2))
            } else {
                Some((0, 1))
            }
        );
    }
    assert_eq!(diagnostic_store::verify(&image, &b, true), Ok(()));
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut cold = Volume::new(b"new status", &[0x75; 1200], &mut workspace).unwrap();
    assert_eq!(diagnostic_store::restore(&mut cold, [&a, &b]), Ok(Some(2)));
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
        b[page][712] ^= 1;
        assert_eq!(
            diagnostic_store::verify(&image, &b, true),
            Err(Error::Readback)
        );
        assert_eq!(diagnostic_store::newest([&a, &b]).unwrap(), Some((0, 1)));
        b[page][712] ^= 1;
    }
}
#[test]
fn empty_torn_and_conflicting_first_generation_are_distinct() {
    let erased = [[0xff; 2048]; 3];
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut v = Volume::new(b"", b"", &mut workspace).unwrap();
    assert_eq!(
        diagnostic_store::restore(&mut v, [&erased, &erased]),
        Ok(None)
    );
    let mut first = erased;
    diagnostic_store::prepare(&v, [&erased, &erased], None, &mut first).unwrap();
    assert_eq!(
        diagnostic_store::restore(&mut v, [&first, &erased]),
        Err(Error::Unrecoverable)
    );
    first[2][2046..].fill(0);
    let mut conflicting = erased;
    v.write(9, &[0x88; 512]).unwrap();
    diagnostic_store::prepare(&v, [&erased, &erased], None, &mut conflicting).unwrap();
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
    let mut v = Volume::new(
        b"journal still readable",
        b"active settings",
        &mut workspace,
    )
    .unwrap();
    let blank = [[0xff; 2048]; 3];
    assert_eq!(
        diagnostic_store::recover_mount(&mut v, [&blank, &blank]),
        Ok(Mount::Empty)
    );
    let mut root = [0; 512];
    v.read(2, &mut root).unwrap();
    root[96 + 26] = 2;
    root[96 + 28] = 1; // candidate now claims protected status
    v.write(2, &root).unwrap();
    let mut damaged = blank;
    diagnostic_store::prepare(&v, [&blank, &blank], None, &mut damaged).unwrap();
    damaged[2][2046..].fill(0);
    assert_eq!(
        diagnostic_store::recover_mount(&mut v, [&damaged, &blank]),
        Ok(Mount::RebuiltDirectory(1))
    );
    assert_eq!(v.candidate(&mut []), Ok(0));
    damaged[2][2046] = 0xff;
    assert_eq!(
        diagnostic_store::recover_mount(&mut v, [&damaged, &blank]),
        Ok(Mount::RebuiltAfterLoss)
    );
    v.read(4, &mut root).unwrap();
    assert_eq!(&root[..15], b"active settings");
    v.read(3, &mut root).unwrap();
    assert_eq!(&root[..22], b"journal still readable");
}
