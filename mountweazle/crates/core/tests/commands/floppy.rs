// SPDX-License-Identifier: MIT
extern crate std;
use crate::{
    bot::{
        Command,
        HostTransfer::{self, In, Out},
    },
    scsi::{
        BLOCK, Medium, Sense,
        floppy::{RamFloppy, Sector},
    },
    settings::validate,
    split_usb::{Attachment, SPLIT_PMA_BYTES},
};
use std::{format, vec::Vec};

const MATRIX : &str     =
    include_str!("../../../../../docs/mountweazle/engineering/command-compliance.csv");
const TRACK  : [u8; 12] = [0, 0xb0, 0, 8, 0, 0, 0x0b, 0x40, 0, 0, 2, 0];
const FORMAT : [u8; 12] = [4, 0x17, 0, 0, 1, 0, 0, 0, 12, 0, 0, 0];
const READ   : [u8; 10] = [0x28, 0, 0, 0, 0, 0, 0, 0, 1, 0];
const WRITE  : [u8; 10] = [0x2a, 0, 0, 0, 0, 0, 0, 0, 1, 0];
const MODE   : [u8; 10] = [0x5a, 0, 5, 0, 0, 0, 0, 0, 40, 0];
const READY  : [u8; 6]  = [0; 6];
const SENSE  : [u8; 6]  = [3, 0, 0, 0, 18, 0];
const DISK   : Medium   = Medium::Synthetic1440;
const INQUIRY: [u8; 6]  = [0x12, 0, 0, 0, 36, 0];

fn attach(name: &str, policy: &str) -> Attachment {
    let ini      = format!(
        "[system]\nschema_version=1\n[usb]\nfloppy_subclass={name}\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\npresentation={policy}\n[drive_b]\nphysical_unit=1\ninstance_id=b\nprofile=test\n[profile.test]\nhead_settle_ms=12\n"
    );
    let settings = validate(ini.as_bytes(), &[Some(8..=20), Some(8..=20)]).unwrap();
    Attachment::plan(
        &settings,
        [Some(DISK); 2],
        [1; 16],
        [2; 16],
        false,
        SPLIT_PMA_BYTES,
    )
    .unwrap()
}

fn command(cdb: &[u8], transfer: HostTransfer) -> Command<'_> {
    Command {
        tag: *b"test",
        lun: 0,
        cdb,
        transfer,
    }
}

fn padded(cdb: &[u8]) -> [u8; 12] {
    let mut value = [0; 12];
    value[..cdb.len()].copy_from_slice(cdb);
    value
}

fn run(drive: &mut RamFloppy<'_>, cdb: &[u8], data: &mut [u8]) -> Result<usize, Sense> {
    let transfer = if data.is_empty() {
        HostTransfer::None
    } else if matches!(cdb[0], 4 | 0x2a | 0x2e | 0x55 | 0xaa) {
        Out(data.len() as u32)
    } else {
        In(data.len() as u32)
    };

    drive.execute(&command(cdb, transfer), data)
}

#[test]
fn matrix_matches_executed_commands() {
    for profile in ["UFI", "SCSI"] {
        let mut slots    = [Sector::EMPTY; 3];
        let mut disk     = attach(profile, "Floppy")
                               .ram_floppy(0, DISK, false, &mut slots)
                               .unwrap();
        let mut seen     = [false; 256];
        let mut required = 0;

        for row in MATRIX.lines().skip(1) {
            let fields: Vec<_> = row.split(',').collect();
            assert_eq!(fields.len(), 6);
            let opcode = u8::from_str_radix(fields[0], 16).unwrap();

            if fields[2] != "-" {
                required += 1;
            } else if profile == "UFI" {
                continue;
            }

            assert!(!seen[opcode as usize]);
            seen[opcode as usize] = true;

            let width = if profile == "UFI" {
                12
            } else {
                fields[3].parse().unwrap()
            };

            let mut cdb = [0; 12];
            cdb[0] = opcode;
            let mut data = [0; BLOCK];

            let size = match opcode {
                0 | 1 | 0x1e | 0x35 => 0,

                3 => {
                    cdb[4] = 18;
                    18
                }

                4 => {
                    cdb = padded(&FORMAT);
                    data[..12].copy_from_slice(&TRACK);
                    12
                }

                0x12 => {
                    cdb = padded(&INQUIRY);
                    36
                }

                0x1a => {
                    cdb[2] =  5;
                    cdb[4] = 36;
                    36
                }

                0x1b => {
                    cdb[4] = 1;
                    0
                }

                0x1d => {
                    cdb[1] = 4;
                    0
                }

                0x23 => {
                    cdb[8] = 12;
                    12
                }

                0x25 => 8,

                0x2b => {
                    cdb[5] = 17;
                    0
                }

                0x28 | 0x2a | 0x2e => {
                    cdb[8] = 1;
                    BLOCK
                }

                0xa8 | 0xaa => {
                    cdb[9] = 1;
                    BLOCK
                }

                0x2f => {
                    cdb[8] = 1;
                    0
                }

                0x55 => {
                    cdb[1] = 0x10;
                    0
                }

                0x5a => {
                    cdb = padded(&MODE);
                    40
                }

                _ => panic!("Missing vector {row}"),
            };

            for length in 1..width {
                assert!(run(&mut disk, &cdb[..length], &mut data[..size]).is_err());
                disk.reset();
            }

            let mut reserved = cdb;
            reserved[width - 1] = 0xff;
            assert!(
                run(&mut disk, &reserved[..width], &mut data[..size]).is_err(),
                "{row}"
            );
            disk.reset();
            assert_eq!(
                run(&mut disk, &cdb[..width], &mut data[..size]),
                Ok(size),
                "{row}"
            );

            match opcode {
                0x12 => assert_eq!(data[3], if profile == "UFI" { 1 } else { 2 }),
                0x1a => assert_eq!(&data[..5], &[35, 0x94, 0, 0, 5]),
                0x23 => assert_eq!(data[8], 2),
                0x25 => assert_eq!(u32::from_be_bytes(data[..4].try_into().unwrap()), 2879),
                0x28 => assert_eq!(data, [0xf6; BLOCK]),
                0x2b => assert_eq!(disk.motion(), (true, 17)),
                0x5a => assert_eq!(data[3], 0),
                _    => {}
            }
        }

        assert_eq!(required, 19);
        assert_eq!(
            seen.iter().filter(|&&hit| hit).count(),
            if profile == "UFI" { 19 } else { 21 }
        );
    }
}

#[test]
fn recovery_cannot_construct_a_floppy_even_with_spare_packet_memory() {
    let fallback = Attachment::cdc_only(SPLIT_PMA_BYTES).unwrap();
    assert!(fallback.ram_floppy(0, DISK, false, &mut []).is_err());
}

#[test]
fn sense_and_failure_are_local() {
    let     owner  = attach("UFI", "Floppy");
    let mut slots  = [Sector::EMPTY; 2];
    let mut disk   = owner.ram_floppy(0, DISK, true, &mut slots).unwrap();
    let mut second = owner
                         .ram_floppy(1, Medium::Synthetic720, false, &mut [])
                         .unwrap();
    assert!(owner.ram_floppy(2, DISK, false, &mut []).is_err());
    assert!(
        owner
            .ram_floppy(0, Medium::Diagnostic, false, &mut [])
            .is_err()
    );
    assert_eq!(
        run(&mut disk, &padded(&WRITE), &mut [1; BLOCK]),
        Err(Sense::PROTECTED)
    );
    assert_eq!(run(&mut disk, &[0; 12], &mut []),   Err(Sense::PROTECTED));
    assert_eq!(run(&mut second, &[0; 12], &mut []), Err(Sense::BAD_FIELD));
    let mut ready = command(&[0; 12], HostTransfer::None);
    ready.lun = 1;
    assert_eq!(second.execute(&ready, &mut []), Ok(0));
    run(&mut disk, &padded(&INQUIRY), &mut [0; 36]).unwrap();
    let mut sense = [0; 18];
    run(&mut disk, &padded(&SENSE), &mut sense).unwrap();
    assert_eq!((sense[2], sense[12]),             (7, 0x27));
    assert_eq!(run(&mut disk, &[0; 12], &mut []), Ok(0));
    let mut mode = [0; 40];
    run(&mut disk, &padded(&MODE), &mut mode).unwrap();
    assert_eq!(mode[3], 0x80);
    assert_eq!(
        run(&mut disk, &padded(&FORMAT), &mut TRACK.clone()),
        Err(Sense::PROTECTED)
    );
    run(&mut disk, &padded(&[0x1d, 4]), &mut []).unwrap();
    assert_eq!(
        run(&mut disk, &padded(&[0x1e, 0, 0, 0, 1]), &mut []),
        Err(Sense::BAD_FIELD)
    );
    disk.reset();
    assert_eq!(
        run(&mut disk, &padded(&[0x1b, 0, 0, 0, 2]), &mut []),
        Err(Sense::BAD_FIELD)
    );
    disk.reset();
    assert_eq!(
        run(&mut disk, &padded(&[0x35]), &mut []),
        Err(Sense::BAD_OPCODE)
    );
}

#[test]
fn transfers_are_exact_and_bounded() {
    let mut slots         = [Sector::EMPTY; 2];
    let     short_request = command(&INQUIRY, In(35));
    let mut disk          = attach("SCSI", "Generic")
                                .ram_floppy(0, DISK, false, &mut slots)
                                .unwrap();
    assert_eq!(run(&mut disk, &[0x23; 10], &mut []), Err(Sense::BAD_OPCODE));
    assert_eq!(
        disk.execute(&short_request, &mut [0; 36]),
        Err(Sense::ABORTED)
    );
    assert_eq!(run(&mut disk, &READY, &mut [0]), Err(Sense::ABORTED));
    assert!(
        disk.execute(&command(&READY, HostTransfer::None), &mut [0])
            .is_err()
    );
    assert!(
        disk.execute(&command(&INQUIRY, Out(36)), &mut [0; 36])
            .is_err()
    );
    assert!(run(&mut disk, &INQUIRY, &mut [0; 35]).is_err());
    assert_eq!(run(&mut disk, &[0x12, 0, 0, 0, 0, 0], &mut []), Ok(0));
    assert!(run(&mut disk, &[0x2b, 0, 0, 0, 12, 0, 0, 0, 0, 0], &mut []).is_err());

    for opcode in [0x28, 0x2a, 0x2e, 0x2f] {
        let mut cdb = READ;
        cdb[0] = opcode;
        cdb[8] = 0;
        assert_eq!(run(&mut disk, &cdb, &mut []), Ok(0));
        cdb[8] = 2;
        cdb[4..6].copy_from_slice(&2879u16.to_be_bytes());
        assert_eq!(run(&mut disk, &cdb, &mut []), Err(Sense::BAD_ADDRESS));
        cdb[2] = 0xff;
        assert_eq!(run(&mut disk, &cdb, &mut []), Err(Sense::BAD_ADDRESS));
    }

    for opcode in [0xa8, 0xaa] {
        let mut cdb = [0; 12];
        cdb[0] = opcode;
        cdb[6..10].fill(0xff);
        assert_eq!(run(&mut disk, &cdb, &mut []), Err(Sense::BAD_ADDRESS));
    }

    assert!(run(&mut disk, &READ, &mut []).is_err());
    assert!(
        disk.execute(&command(&READ, In(BLOCK as u32)), &mut [])
            .is_err()
    );
    assert!(
        disk.execute(&command(&WRITE, In(BLOCK as u32)), &mut [0; BLOCK])
            .is_err()
    );
    assert!(
        disk.execute(&command(&WRITE, Out(BLOCK as u32)), &mut [0; BLOCK - 1])
            .is_err()
    );
    let mut block = [0; BLOCK];
    run(&mut disk, &READ, &mut block).unwrap();
    assert_eq!(block[510..], [0x55, 0xaa]);
    let mut double = WRITE;
    double[8] = 2;
    run(&mut disk, &double, &mut [3; 2 * BLOCK]).unwrap();
    run(&mut disk, &WRITE, &mut [4; BLOCK]).unwrap();
    double[5] = 1;
    assert_eq!(
        run(&mut disk, &double, &mut [5; 2 * BLOCK]),
        Err(Sense::WRITE_ERROR)
    );
    double[0] = 0x28;
    double[5] = 0;
    let mut pair = [0; 2 * BLOCK];
    run(&mut disk, &double, &mut pair).unwrap();
    assert_eq!(pair[..BLOCK], [4; BLOCK]);
    assert_eq!(pair[BLOCK..], [3; BLOCK]);
    run(&mut disk, &[0x1b, 0, 0, 0, 0, 0], &mut []).unwrap();
    assert!(!disk.motion().0);
    run(&mut disk, &[1, 0, 0, 0, 0, 0], &mut []).unwrap();
    assert_eq!(disk.motion(), (true, 0));
}

#[test]
fn format_and_mode_parameters_are_validated_before_changes() {
    let mut slots  = [Sector::EMPTY; 2];
    let mut disk   = attach("SCSI", "Floppy")
                         .ram_floppy(0, DISK, false, &mut slots)
                         .unwrap();
    let mut select = [0x55, 0x10, 0, 0, 0, 0, 0, 0, 40, 0];
    let mut mode   = [0; 40];
    run(&mut disk, &MODE, &mut mode).unwrap();
    mode[..8].fill(0);
    run(&mut disk, &select, &mut mode).unwrap();

    for index in [0, 8, 14] {
        let mut malformed = mode;
        malformed[index] = 0xff;
        assert!(run(&mut disk, &select, &mut malformed).is_err());
    }

    select[8] = 1;
    assert!(run(&mut disk, &select, &mut [0]).is_err());
    let mut most  = [0x5a, 0, 0x3f, 0, 0, 0, 0, 0, 72, 0];
    let mut pages = [0; 72];
    run(&mut disk, &most, &mut pages).unwrap();
    most[0] = 0x55;
    most[1] = 0x10;
    most[2] = 0;
    pages[..8].fill(0);
    pages[8] = 0x3f;
    assert!(run(&mut disk, &most, &mut pages).is_err());
    let mut side_one = WRITE;
    side_one[5] = 18;
    run(&mut disk, &WRITE, &mut [1; BLOCK]).unwrap();
    run(&mut disk, &side_one, &mut [2; BLOCK]).unwrap();

    for index in [0, 1, 4, 11] {
        let mut invalid = TRACK;
        invalid[index] = 0xff;
        assert!(run(&mut disk, &FORMAT, &mut invalid).is_err());
    }

    let mut invalid = FORMAT;
    invalid[2] = 80;
    let mut invalid_side = TRACK;
    invalid_side[1] = 0xb1;
    assert!(run(&mut disk, &invalid, &mut invalid_side).is_err());
    assert!(run(&mut disk, &invalid, &mut TRACK.clone()).is_err());
    let mut block = [0; BLOCK];
    run(&mut disk, &READ, &mut block).unwrap();
    assert_eq!(block, [1; BLOCK]);
    let mut list = TRACK;
    list[1] = 0xb1;
    run(&mut disk, &FORMAT, &mut list).unwrap();
    run(&mut disk, &READ, &mut block).unwrap();
    assert_eq!(block, [1; BLOCK]);
    side_one[0] = 0x28;
    run(&mut disk, &side_one, &mut block).unwrap();
    assert_eq!(block, [0xf6; BLOCK]);
    list[1] = 0xa0;
    run(&mut disk, &FORMAT, &mut list).unwrap();
    run(&mut disk, &READ, &mut block).unwrap();
    assert_eq!(block, [0xf6; BLOCK]);
}

#[test]
fn ufi_rejects_short_mode_and_ambiguous_format() {
    let mut slots = [Sector::EMPTY; 2];
    let mut disk  = attach("UFI", "Floppy")
                        .ram_floppy(0, DISK, false, &mut slots)
                        .unwrap();
    assert_eq!(
        run(&mut disk, &padded(&[0x1a]), &mut []),
        Err(Sense::BAD_OPCODE)
    );
    disk.reset();
    let mut whole = TRACK;
    whole[1] = 0xa0;
    let mut format = padded(&FORMAT);
    format[2] = 1;
    assert!(run(&mut disk, &format, &mut whole).is_err());
}

#[test]
fn bot_write_and_verify_then_read_across_reset() {
    use crate::{
        split_usb::{FLOPPY, Split},
        transport::{Phase, Pipe},
    };

    for name in ["SCSI", "UFI"] {
        let     plan  = attach(name, "Floppy");
        let mut owner = Split::default();
        assert!(owner.configure(&plan));
        let mut slots  = [Sector::EMPTY];
        let mut disk   = plan
                             .ram_floppy(1, Medium::Synthetic720, false, &mut slots)
                             .unwrap();
        let mut packet = [0; 31];
        packet[..4]  .copy_from_slice(b"USBC");
        packet[8..12].copy_from_slice(&(BLOCK as u32).to_le_bytes());
        packet[13] = 1;
        packet[14] = if name == "SCSI" { 10 } else { 12 };
        packet[23] = 1;

        for (opcode, pipe) in [(0x2e, Pipe::Out), (0x28, Pipe::In)] {
            packet[4]  = opcode;
            packet[12] = if pipe == Pipe::In { 0x80 } else { 0 };
            packet[15] = opcode;
            let (role, request) = owner.command(FLOPPY, &packet).unwrap();
            assert!(matches!(role, crate::backup_identity::Role::DriveB));
            let     (_, transport) = owner.floppy_io().unwrap();
            let mut bytes          = [0; BLOCK];

            if pipe == Pipe::Out {
                transport.plan(Out(BLOCK as u32)).unwrap();
                bytes.fill(0x55);
            } else {
                disk.reset();
                transport.plan(In(BLOCK as u32)).unwrap();
            }

            assert_eq!(transport.phase(), Phase::Transfer(pipe));
            assert!(transport.take_status().is_err());
            assert_eq!(disk.execute(&request, &mut bytes), Ok(BLOCK));
            assert_eq!(bytes,                              [0x55; BLOCK]);
            transport.progress(pipe, BLOCK as u32).unwrap();
            transport.finish(true).unwrap();
            let status = transport.take_status().unwrap();
            assert_eq!(&status[4..], &[opcode, 0, 0, 0, 0, 0, 0, 0, 0]);
            transport.status_sent().unwrap();
        }
    }
}

#[test]
fn every_track_side_on_both_geometries() {
    const CYLINDERS: u8 = 80;
    const SIDES    : u8 =  2;

    for profile in ["UFI", "SCSI"] {
        for medium in [Medium::Synthetic720, Medium::Synthetic1440] {
            let mut disk       = attach(profile, "Floppy")
                                     .ram_floppy(0, medium, false, &mut [])
                                     .unwrap();
            let mut descriptor = TRACK;
            descriptor[4..8].copy_from_slice(&medium.blocks().to_be_bytes());
            let mut block   = [0; BLOCK];
            let     sectors = medium.blocks() / u32::from(CYLINDERS * SIDES);

            for cylinder in 0..CYLINDERS {
                for side in 0..SIDES {
                    let mut format = FORMAT;
                    format[2]     = cylinder;
                    descriptor[1] = 0xb0 | side;
                    assert_eq!(
                        run(&mut disk, &format, &mut descriptor),
                        Ok(descriptor.len())
                    );
                    let first = u32::from(cylinder * SIDES + side) * sectors;
                    assert_eq!(disk.motion(), (true, first));

                    for address in [first, first + sectors - 1] {
                        let mut read = padded(&READ);
                        read[2..6].copy_from_slice(&address.to_be_bytes());
                        let width = if profile == "UFI" { 12 } else { 10 };
                        run(&mut disk, &read[..width], &mut block).unwrap();
                        assert_eq!(block, [0xf6; BLOCK]);
                    }
                }
            }
        }
    }
}

#[test]
fn writable_geometry_stops_at_the_last_side_and_preserves_its_neighbor() {
    for profile in ["UFI", "SCSI"] {
        let owner = attach(profile, "Floppy");

        for unsupported in [
            Medium::Synthetic360,
            Medium::Synthetic1200,
            Medium::Synthetic2880,
        ] {
            assert!(owner.ram_floppy(0, unsupported, false, &mut []).is_err());
        }

        for (medium, capacity, sectors) in [
            (Medium::Synthetic720,  1440u32,  9),
            (Medium::Synthetic1440,    2880, 18),
        ] {
            let mut slots      = [Sector::EMPTY; 2];
            let mut disk       = owner.ram_floppy(0, medium, false, &mut slots).unwrap();
            let mut format     = FORMAT;
            let mut descriptor = TRACK;
            descriptor[4..8].copy_from_slice(&capacity.to_be_bytes());
            descriptor[1] = 0xb1;
            let boundary = capacity - sectors;
            let width    = if profile == "UFI" { 12 } else { 10 };

            for address in [boundary - 1, boundary] {
                let mut write = padded(&WRITE);
                write[2..6].copy_from_slice(&address.to_be_bytes());
                run(&mut disk, &write[..width], &mut [0x75; BLOCK]).unwrap();
            }

            format[2] = 79;
            run(&mut disk, &format, &mut descriptor).unwrap();
            format[2] = 80;
            assert_eq!(
                run(&mut disk, &format, &mut descriptor),
                Err(Sense::BadParameter)
            );
            assert_eq!(disk.motion(), (true, boundary));
            disk.reset();

            for (address, expected) in
                [(boundary - 1, 0x75), (boundary, 0xf6), (capacity - 1, 0xf6)]
            {
                let mut read = padded(&READ);
                read[2..6].copy_from_slice(&address.to_be_bytes());
                let mut block = [0; BLOCK];
                run(&mut disk, &read[..width], &mut block).unwrap();
                assert_eq!(block, [expected; BLOCK]);
            }
        }
    }
}

/// #29. Reproduce the media byte discrepancy on both supported RAM
/// profiles. Never infer one FAT copy from another or "repair" a host byte.
#[test]
fn formatted_media_preserves_independent_host_descriptor_bytes() {
    const BPB_MEDIA: usize = 21;
    const FAT_START: u8    =  1;

    for profile in ["UFI", "SCSI"] {
        for (medium, blocks, fat_sectors) in [
            (Medium::Synthetic720,  1440u32, 3),
            (Medium::Synthetic1440,    2880, 9),
        ] {
            let     locations  = [(0, BPB_MEDIA), (FAT_START, 0), (FAT_START + fat_sectors, 0)];
            let mut slots      = [Sector::EMPTY; 3];
            let mut disk       = attach(profile, "Floppy")
                                     .ram_floppy(0, medium, false, &mut slots)
                                     .unwrap();
            let mut parameters = TRACK;
            parameters[1] = 0xa0;
            parameters[4..8].copy_from_slice(&blocks.to_be_bytes());
            assert_eq!(
                run(&mut disk, &FORMAT, &mut parameters),
                Ok(parameters.len())
            );
            let mut read  = padded(&READ);
            let mut write = padded(&WRITE);

            let width = if profile == "UFI" {
                read.len()
            } else {
                READ.len()
            };

            for markers in [[0xf9; 3], [0; 3], [0xf9, 0, 0xf9], [0, 0xf9, 0]] {
                let mut expected = [[0; BLOCK]; 3];

                for (index, (sector, offset)) in locations.into_iter().enumerate() {
                    write[5] = sector;
                    expected[index].fill(sector + 1);
                    expected[index][offset] = markers[index];
                    let mut input = expected[index];
                    assert_eq!(run(&mut disk, &write[..width], &mut input), Ok(BLOCK));
                }

                for (index, (sector, _)) in locations.into_iter().enumerate() {
                    read[5] = sector;
                    let mut output = [0; BLOCK];
                    assert_eq!(run(&mut disk, &read[..width], &mut output), Ok(BLOCK));
                    assert_eq!(output,                                      expected[index]);
                }
            }
        }
    }
}

#[test]
fn short_parameter_payload_never_formats() {
    let mut drive = attach("SCSI", "Floppy")
                        .ram_floppy(0, DISK, false, &mut [])
                        .unwrap();

    for (transfer, length) in [(In(12), 12), (Out(12), 11)] {
        let mut descriptor = TRACK;
        assert_eq!(
            drive.execute(&command(&FORMAT, transfer), &mut descriptor[..length]),
            Err(Sense::ABORTED)
        );
    }

    assert_eq!(drive.motion(), (false, 0));
}
