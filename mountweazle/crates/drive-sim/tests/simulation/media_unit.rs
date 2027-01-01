// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn corrupt_sector_and_range_validation() {
    assert!(Disk::new(Medium::Scratch, 1, &mut []).is_err());
    let mut slots = [Slot::EMPTY; 2];
    let mut disk = Disk::new(Medium::Synthetic720, 1, &mut slots).unwrap();
    let mut block = [0; BLOCK];
    assert_eq!(disk.reserve(0, 2), Ok(()));
    for (first, end) in [(3, 3), (1, 1441), (0, 3)] {
        assert_eq!(disk.reserve(first, end), Err(Sense::WRITE_ERROR));
    }
    assert_eq!(
        disk.execute(Work::Read(1440), &mut block),
        Err(Sense::BAD_ADDRESS)
    );
    assert_eq!(
        disk.execute(Work::FormatTrack(1), &mut block),
        Err(Sense::BadParameter)
    );
    disk.execute(Work::Read(0), &mut block).unwrap();
    assert_eq!(block[510..], [0x55, 0xaa]);
    for address in [1, 9] {
        disk.execute(Work::Write(address), &mut block).unwrap();
    }
    disk.execute(Work::Diagnostic, &mut block).unwrap();
    disk.execute(Work::FormatTrack(0), &mut block).unwrap();
    disk.execute(Work::Read(1), &mut block).unwrap();
    assert_eq!(block, [0xf6; BLOCK]);
    assert_eq!(disk.slots[1].verify(&block), Err(Sense::Miscompare));
    disk.slots[1].bytes[2] ^= 1;
    for work in [Work::Verify(9), Work::Diagnostic] {
        assert_eq!(disk.execute(work, &mut block), Err(Sense::Unreadable));
    }
}
