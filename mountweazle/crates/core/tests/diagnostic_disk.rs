// SPDX-License-Identifier: MIT
#[test]
fn diagnostic_layout_exposes_only_the_partition_and_protective_metadata() {
    use mountweazle_core::{
        diagnostic_disk::{DISK_SECTORS, Layout, START},
        diagnostic_fat::{Error as DiskError, SECTORS, Volume, Workspace},
    };
    let disk      = [1; 16];
    let partition = [2; 16];

    for (disk_id, part_id) in [([0; 16], partition), (disk, [0; 16]), (disk, disk)] {
        assert!(matches!(
            Layout::new(disk_id, part_id, false),
            Err(DiskError::Corrupt)
        ));
    }

    let     layout = Layout::new(disk, partition, false).unwrap();
    let mut work   = Workspace::empty();
    let     volume = Volume::new(b"", b"", &mut work).unwrap();
    let mut sector = [0; 512];
    layout.read(&volume, 0, &mut sector).unwrap();
    assert_eq!(&sector[510..],    &[0x55, 0xaa]);
    assert_eq!( sector[450],       0xee);
    assert_eq!(&sector[454..458], &1u32.to_le_bytes());
    assert_eq!(&sector[458..462], &(DISK_SECTORS - 1).to_le_bytes());
    layout.read(&volume, START, &mut sector).unwrap();
    assert_eq!(&sector[28..32], &START.to_le_bytes());

    for gap in [START - 1, START + SECTORS] {
        layout.read(&volume, gap, &mut sector).unwrap();
        assert_eq!(sector, [0; 512]);
        assert!(Layout::partition_lba(gap).is_err());
    }

    for invalid in [DISK_SECTORS, u32::MAX] {
        assert_eq!(
            layout.read(&volume, invalid, &mut sector),
            Err(DiskError::Address)
        );
        assert_eq!(Layout::partition_lba(invalid), Err(DiskError::Address));
    }
}
