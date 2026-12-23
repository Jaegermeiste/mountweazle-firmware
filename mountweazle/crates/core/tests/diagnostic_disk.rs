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

#[test]
fn diagnostic_write_plan_checks_entire_disk_byte_range() {
    use mountweazle_core::{
        diagnostic_disk::{DISK_SECTORS, Layout, START},
        diagnostic_fat::{Error, SECTORS},
    };
    let start = START as usize * 512;
    let size  = SECTORS as usize * 512;
    assert_eq!(Layout::write_start(start, size), Ok(0));
    assert_eq!(
        Layout::write_start(start + size - 512, 512),
        Ok(SECTORS - 1)
    );

    for (offset, bytes, error) in [
        (start,                          0,       Error::Size),
        (start + 1,                    512,       Error::Size),
        (start,                        513,       Error::Size),
        (start - 512,                 1024,       Error::Protected),
        (start,                       size + 512, Error::Protected),
        (DISK_SECTORS as usize * 512,  512,       Error::Address),
        (usize::MAX - 511,            1024,       Error::Address),
    ] {
        assert_eq!(Layout::write_start(offset, bytes), Err(error));
    }
}

#[test]
fn diagnostic_ram_write_rejects_protected_tail_before_copying() {
    use mountweazle_core::{
        diagnostic_disk::{Layout, START},
        diagnostic_fat::{Error, Volume, Workspace},
    };
    let mut work   = Workspace::empty();
    let mut volume = Volume::new(b"", b"", &mut work).unwrap();
    let mut sector = [0; 512];
    // Last two staging sectors, immediately before the generated reports.
    let     offset = (START as usize + 14) * 512;
    let mut data   = [0x35; 1024];
    data[512..].fill(0x49);
    Layout::write_ram(&mut volume, offset, &data).unwrap();
    assert_eq!(
        Layout::write_ram(&mut volume, offset + 512, &[0xff; 1024]),
        Err(Error::Protected)
    );
    assert_eq!(
        Layout::write_ram(&mut volume, offset, &data[..511]),
        Err(Error::Size)
    );

    for (lba, expected) in [(14, 0x35), (15, 0x49)] {
        volume.read(lba, &mut sector).unwrap();
        assert_eq!(sector, [expected; 512]);
    }
}
