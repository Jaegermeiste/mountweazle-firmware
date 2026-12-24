// SPDX-License-Identifier: MIT
//! Wire-level integration checks for synthetic storage and diagnostic LUNs.
#[path = "support/ram.rs"]
mod ram;

use mountweazle_core::composite::{Drained, Reply};
use mountweazle_core::diagnostic_disk::{DISK_SECTORS, START};
use mountweazle_core::scsi::BLOCK;
use mountweazle_core::transport::{Error, Phase, Pipe};
use ram::{Endpoints as Device, PACKET};

fn cbw(cdb: &[u8], length: u32, input: bool) -> [u8; 31] {
    let mut wire = [0; 31];
    wire[..8]  .copy_from_slice(b"USBCtest");
    wire[8..12].copy_from_slice(&length.to_le_bytes());
    wire[12] = if input { 128 } else { 0 };
    wire[14] = cdb.len() as u8;
    wire[15..15 + cdb.len()].copy_from_slice(cdb);
    wire
}

fn rw(write: bool, lba: u32, count: u16) -> [u8; 10] {
    let mut cdb = [0; 10];
    cdb[0] = if write { 0x2a } else { 0x28 };
    cdb[2..6].copy_from_slice(&lba.to_be_bytes());
    cdb[7..9].copy_from_slice(&count.to_be_bytes());
    cdb
}

fn input(device: &mut Device) -> Vec<u8> {
    let mut packet       = [0; PACKET];
    let     packet_bytes = device.bulk_in(&mut packet).unwrap();
    packet[..packet_bytes].to_vec()
}

fn status(device: &mut Device, residue: u32, code: u8) {
    let mut expected = b"USBStest".to_vec();
    expected.extend(residue.to_le_bytes());
    expected.push  (code);
    assert_eq!(input(device), expected);
}

fn read_blocks(device: &mut Device, lba: u32, count: u16) -> Vec<u8> {
    let bytes = usize::from(count) * BLOCK;
    device
        .bulk_out(&cbw(&rw(false, lba, count), bytes as u32, true))
        .unwrap();
    let mut data = Vec::new();

    for _ in 0..bytes / PACKET {
        data.extend(input(device));
    }

    status(device, 0, 0);
    data
}

fn sense(device: &mut Device, key: u8, asc: u8) {
    device
        .bulk_out(&cbw(&[3, 0, 0, 0, 18, 0], 18, true))
        .unwrap();
    let sense_data = input(device);
    assert_eq!(
        (
            sense_data.len(),
            sense_data[0],
            sense_data[2],
            sense_data[7],
            sense_data[12],
            sense_data[13]
        ),
        (18, 0x70, key, 10, asc, 0)
    );
    status(device, 0, 0);
}

#[path = "support/diagnostic_root.rs"]
pub mod diagnostic_root;
use diagnostic_root::{CONFIG_ENTRY, EXTRA_ENTRY};

#[test]
fn readiness_identity_and_capacity() {
    let mut device = Device::default();
    device.bulk_out(&cbw(&[0; 6], 0, false)).unwrap();
    status(&mut device, 0, 0);
    device
        .bulk_out(&cbw(&[0x12, 0, 0, 0, 36, 0], 64, true))
        .unwrap();
    let response = input(&mut device);
    assert_eq!( response.len(),                   36);
    assert_eq!(&response[8..32],                  b"MW TEST RAM SCRATCH     ");
    assert_eq!( device.bulk_in(&mut [0; PACKET]), Err(Error::WrongPhase));
    device.clear_halt(Pipe::In).unwrap();
    status(&mut device, 28, 0);
    device
        .bulk_out(&cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true))
        .unwrap();
    assert_eq!(input(&mut device), [0, 0, 0, 1, 0, 0, 2, 0]);
    status(&mut device, 0, 0);
}

#[test]
fn write_and_read_multiple_packets_with_neighbor_preservation() {
    let mut device = Device::default();
    let mut data   = vec![0; BLOCK];

    for (i, byte) in data.iter_mut().enumerate() {
        *byte = i as u8;
    }

    data[..4].copy_from_slice(b"USBC");
    device.bulk_out(&cbw(&rw(true, 1, 1), 512, false)).unwrap();

    for packet in data.chunks(PACKET) {
        device.bulk_out(packet).unwrap();
    }

    status(&mut device, 0, 0);
    let blocks = read_blocks(&mut device, 0, 2);
    assert_eq!(&blocks[..BLOCK], &[0; BLOCK]);
    assert_eq!(&blocks[BLOCK..],  data);
}

#[test]
fn invalid_commands_report_sense_and_preserve_media() {
    let mut device = Device::default();

    for (cdb, asc) in [
        (rw(false, u32::MAX, 1).to_vec(), 0x21),
        (rw(true, 1, 2).to_vec(),         0x21),
        (vec![0xff; 6],                   0x20),
        (vec![0x12, 1, 0, 0, 36, 0],      0x24),
        (vec![0x28; 6],                   0x24),
    ] {
        device.bulk_out(&cbw(&cdb, 0, false)).unwrap();
        status(&mut device, 0, 1);
        sense(&mut device, 5, asc);
        sense(&mut device, 0, 0);
    }

    device.bulk_out(&cbw(&rw(false, 0, 0), 0, true)).unwrap();
    status(&mut device, 0, 0);
    assert_eq!(read_blocks(&mut device, 0, 2), vec![0; 2 * BLOCK]);
}

#[test]
fn interrupted_replacement_never_replays_or_partially_activates() {
    let mut device = Device::default();
    device.bulk_out(&cbw(&rw(true, 0, 1), 512, false)).unwrap();

    for _ in 0..8 {
        device.bulk_out(&[0x55; PACKET]).unwrap();
    }

    status(&mut device, 0, 0);

    for reset in [false, true] {
        device.bulk_out(&cbw(&rw(true, 0, 1), 512, false)).unwrap();
        device.bulk_out(&[0xaa; PACKET]).unwrap();

        if reset {
            device.reset();
            assert_eq!(device.bulk_out(&[0xbb; PACKET]), Err(Error::WrongPhase));
            assert_eq!(device.clear_halt(Pipe::Out),     Err(Error::WrongPhase));
            device.clear_halt(Pipe::In).unwrap();
            device.clear_halt(Pipe::Out).unwrap();
        } else {
            device.bulk_out(&[0xcc; 3]).unwrap();
            device.clear_halt(Pipe::Out).unwrap();
            status(&mut device, 512, 1);
            sense(&mut device, 0xb, 0);
        }

        assert_eq!(read_blocks(&mut device, 0, 1), vec![0x55; BLOCK]);
    }
}

#[test]
fn wrong_direction_blocks_write_and_requires_recovery() {
    let mut device = Device::default();
    device.bulk_out(&cbw(&rw(true, 0, 1), 512, true)).unwrap();
    assert_eq!(
        device.device.transport.phase(),
        Phase::HaltForStatus(Pipe::In)
    );
    device.clear_halt(Pipe::In).unwrap();
    status(&mut device, 512, 2);
    assert_eq!(device.device.transport.phase(), Phase::HaltBoth);
    device.reset();
    device.clear_halt(Pipe::In).unwrap();
    device.clear_halt(Pipe::Out).unwrap();
    assert_eq!(read_blocks(&mut device, 0, 1), vec![0; BLOCK]);
}

#[test]
fn ram_slots_apply_backpressure_and_reset_cancels_unconsumed_packets() {
    let mut ep     = ram::Endpoints::default();
    let mut packet = [0; PACKET];
    let     ready  = cbw(&[0; 6], 0, false);
    assert_eq!(ep.queue_out(&[0; 65]), Err(Error::InvalidCount));
    ep.queue_out(&ready).unwrap();
    assert_eq!(ep.queue_out(&ready), Err(Error::WrongPhase));
    ep.reset();
    assert_eq!(ep.service_out(), Err(Error::WrongPhase));
    ep.clear_halt(Pipe::In).unwrap();
    ep.clear_halt(Pipe::Out).unwrap();
    ep.queue_out(&cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true))
        .unwrap();
    ep.service_out().unwrap();
    ep.queue_in().unwrap();
    assert_eq!(ep.queue_in(),                       Err(Error::WrongPhase));
    assert_eq!(ep.device.transport.phase(),         Phase::Transfer(Pipe::In));
    assert_eq!(ep.consume_in(&mut packet).unwrap(), 8);
    assert_eq!(packet[..8],                         [0, 0, 0, 1, 0, 0, 2, 0]);
    ep.queue_in().unwrap();
    assert_eq!(ep.device.transport.phase(), Phase::StatusInFlight);
    assert_eq!(ep.queue_out(&ready),        Err(Error::WrongPhase));
    ep.reset();
    assert_eq!(ep.consume_in(&mut packet), Err(Error::WrongPhase));
    ep.clear_halt(Pipe::In).unwrap();
    ep.clear_halt(Pipe::Out).unwrap();
    ep.queue_out(&ready).unwrap();
    ep.service_out().unwrap();
    ep.queue_in().unwrap();
    assert_eq!( ep.consume_in(&mut packet).unwrap(), 13);
    assert_eq!(&packet[..13],                        b"USBStest\0\0\0\0\0");
    assert_eq!( ep.device.transport.phase(),         Phase::AwaitCommand);
}

#[test]
fn ep0_routes_only_bot_requests_and_drains_packets_before_reset_ack() {
    use mountweazle_core::control::{Action, dispatch};

    let     get    = [0xa1, 0xfe, 0, 0, 2, 0, 1, 0];
    let     reset  = [0x21, 0xff, 0, 0, 2, 0, 0, 0];
    let mut device = Device::default();
    device.bulk_out(&cbw(&[0; 6], 0, false)).unwrap();
    device.queue_in().unwrap();

    for (field, byte, expected) in [
        (0, 0x21, Action::Stall),
        (0, 0x81, Action::Unhandled),
        (1, 0xfd, Action::Stall),
        (2,    1, Action::Stall),
        (3,    1, Action::Stall),
        (4,    1, Action::Unhandled),
        (5,    1, Action::Stall),
        (6,    0, Action::Stall),
        (7,    1, Action::Stall),
    ] {
        let mut altered = get;
        altered[field] = byte;
        assert_eq!(dispatch(altered, 2, 0), expected);
    }

    for lun in 0..=15 {
        assert_eq!(dispatch(get, 2, lun), Action::ReplyMaxLun(lun));
    }

    assert_eq!(dispatch(get, 2, 16),                Action::Stall);
    assert_eq!(device.device.transport.phase(),     Phase::StatusInFlight);
    assert_eq!(device.control(reset),               Reply::Ack);
    assert_eq!(device.consume_in(&mut [0; PACKET]), Err(Error::WrongPhase));
    assert_eq!(device.device.transport.phase(),     Phase::ClearInAfterReset);
    device.clear_halt(Pipe::In).unwrap();
    device.clear_halt(Pipe::Out).unwrap();
    assert_eq!(device.control(get), Reply::MaxLun(0));
    device.bulk_out(&cbw(&[0; 6], 0, false)).unwrap();
    status(&mut device, 0, 0);
}

#[test]
fn diagnostic_lun_reads_status_and_rejects_protected_multiblock_write() {
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut device    = Device::diagnostic(b"generation=7", b"known good", &mut workspace);
    device
        .bulk_out(&cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true))
        .unwrap();
    let mut capacity = (DISK_SECTORS - 1).to_be_bytes().to_vec();
    capacity.extend(512u32.to_be_bytes());
    assert_eq!(input(&mut device), capacity);
    status(&mut device, 0, 0);
    let original = read_blocks(&mut device, START + 2, 2);
    assert_eq!(&original[512..524], b"generation=7");
    let mut proposed = original.clone();
    proposed[CONFIG_ENTRY] = 0xe5;
    device
        .bulk_out(&cbw(&rw(true, START + 2, 2), 1024, false))
        .unwrap();

    for pkt in proposed.chunks(PACKET) {
        device.bulk_out(pkt).unwrap();
    }

    if device.device.transport.phase() == Phase::HaltForStatus(Pipe::Out) {
        device.clear_halt(Pipe::Out).unwrap();
    }

    status(&mut device, 1024, 1);
    sense(&mut device, 7, 0x27);
    assert_eq!(read_blocks(&mut device, START + 2, 2), original);
    device
        .bulk_out(&cbw(&rw(true, START + 8, 1), 512, false))
        .unwrap();

    for _ in 0..8 {
        device.bulk_out(&[0x57; 64]).unwrap();
    }

    status(&mut device, 0, 0);
    assert_eq!(read_blocks(&mut device, START + 8, 1), vec![0x57; 512]);
}

#[test]
fn diagnostic_write_success_requires_verified_durable_marker() {
    let mut ws     = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut device = Device::diagnostic(b"status", b"active", &mut ws);
    let mut value  = 0x51;

    for cut in [None, Some(513), Some(6143), None] {
        if let Some(cut_offset) = cut {
            device.cut_next_checkpoint(cut_offset);
        }

        value += 1;
        device
            .bulk_out(&cbw(&rw(true, START + 8, 1), 512, false))
            .unwrap();

        for _ in 0..8 {
            device.bulk_out(&[value; 64]).unwrap();
        }

        if cut.is_some() {
            assert_eq!(
                device.device.transport.phase(),
                Phase::HaltForStatus(Pipe::Out)
            );
            device.clear_halt(Pipe::Out).unwrap();
            status(&mut device, 512, 1);
            sense(&mut device, 3, 0x0c);
            assert_eq!(read_blocks(&mut device, START + 8, 1), vec![0x52; 512]);
        } else {
            status(&mut device, 0, 0);
            assert_eq!(read_blocks(&mut device, START + 8, 1), vec![value; 512]);
        }
    }
}

#[test]
fn synthetic_luns_share_one_bot_pair_and_keep_sense_independent() {
    let mut ws     = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut device = Device::diagnostic(b"status", b"active", &mut ws);
    device.enable_synthetic_luns();
    assert_eq!(
        device.control([0xa1, 0xfe, 0, 0, 2, 0, 1, 0]),
        Reply::MaxLun(2)
    );

    for (lun, blocks) in [(1, 2880u32), (2, 1440)] {
        let mut wrapper = cbw(&rw(false, 0, 1), 512, true);
        wrapper[13] = lun;
        device.bulk_out(&wrapper).unwrap();
        let mut boot = vec![];

        for _ in 0..8 {
            boot.extend(input(&mut device));
        }

        status(&mut device, 0, 0);
        assert_eq!(u32::from(u16::from_le_bytes([boot[19], boot[20]])), blocks);
    }

    let mut write = cbw(&rw(true, 0, 1), 512, false);
    write[13] = 1;
    device.bulk_out(&write).unwrap();
    device.clear_halt(Pipe::Out).unwrap();
    status(&mut device, 512, 1);
    sense(&mut device, 0, 0);
    let mut wrapper = cbw(&[3, 0, 0, 0, 18, 0], 18, true);
    wrapper[13] = 1;
    device.bulk_out(&wrapper).unwrap();
    let data = input(&mut device);
    assert_eq!((data[2], data[12]), (7, 0x27));
    status(&mut device, 0, 0);
    assert_eq!(&read_blocks(&mut device, 1, 1)[..8], b"EFI PART");
}

#[test]
fn ufi_current_capacity_matches_read_capacity_and_fat12() {
    use mountweazle_core::scsi::Medium;

    for medium in [Medium::Synthetic720, Medium::Synthetic1440] {
        let mut device   = Device::ufi(medium);
        let mut expected = vec![0, 0, 0, 8];
        expected.extend(medium.blocks().to_be_bytes());
        expected.extend([2, 0, 2, 0]);

        for alloc in [0u16, 1, 4, 11, 12, 13, 256, 65535] {
            let mut command = [0x23, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            command[7..9].copy_from_slice(&alloc.to_be_bytes());
            device.bulk_out(&cbw(&command, alloc.into(), true)).unwrap();

            if alloc != 0 {
                assert_eq!(input(&mut device), expected[..usize::from(alloc.min(12))]);
            }

            if alloc > 12 {
                assert_eq!(
                    device.device.transport.phase(),
                    Phase::HaltForStatus(Pipe::In)
                );
                device.clear_halt(Pipe::In).unwrap();
            }

            status(&mut device, u32::from(alloc.saturating_sub(12)), 0);
        }

        let mut command = [0; 12];
        command[0] = 0x25;
        device.bulk_out(&cbw(&command, 8, true)).unwrap();
        let mut capacity = (medium.blocks() - 1).to_be_bytes().to_vec();
        capacity.extend(512u32.to_be_bytes());
        assert_eq!(input(&mut device), capacity);
        status(&mut device, 0, 0);
        command[..10].copy_from_slice(&rw(false, 0, 1));
        device.bulk_out(&cbw(&command, 512, true)).unwrap();
        let boot: Vec<_> = (0..8).flat_map(|_| input(&mut device)).collect();
        assert_eq!(boot[19..21], (medium.blocks() as u16).to_le_bytes());
        assert_eq!(boot[510..],  [0x55, 0xaa]);
        status(&mut device, 0, 0);
    }
}

#[test]
fn ufi_read_probe_rejects_cross_subclass_and_unsupported_fields() {
    use mountweazle_core::scsi::{Medium, Sense, prepare, prepare_ufi_read};
    let mut reply  = [0; mountweazle_core::scsi::REPLY_BYTES];
    let     medium = Medium::Synthetic720;
    let     valid  = [0x23, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0, 0];
    assert!(prepare(&valid, Sense::default(), medium, &mut reply).is_err());

    for other in [Medium::Diagnostic, Medium::Scratch] {
        assert!(prepare_ufi_read(&valid, Sense::default(), other, &mut reply).is_err());
    }

    for cdb_bytes in 0..=16 {
        let mut cmd = valid.to_vec();
        cmd.resize(cdb_bytes, 0);
        assert_eq!(
            prepare_ufi_read(&cmd, Sense::default(), medium, &mut reply).is_ok(),
            cdb_bytes == 12
        );
    }

    for i in [1, 2, 3, 4, 5, 6, 9, 10, 11] {
        let mut cmd = valid;
        cmd[i] = 0xff;
        assert!(prepare_ufi_read(&cmd, Sense::default(), medium, &mut reply).is_err());
    }

    for op in [0x25, 0x28, 0x2a] {
        let mut cmd = [0; 12];
        cmd[0] = op;
        assert!(prepare_ufi_read(&cmd[..10], Sense::default(), medium, &mut reply).is_err());

        if op == 0x2a {
            cmd[8] = 1; // a nonempty write to the protected fixture
        }

        assert_eq!(
            prepare_ufi_read(&cmd, Sense::default(), medium, &mut reply).is_ok(),
            op != 0x2a
        );
        cmd[11] = 1;
        assert!(prepare_ufi_read(&cmd, Sense::default(), medium, &mut reply).is_err());
    }
}

#[test]
fn late_out_data_and_status_cannot_complete_identical_reissued_commands() {
    for status_phase in [false, true] {
        let mut device  = Device::default();
        let     cmd     = cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true);
        let     old_out = device.queue_out(&cmd).unwrap();
        device.finish_out(old_out).unwrap();

        if status_phase {
            assert_eq!(input(&mut device).len(), 8);
        }

        let     old_in = device.queue_in().unwrap();
        let mut buf    = [0xaa; PACKET];
        device.begin_reset();
        assert_eq!(device.drain_reset(false),          None);
        assert_eq!(device.finish_in(old_in, &mut buf), Err(Error::WrongPhase));
        assert!(device.queue_out(&cmd).is_err());
        assert_eq!(device.drain_reset(true), Some(Drained::AckClassReset));
        device.clear_halt(Pipe::In).unwrap();
        device.clear_halt(Pipe::Out).unwrap();
        let new_out = device.queue_out(&cmd).unwrap();
        assert_eq!(device.finish_out(old_out), Err(Error::WrongPhase));
        device.finish_out(new_out).unwrap();

        if status_phase {
            assert_eq!(input(&mut device).len(), 8);
        }

        let new_in = device.queue_in().unwrap();
        assert_eq!(device.finish_in(old_in, &mut buf), Err(Error::WrongPhase));
        assert_eq!(buf,                                [0xaa; PACKET]);
        assert_eq!(
            device.finish_in(new_in, &mut buf).unwrap(),
            if status_phase { 13 } else { 8 }
        );
        assert_eq!(device.finish_in(new_in, &mut buf), Err(Error::WrongPhase));

        if !status_phase {
            status(&mut device, 0, 0);
        }

        assert_eq!(device.device.transport.phase(), Phase::AwaitCommand);
    }
}

#[test]
fn ufi_identity_and_sense_survive_interleaved_diagnostic_traffic() {
    use mountweazle_core::{flash_service::State, scsi::Medium};
    let mut device = Device::ufi(Medium::Synthetic1440);

    for op in [0, 3, 0x12] {
        for pos in 1..12 {
            if pos == 4 && op != 0 {
                continue;
            }

            let mut invalid = [0; 12];
            invalid[0]   = op;
            invalid[pos] = 1;
            device.bulk_out(&cbw(&invalid, 0, false)).unwrap();
            status(&mut device, 0, 1);
        }
    }

    for allocation_bytes in [8, 18, 18] {
        let mut sense = [0; 12];
        sense[0] = 3;
        sense[4] = allocation_bytes;
        device
            .bulk_out(&cbw(&sense, allocation_bytes.into(), true))
            .unwrap();
        let data = input(&mut device);
        assert_eq!(&data[..8], &[0x70, 0, 5, 0, 0, 0, 0, 10]);

        if allocation_bytes == 18 {
            assert_eq!(data[12], 0x24);
        }

        status(&mut device, 0, 0);
    }

    device.bulk_out(&cbw(&[0; 12], 0, false)).unwrap();
    status(&mut device, 0, 0);
    device
        .bulk_out(&cbw(&[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18, true))
        .unwrap();
    assert_eq!(input(&mut device)[2], 0);
    status(&mut device, 0, 0);
    let cmd = [0x12, 0, 0, 0, 36, 0, 0, 0, 0, 0, 0, 0];
    device.bulk_out(&cbw(&cmd, 36, true)).unwrap();
    let io = device.io.diagnostics().unwrap();
    let id = io.arm_out().unwrap();
    assert_eq!(io.received(id, b"STATUS\n", State::Pending), Some(7));
    let (ack, reply) = io.send().unwrap();
    let data         = input(&mut device);
    assert_eq!(&data[..5],  &[0, 0x80, 0, 1, 31]);
    assert_eq!(&data[32..],  b"0.01");
    let old = device.queue_in().unwrap();
    device.control([0x21, 0xff, 0, 0, 2, 0, 0, 0]);
    assert!(device.finish_in(old, &mut [0; 64]).is_err());
    assert_eq!(reply, b"journal pending\r\n");
    assert!(device.io.diagnostics().unwrap().sent(ack));
    device.clear_halt(Pipe::In).unwrap();
    device.clear_halt(Pipe::Out).unwrap();
    device.bulk_out(&cbw(&cmd, 36, true)).unwrap();
    assert_eq!(input(&mut device), data);
    status(&mut device, 0, 0);
}

#[test]
fn logical_identity_uses_role_not_lun_geometry_or_backup_domain() {
    use mountweazle_core::{
        backup_identity::{Role::*, backup_id, lun_id},
        scsi::{Operation, UnitSerial},
    };
    // Python hashlib.sha256(domain + bytes(range(12))) independent vectors.
    let uid      = [0x03020100, 0x07060504, 0x0b0a0908];
    let expected = [
        (DriveA,      b"9cf9b56f52882fd0019f0143"),
        (DriveB,      b"fff935019b38535bef3dd467"),
        (Diagnostics, b"f819f06aa3faf9061304b643"),
    ];
    let mut reply = [0; mountweazle_core::scsi::REPLY_BYTES];

    for order in [[0, 1, 2], [2, 0, 1], [1, 2, 0]] {
        for i in order {
            let (role, golden) = expected[i];
            let id             = UnitSerial::new(role, uid).unwrap();
            assert_ne!(lun_id(role, uid).unwrap(), backup_id(uid));
            assert!(UnitSerial::new(role, [0; 3]).is_none());
            assert!(UnitSerial::new(role, [u32::MAX; 3]).is_none());
            assert!(matches!(
                id.inquiry(&[0x12, 1, 0, 0, 6, 0], &mut reply),
                Ok(Operation::Reply(6))
            ));
            assert_eq!(&reply[..6], &[0, 0, 0, 2, 0, 0x80]);

            for alloc in [0, 1, 4, 27, 28, 255] {
                let Ok(Operation::Reply(reply_bytes)) =
                    id.inquiry(&[0x12, 1, 0x80, 0, alloc, 0], &mut reply)
                else {
                    panic!()
                };
                assert_eq!( reply_bytes,   usize::from(alloc.min(28)));
                assert_eq!(&reply[..4],   &[0, 0x80, 0, 24]);
                assert_eq!(&reply[4..28],  golden);
            }

            for bad in [
                [0x12, 0, 0x80, 0, 28, 0],
                [0x12, 1, 0x83, 0, 28, 0],
                [0x12, 1,    0, 0, 28, 1],
            ] {
                assert!(id.inquiry(&bad, &mut reply).is_err());
            }
        }
    }

    let mut unique = std::collections::HashSet::new();

    for uid_word in 1..=1024 {
        for role in [DriveA, DriveB, Diagnostics] {
            assert!(unique.insert(lun_id(role, [uid_word, 2, 3]).unwrap()));
        }
    }
}

#[test]
fn transparent_roles_keep_serial_and_geometry_across_lun_orders() {
    use mountweazle_core::backup_identity::Role::*;
    const FIXTURE_UID: [u32; 3] = [0x03020100, 0x07060504, 0x0b0a0908];
    const LUN_OFFSET : usize    = 13;
    let mut layouts = 0;

    for (index, order) in [
        [Diagnostics, DriveA,      DriveB],
        [Diagnostics, DriveB,      DriveA],
        [DriveA,      Diagnostics, DriveB],
        [DriveA,      DriveB,      Diagnostics],
        [DriveB,      Diagnostics, DriveA],
        [DriveB,      DriveA,      Diagnostics],
    ]
    .into_iter()
    .enumerate()
    {
        for count in 1..=order.len() {
            // Adjacent permutations have the same single-role prefix.
            if count == 1 && index % 2 != 0 {
                continue;
            }

            layouts += 1;

            for _ in 0..2 {
                let mut workspace =  mountweazle_core::diagnostic_fat::Workspace::empty();
                let mut device    =  Device::diagnostic(b"status", b"active", &mut workspace);
                let     roles     = &order[..count];
                device.configure_roles(roles);
                device.identify_synthetic_luns(FIXTURE_UID).unwrap();
                assert_eq!(
                    device.control([0xa1, 0xfe, 0, 0, 2, 0, 1, 0]),
                    Reply::MaxLun((count - 1) as u8)
                );

                for (lun, role) in roles.iter().enumerate().rev() {
                    let (serial, blocks) = match role {
                        Diagnostics => (b"f819f06aa3faf9061304b643", DISK_SECTORS),
                        DriveA      => (b"9cf9b56f52882fd0019f0143", 2880),
                        DriveB      => (b"fff935019b38535bef3dd467", 1440),
                    };

                    let mut inquiry = cbw(&[0x12, 1, 0x80, 0, 28, 0], 28, true);
                    inquiry[LUN_OFFSET] = lun as u8;
                    device.bulk_out(&inquiry).unwrap();
                    assert_eq!(&input(&mut device)[4..], serial);
                    status(&mut device, 0, 0);
                    let mut capacity = cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true);
                    capacity[LUN_OFFSET] = lun as u8;
                    device.bulk_out(&capacity).unwrap();
                    let mut expected = (blocks - 1).to_be_bytes().to_vec();
                    expected.extend((BLOCK as u32).to_be_bytes());
                    assert_eq!(input(&mut device), expected);
                    status(&mut device, 0, 0);

                    if *role != Diagnostics {
                        // Captured Windows format-time variant, including reordered roles.
                        let mut echoed =
                            cbw(&[0x25, (lun as u8) << 5, 0, 0, 0, 0, 0, 0, 0, 0], 8, true);
                        echoed[LUN_OFFSET] = lun as u8;
                        device.bulk_out(&echoed).unwrap();
                        assert_eq!(input(&mut device), expected);
                        status(&mut device, 0, 0);
                        let mut write = cbw(&rw(true, 0, 1), BLOCK as u32, false);
                        write[LUN_OFFSET] = lun as u8;
                        device.bulk_out(&write).unwrap();
                        device.clear_halt(Pipe::Out).unwrap();
                        status(&mut device, BLOCK as u32, 1);
                    }
                }

                // Read sense in the opposite order. Neither the diagnostic
                // slot nor another drive may consume a pending protection error.
                for (lun, role) in roles.iter().enumerate() {
                    let mut request = cbw(&[3, 0, 0, 0, 18, 0], 18, true);
                    request[LUN_OFFSET] = lun as u8;
                    device.bulk_out(&request).unwrap();
                    let response = input(&mut device);

                    let expected = if *role == Diagnostics {
                        (0, 0)
                    } else {
                        (7, 0x27)
                    };

                    assert_eq!((response[2], response[12]), expected);
                    status(&mut device, 0, 0);
                }
            }
        }
    }

    assert_eq!(layouts, 15);
}

#[test]
fn superseded_reset_releases_staged_data_without_a_status_ack() {
    let mut device = Device::default();
    let     cmd    = cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true);
    device.bulk_out(&cmd).unwrap();
    let old = device.queue_in().unwrap();
    device.begin_reset();
    assert!(matches!(
        device.control([0xa1, 0x21, 0, 0, 0, 0, 7, 0]),
        Reply::LineCoding(_)
    ));
    assert_eq!(device.drain_reset(true), Some(Drained::Superseded));
    device.clear_halt(Pipe::In).unwrap();
    device.clear_halt(Pipe::Out).unwrap();
    device.bulk_out(&cmd).unwrap();
    let     new   = device.queue_in().unwrap();
    let mut bytes = [0xaa; PACKET];
    assert_eq!(device.finish_in(old, &mut bytes), Err(Error::WrongPhase));
    assert_eq!(device.finish_in(new, &mut bytes), Ok(8));
    status(&mut device, 0, 0);
}

#[test]
fn committed_event_snapshot_survives_bot_reset_and_torn_staging() {
    use mountweazle_core::{
        diagnostic_fat::{Reports, Workspace},
        events::{Event, Kind, Queue, ReportError, page_report},
        persistence::journal_batch,
        record::{MARKER_BYTES, PAGE_BYTES},
    };
    let mut queue = Queue::<16>::default();

    for sequence in 1..=16 {
        assert!(queue.push(Event {
            kind: Kind::UsbControllerFault,
            boot_id: 0xabcdef12,
            sequence,
            uptime_us: u64::MAX
        }));
    }

    let     blank                = [0xff; PAGE_BYTES];
    let mut page                 = blank;
    let     (write, event_count) =
        journal_batch(&[&blank, &blank], &queue, &mut [0; PAGE_BYTES], &mut page).unwrap();
    assert_eq!(event_count, 16);
    let mut stored: [u8; PAGE_BYTES] = write.prepared().try_into().unwrap();
    let mut out                      = [0; BLOCK];
    assert_eq!(
        page_report(&stored, &mut out),
        Err(ReportError::InvalidRecord)
    );
    write.verify_before_marker(&stored).unwrap();
    stored[PAGE_BYTES - MARKER_BYTES..].fill(0);
    write.verify_after_marker(&stored).unwrap();
    let snapshot = page_report(&stored, &mut out).unwrap();
    assert!(snapshot.starts_with(
        b"MWLOG1 gen=00000001 omitted=00000005\r\nid,boot,seq,uptime_us\r\n0003,ABCDEF12,00000006,"
    ));
    assert!(snapshot.ends_with(b"0003,ABCDEF12,00000010,FFFFFFFFFFFFFFFF\r\n"));
    let mut ws      = Workspace::empty();
    let mut reports = Reports {
        boot_id   : 7,
        generation: 8,
        ..Default::default()
    };
    reports.files[5] = snapshot;
    let mut device = Device::with_reports(b"status", b"active", reports, &mut ws);
    device.enable_synthetic_luns();
    device.identify_synthetic_luns([1, 2, 3]).unwrap();
    let (dir, _)    = lookup(&read_blocks(&mut device, START + 2, 1), b"REPORTS    ");
    let (file, len) = lookup(&read_blocks(&mut device, dir, 1), b"EVENTS  LOG");
    assert_eq!(len, snapshot.len());
    device
        .bulk_out(&cbw(&rw(false, file, 1), BLOCK as u32, true))
        .unwrap();
    assert_eq!(input(&mut device), snapshot[..PACKET]);
    device.reset();
    device.clear_halt(Pipe::In).unwrap();
    device.clear_halt(Pipe::Out).unwrap();
    device.cut_next_checkpoint(513);
    device
        .bulk_out(&cbw(&rw(true, START + 8, 1), BLOCK as u32, false))
        .unwrap();

    for _ in 0..BLOCK / PACKET {
        device.bulk_out(&[0x57; PACKET]).unwrap();
    }

    device.clear_halt(Pipe::Out).unwrap();
    status(&mut device, BLOCK as u32, 1);
    sense(&mut device, 3, 0x0c);
    let events: Vec<_> = std::iter::from_fn(|| device.device.log.runtime.pop())
                             .map(|event| event.kind)
                             .collect();
    assert!(events.contains(&Kind::StagingLost));
    assert!(events.contains(&Kind::StagingWriteFailed));
    let data = read_blocks(&mut device, file, 1);
    assert_eq!(&data[..len], snapshot);
    assert!(data[len..].iter().all(|&byte| byte == 0));
}

#[test]
fn ufi_mode_pages_match_generated_media_and_cross_packet_boundary() {
    use mountweazle_core::scsi::{Medium, Operation, REPLY_BYTES, Sense, prepare_ufi_read};

    for (medium, code, rate, sectors) in [
        (Medium::Synthetic720,  0x1e, 250u16,  9),
        (Medium::Synthetic1440, 0x94, 500u16, 18),
    ] {
        let mut device = Device::ufi(medium);
        let mut cmd    = [0x5a, 0, 0x3f, 0, 0, 0, 0, 0, 72, 0, 0, 0];
        device.bulk_out(&cbw(&cmd, 72, true)).unwrap();
        let mut all = input(&mut device);
        assert_eq!(all.len(), PACKET);
        all.extend(input(&mut device));
        status(&mut device, 0, 0);
        assert_eq!(all.len(),       72);
        assert_eq!(all[..8],        [0, 70, code, 128, 0, 0, 0, 0]);
        assert_eq!(all[22..24],     rate.to_be_bytes());
        assert_eq!(all[24..30],     [2, sectors, 2, 0, 0, 80]);
        assert_eq!(all[39..41],     [5, 30]);
        assert_eq!(all[48..50],     300u16.to_be_bytes());
        assert_eq!(all[52..56],     [0x1b, 10, 0, 1]);
        assert_eq!(all[64..68],     [0x1c, 6, 0, 5]);
        assert_eq!(medium.blocks(), 80 * 2 * u32::from(sectors));
        let mut reply = [0; REPLY_BYTES];

        for (code, offset, len) in [(1, 8, 12), (5, 20, 32), (0x1b, 52, 12), (0x1c, 64, 8)] {
            for pc in [0, 0x40, 0x80] {
                cmd[2] = pc | code;

                for alloc in 0..=u8::MAX {
                    cmd[8] = alloc;
                    let Ok(Operation::Reply(reply_bytes)) =
                        prepare_ufi_read(&cmd, Sense::default(), medium, &mut reply)
                    else {
                        panic!()
                    };
                    assert_eq!(reply_bytes,  (8 + len).min(usize::from(alloc)));
                    assert_eq!(reply[1],     (6 + len) as u8);
                    assert_eq!(reply[8..10], [code, (len - 2) as u8]);

                    if pc == 0x40 {
                        assert!(reply[10..].iter().all(|&byte| byte == 0));
                    } else {
                        assert_eq!(reply[8..8 + len], all[offset..offset + len]);
                    }
                }
            }
        }

        for selector in 0..=u8::MAX {
            cmd[2] = selector;
            assert_eq!(
                prepare_ufi_read(&cmd, Sense::default(), medium, &mut reply).is_ok(),
                selector < 0xc0 && matches!(selector & 63, 1 | 5 | 0x1b | 0x1c | 0x3f)
            );
        }

        cmd[2] = 0x3f;

        for index in [1, 3, 4, 5, 6, 9, 10, 11] {
            for bit in 0..8 {
                let mut bad = cmd;
                bad[index] = 1 << bit;
                assert!(prepare_ufi_read(&bad, Sense::default(), medium, &mut reply).is_err());
            }
        }

        cmd[2] = 0xff;
        device.bulk_out(&cbw(&cmd, 255, true)).unwrap();
        device.clear_halt(Pipe::In).unwrap();
        status(&mut device, 255, 1);
        device
            .bulk_out(&cbw(&[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18, true))
            .unwrap();
        let data = input(&mut device);
        assert_eq!((data[2], data[12]), (5, 0x39));
        status(&mut device, 0, 0);
    }
}

fn ufi_read12(lba: u32, blocks: u32) -> [u8; 12] {
    let mut command = [0; 12];
    command[0] = 0xa8;
    command[2..6] .copy_from_slice(&lba.to_be_bytes());
    command[6..10].copy_from_slice(&blocks.to_be_bytes());
    command
}

#[test]
fn ufi_read12_checks_full_width_before_scaling() {
    use mountweazle_core::scsi::{
        Medium, Operation, REPLY_BYTES, Sense, prepare, prepare_ufi_read,
    };

    for (medium, capacity) in [
        (Medium::Synthetic720,  1440u32),
        (Medium::Synthetic1440,    2880),
    ] {
        let mut reply = [0; REPLY_BYTES];
        let     plan  = |cdb: &[u8], out: &mut [u8; REPLY_BYTES]| {
            prepare_ufi_read(cdb, Sense::default(), medium, out)
        };

        for lba in (0..=capacity).chain([u32::MAX]) {
            let remaining = capacity.saturating_sub(lba);

            for count in [
                0,
                1,
                remaining,
                remaining + 1,
                65536,
                0x800000,
                0x1000001,
                u32::MAX,
            ] {
                let result = plan(&ufi_read12(lba, count), &mut reply);

                match result {
                    Ok(Operation::Ready) => assert_eq!(count, 0),

                    Ok(Operation::Read { start, bytes }) => {
                        assert!(count > 0 && count <= remaining);
                        assert_eq!((start, bytes), (lba as usize * 512, count as usize * 512));
                    }

                    Err(_) => assert!(count > remaining),
                    _      => panic!("unexpected read intent"),
                }
            }
        }

        let command = ufi_read12(0, 1);
        assert!(prepare(&command, Sense::default(), medium, &mut reply).is_err());

        for index in [1, 10, 11] {
            for value in 1..=u8::MAX {
                let mut bad = command;
                bad[index] = value;
                assert!(plan(&bad, &mut reply).is_err());
            }
        }
    }
}

#[test]
fn ufi_read12_packet_reset_residue_and_sense() {
    use mountweazle_core::scsi::Medium;

    for medium in [Medium::Synthetic720, Medium::Synthetic1440] {
        let mut device  = Device::ufi(medium);
        let     command = cbw(&ufi_read12(0, 2), 1024, true);
        device.bulk_out(&command).unwrap();
        let first = input(&mut device);
        let old   = device.queue_in().unwrap();
        device.reset();
        device.clear_halt(Pipe::In).unwrap();
        device.clear_halt(Pipe::Out).unwrap();
        device.bulk_out(&command).unwrap();
        assert!(device.finish_in(old, &mut [0; PACKET]).is_err());
        let data: Vec<_> = (0..1024 / PACKET)
                               .flat_map(|_| input(&mut device))
                               .collect();
        status(&mut device, 0, 0);
        assert_eq!(&data[..PACKET],  first);
        assert_eq!(&data[510..512], &[0x55, 0xaa]);
        assert_eq!( data[512],       data[21]);
        let mut short = [0; 12];
        short[..10].copy_from_slice(&rw(false, 0, 2));
        device.bulk_out(&cbw(&short, 1024, true)).unwrap();
        assert_eq!(
            (0..1024 / PACKET)
                .flat_map(|_| input(&mut device))
                .collect::<Vec<_>>(),
            data
        );
        status(&mut device, 0, 0);

        for (cmd, asc) in [
            (ufi_read12(medium.blocks() - 1, 2), 0x21),
            (ufi_read12(0, 65537),               0x21),
            (
                {
                    let mut bad = ufi_read12(0, 1);
                    bad[1] = 1;
                    bad
                },
                0x24,
            ),
        ] {
            device.bulk_out(&cbw(&cmd, 512, true)).unwrap();
            assert_eq!(
                device.device.transport.phase(),
                Phase::HaltForStatus(Pipe::In)
            );
            device.clear_halt(Pipe::In).unwrap();
            status(&mut device, 512, 1);
            device
                .bulk_out(&cbw(&[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18, true))
                .unwrap();
            let response = input(&mut device);
            assert_eq!((response[2], response[12], response[13]), (5, asc, 0));
            status(&mut device, 0, 0);
        }

        device
            .bulk_out(&cbw(&ufi_read12(u32::MAX, 0), 0, false))
            .unwrap();
        status(&mut device, 0, 0);
    }
}

// Independent examples based on usb_stor_ufi_command and usb_stor_Bulk_transport.
// CDB allocation and CBW transfer length need not be the same.
#[test]
fn linux_ufi_allocation_overrides_preserve_bot_residue() {
    use mountweazle_core::scsi::Medium;

    for (medium, code) in [(Medium::Synthetic720, 0x1e), (Medium::Synthetic1440, 0x94)] {
        let mut device = Device::ufi(medium);

        for (command, size) in [
            ([0x12, 0, 0, 0, 36, 0, 0, 0, 0, 0, 0, 0],   36u32),
            ([0x5a, 0, 0x3f, 0, 0, 0, 0, 0, 8, 0, 0, 0],     8),
            ([3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0],         18),
        ] {
            for host in [size, 64, 72, 255] {
                device.bulk_out(&cbw(&command, host, true)).unwrap();
                let packet = input(&mut device);
                assert_eq!(packet.len(), size as usize);

                match command[0] {
                    0x12 => assert_eq!(&packet[..5], &[0, 128, 0, 1, 31]),
                    0x5a => assert_eq!(packet, [0, 70, code, 128, 0, 0, 0, 0]),
                    _    => assert_eq!(&packet[..8], &[0x70, 0, 0, 0, 0, 0, 0, 10]),
                }

                if host > size {
                    assert!(device.queue_in().is_err());
                    device.clear_halt(Pipe::In).unwrap();
                }

                status(&mut device, host - size, 0);
            }
        }
    }
}

#[test]
fn protected_ufi_writes_fail_before_data_and_report_precise_sense() {
    use mountweazle_core::scsi::Medium;

    for medium in [Medium::Synthetic720, Medium::Synthetic1440] {
        for opcode in [0x2a, 0xaa] {
            let mut device  = Device::ufi(medium);
            let mut command = [0; 12];
            command[0] = opcode;
            device.bulk_out(&cbw(&command, 0, false)).unwrap();
            status(&mut device, 0, 0);
            let length = if opcode == 0x2a { 8 } else { 9 };
            command[length] = 1;

            for (position, value, expected) in [
                ( 1, 0, (7, 0x27)),
                ( 1, 1, (5, 0x24)),
                (11, 1, (5, 0x24)),
                ( 2, 1, (5, 0x21)),
            ] {
                let mut packet = command;
                packet[position] = value;
                device.bulk_out(&cbw(&packet, 512, false)).unwrap();
                assert_eq!(
                    device.device.transport.phase(),
                    Phase::HaltForStatus(Pipe::Out)
                );
                assert!(device.bulk_out(&[0x55; PACKET]).is_err());
                device.clear_halt(Pipe::Out).unwrap();
                status(&mut device, 512, 1);
                device
                    .bulk_out(&cbw(&[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18, true))
                    .unwrap();
                let sense = input(&mut device);
                assert_eq!((sense[2], sense[12]), expected);
                assert_eq!(sense[13],             0);
                status(&mut device, 0, 0);
            }

            device.bulk_out(&cbw(&ufi_read12(0, 1), 512, true)).unwrap();
            let data: Vec<_> = (0..BLOCK / PACKET)
                                   .flat_map(|_| input(&mut device))
                                   .collect();
            assert_eq!(&data[3..11],  b"MW TEST ");
            assert_eq!(&data[510..], &[0x55, 0xaa]);
            status(&mut device, 0, 0);
        }
    }
}

#[test]
fn device_confirmation_over_bot_checks_all_fat_orders_and_interrupted_saves() {
    use mountweazle_core::{
        device_recovery::{Attempt, DeviceSource},
        diagnostic_fat::Workspace,
        diagnostic_store::Bank,
        record::PAGE_BYTES,
        status_submission::{Context, History, history},
    };

    struct Pair(Option<[Context; 2]>);
    impl DeviceSource for Pair {
        fn take_pair(&mut self) -> Option<[Context; 2]> {
            self.0.take()
        }
    }

    const BLANK: [u8; PAGE_BYTES] = [0xff; PAGE_BYTES];
    const SLOTS: [&[u8]; 2]       = [&BLANK, &BLANK];
    const EMPTY: Bank             = [BLANK; 3];
    let mut scratch = Workspace::empty();
    let mut image   = BLANK;

    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        for cut in [None, Some(size_of::<Bank>() - 1)] {
            let mut source  = Pair(Some([[0xa1; 16], [0x2d; 16]]));
            let     attempt = Attempt::start(SLOTS, [&EMPTY; 2], &mut source).unwrap();
            let     line    = attempt.prompt();
            let mut ws      = Workspace::empty();
            let mut device  =
                Device::with_reports(&line, b"preserved", Default::default(), &mut ws);
            device.enable_synthetic_luns();
            device.identify_synthetic_luns([1, 2, 3]).unwrap();
            assert_eq!(&read_blocks(&mut device, START + 3, 1)[..line.len()], line);
            let mut fat = read_blocks(&mut device, START + 1, 1);
            // FAT12 cluster seven, odd entry, end of chain.
            fat[10] |= 0xf0;
            fat[11] = 0xff;
            let mut root  =  read_blocks(&mut device, START + 2, 1);
            let     entry = &mut root[EXTRA_ENTRY..EXTRA_ENTRY + 32];
            entry[..11].copy_from_slice(b"CONFIRM TXT");
            entry[11] = 0x20;
            entry[26..28].copy_from_slice(&7u16.to_le_bytes());
            entry[28..]  .copy_from_slice(&(line.len() as u32).to_le_bytes());
            let mut data = vec![0; BLOCK];
            data[..line.len()].copy_from_slice(&line);
            let sectors = [(1, fat), (2, root), (8, data)];

            for (step, index) in order.into_iter().enumerate() {
                let (lba, bytes) = &sectors[index];
                let last         =  step + 1 == sectors.len();

                if last && let Some(offset) = cut {
                    device.cut_next_checkpoint(offset);
                }

                device
                    .bulk_out(&cbw(&rw(true, START + lba, 1), BLOCK as u32, false))
                    .unwrap();

                for packet in bytes.chunks(PACKET) {
                    device.bulk_out(packet).unwrap();
                }

                if last && cut.is_some() {
                    device.clear_halt(Pipe::Out).unwrap();
                    status(&mut device, BLOCK as u32, 1);
                    sense(&mut device, 3, 0x0c);
                } else {
                    status(&mut device, 0, 0);
                }
            }

            assert_eq!(&read_blocks(&mut device, START + 4, 1)[..9], b"preserved");
            image.fill(0xff);
            let result = attempt.confirm(device.committed_banks(), &mut scratch, &mut image);
            assert_eq!(result.is_ok(), cut.is_none());

            if cut.is_some() {
                assert_eq!(image, BLANK);
            }

            assert_eq!(history(SLOTS), History::RecoveryRequired);
            device.reset();
            let restarted = Attempt::start(
                                SLOTS,
                                device.committed_banks(),
                                &mut Pair(Some([[0xb2; 16], [0x5c; 16]])),
                            )
                            .unwrap();
            assert!(
                restarted
                    .confirm(device.committed_banks(), &mut scratch, &mut image)
                    .is_err()
            );
        }
    }
}

fn lookup(dir: &[u8], name: &[u8; 11]) -> (u32, usize) {
    let entry   = dir
                      .as_chunks::<32>()
                      .0
                      .iter()
                      .find(|entry| &entry[..11] == name)
                      .unwrap();
    let cluster = u16::from_le_bytes([entry[26], entry[27]]);
    (
        START + 3 + u32::from(cluster) - 2,
        u32::from_le_bytes(entry[28..].try_into().unwrap()) as usize,
    )
}

fn check_frozen_config_error(
    rejected : &Result<
        mountweazle_core::settings::Candidate<'_>,
        mountweazle_core::snapshot::StagedError,
    >,
    expected : &[u8],
    corrected: Option<&mountweazle_core::settings::Candidate<'_>>,
) {
    use mountweazle_core::diagnostic_fat::{Reports, Workspace};
    let mut reports = Reports {
        boot_id   : 12,
        generation: 14,
        ..Default::default()
    };
    reports.set_config_result(rejected.as_ref());
    let mut workspace = Workspace::empty();
    let mut mounted   = Device::with_reports(b"status", b"prior", reports, &mut workspace);
    mounted.enable_synthetic_luns();
    let (directory, _) = lookup(&read_blocks(&mut mounted, START + 2, 1), b"REPORTS    ");
    let entries        = read_blocks(&mut mounted, directory, 1);
    let (file, length) = lookup(&entries, b"CONFIG  ERR");
    let (metadata, _)  = lookup(&entries, b"SNAPSHOTBIN");
    assert_eq!(
        &read_blocks(&mut mounted, metadata, 1)[..12],
        b"MWS1\x0c\0\0\0\x0e\0\0\0"
    );
    assert_eq!(length, expected.len());
    let mut sector = [0; BLOCK];
    sector[..length].copy_from_slice(expected);
    assert_eq!(read_blocks(&mut mounted, file, 1), sector);
    mounted
        .bulk_out(&cbw(&rw(true, file, 1), BLOCK as u32, false))
        .unwrap();

    for _ in 0..BLOCK / PACKET {
        mounted.bulk_out(&[0x57; PACKET]).unwrap();
    }

    if mounted.device.transport.phase() == Phase::HaltForStatus(Pipe::Out) {
        mounted.clear_halt(Pipe::Out).unwrap();
    }

    status(&mut mounted, BLOCK as u32, 1);
    sense(&mut mounted, 7, 0x27);
    mounted.reset();
    mounted.clear_halt(Pipe::In).unwrap();
    mounted.clear_halt(Pipe::Out).unwrap();

    if let Some(candidate) = corrected {
        reports.generation += 1;
        reports.set_config_result(Ok(candidate));
        let mut next_workspace = Workspace::empty();
        let mut next           =
            Device::with_reports(b"status", b"prior", reports, &mut next_workspace);
        let     new_entries    = read_blocks(&mut next, directory, 1);
        assert_eq!( lookup(&new_entries, b"CONFIG  ERR").1,    0);
        assert_eq!( read_blocks(&mut next, file, 1),           [0; BLOCK]);
        assert_eq!(&read_blocks(&mut next, START + 4, 1)[..5], b"prior");
    }

    assert_eq!(read_blocks(&mut mounted, file, 1), sector);
}

#[test]
fn committed_settings_over_bot_interleave_with_cdc_and_frozen_statistics() {
    use mountweazle_core::{
        diagnostic_fat::{Reports, Workspace},
        diagnostic_store::Bank,
        events::{Event, Filter, Kind, Severity},
        journal_pools::JournalPools,
        record::{MAX_PAYLOAD, PAGE_BYTES},
        snapshot::from_staging,
    };
    use std::num::NonZeroU32;

    const CONFIG         : &[u8] =
        b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=p\n";
    const PROFILE        : &[u8] = b"head_settle_ms=4\n";
    const ROOT           : u32   = 2;
    const FAT            : u32   = 1;
    const CONFIG_CLUSTER : u16   = 7;
    const PROFILE_CLUSTER: u16   = 8;
    const STATS_SLOT     : usize = 3;
    const SECTORS        : usize = 4;
    let mut orders = 0;

    for order in (0..SECTORS.pow(SECTORS as u32)).map(|mut code| {
        core::array::from_fn::<_, SECTORS, _>(|_| {
            let digit = code % SECTORS;
            code /= SECTORS;
            digit
        })
    }) {
        if order
            .iter()
            .enumerate()
            .any(|(pos, item)| order[..pos].contains(item))
        {
            continue;
        }

        orders += 1;

        for interrupted in [false, true] {
            let mut pools   = JournalPools::<2, 4, 2, PAGE_BYTES>::new(NonZeroU32::MIN, 0).unwrap();
            let mut frozen  = [0; BLOCK];
            let     stats   = pools.stats(&mut frozen);
            let mut reports = Reports::default();
            reports.files[STATS_SLOT] = stats;
            let mut workspace = Workspace::empty();
            let mut device    = Device::with_reports(b"status", b"prior", reports, &mut workspace);
            device.enable_synthetic_luns();
            device.identify_synthetic_luns([1, 2, 3]).unwrap();
            let mut fat = read_blocks(&mut device, START + FAT, 1);
            // Adjacent odd/even FAT12 entries 7 and 8, both end-of-chain.
            fat[10] |= 0xf0;
            fat[11..13].fill(0xff);
            fat[13] |= 0x0f;
            let mut root                = read_blocks(&mut device, START + ROOT, 1);
            let     (dir, _)            = lookup(&root, b"REPORTS    ");
            let     (stats_lba, length) = lookup(&read_blocks(&mut device, dir, 1), b"STATS   TXT");
            let mut writes              = vec![];

            for (offset, name, cluster, data) in [
                (CONFIG_ENTRY, b"CONFIG  INI", CONFIG_CLUSTER,  CONFIG),
                (EXTRA_ENTRY,  b"P       INI", PROFILE_CLUSTER, PROFILE),
            ] {
                let entry = &mut root[offset..offset + 32];
                entry.fill(0);
                entry[..11].copy_from_slice(name);
                entry[11] = 0x20;
                entry[26..28].copy_from_slice(&cluster.to_le_bytes());
                entry[28..]  .copy_from_slice(&(data.len() as u32).to_le_bytes());
                let mut sector = vec![0; BLOCK];
                sector[..data.len()].copy_from_slice(data);
                writes.push((u32::from(cluster) + 1, sector));
            }

            writes.extend([(ROOT, root), (FAT, fat)]);
            let filter = Filter {
                default    : Severity::Info,
                usb        : None,
                journal    : None,
                diagnostics: None,
                settings   : None,
            };

            for (step, index) in order.into_iter().enumerate() {
                let (lba, data) = &writes[index];
                let fail        =  interrupted && step + 1 == SECTORS;

                if fail {
                    device.cut_next_checkpoint(size_of::<Bank>() - 1);
                }

                device
                    .bulk_out(&cbw(&rw(true, START + lba, 1), BLOCK as u32, false))
                    .unwrap();
                let port   = device.io.diagnostics().unwrap();
                let ticket = port.arm_out().unwrap();
                let line   = b"STATUS\n";
                assert_eq!(
                    port.received(ticket, line, pools.diagnostic_state()),
                    Some(line.len())
                );
                let (pending, reply) = port.send().unwrap();
                assert_eq!(
                    reply,
                    if step == 0 {
                        b"journal idle\r\n".as_slice()
                    } else {
                        b"journal pending\r\n"
                    }
                );

                for packet in data.chunks(PACKET) {
                    device.bulk_out(packet).unwrap();
                }

                if fail {
                    device.clear_halt(Pipe::Out).unwrap();
                    status(&mut device, BLOCK as u32, 1);
                    sense(&mut device, 3, 0x0c);
                } else {
                    status(&mut device, 0, 0);
                }

                assert!(device.io.diagnostics().unwrap().sent(pending));
                let _ = pools.enqueue(
                            Event {
                                kind     : Kind::UsbConfigured,
                                boot_id  : 1,
                                sequence : step as u32,
                                uptime_us: step as u64,
                            },
                            &filter,
                        );
            }

            let mut scratch   = Workspace::empty();
            let mut assembled = [0; MAX_PAYLOAD];
            let     result    = from_staging(
                                    device.committed_banks(),
                                    SECTORS as u32,
                                    &["p"],
                                    &[Some(2..=8), None],
                                    &mut scratch,
                                    &mut [0; MAX_PAYLOAD],
                                    &mut assembled,
                                );

            if interrupted {
                assert_eq!(
                    result,
                    Err(mountweazle_core::snapshot::StagedError::Revision)
                );
                check_frozen_config_error(&result, b"Stale or missing save.\r\n", None);
            } else {
                let candidate = result.unwrap();
                assert_eq!(candidate.drives()[0].unwrap().head_settle_ms, 4);
                // Check the very same saved files against a different trusted
                // mechanism envelope without mutating the accepted snapshot.
                let mut other    = [0; MAX_PAYLOAD];
                let     rejected = from_staging(
                                       device.committed_banks(),
                                       SECTORS as u32,
                                       &["p"],
                                       &[Some(5..=8), None],
                                       &mut scratch,
                                       &mut [0; MAX_PAYLOAD],
                                       &mut other,
                                   );
                check_frozen_config_error(
                    &rejected,
                    b"Outside drive limits.\r\n",
                    Some(&candidate),
                );
            }

            assert_eq!(&read_blocks(&mut device, START + 4, 1)[..5],      b"prior");
            assert_eq!(&read_blocks(&mut device, stats_lba, 1)[..length], stats);
            assert_ne!(pools.stats(&mut [0; BLOCK]), stats);
        }
    }

    assert_eq!(orders, 24);
}

#[test]
fn unacknowledged_trace_line_does_not_block_ram_reads() {
    use mountweazle_core::flash_service::State;
    let mut device  = Device::default();
    let     io      = device.io.diagnostics().unwrap();
    let     rx      = io.arm_out().unwrap();
    let     command = b"follow trace\n";
    assert_eq!(io.received(rx, command, State::Idle), Some(command.len()));
    let (ack, _) = io.send_console(&mut device.device.log.console).unwrap();
    assert!(io.sent(ack));
    let first           = read_blocks(&mut device, 0, 1);
    let io              = device.io.diagnostics().unwrap();
    let (pending, line) = io.send_console(&mut device.device.log.console).unwrap();
    assert_eq!(line, b"0us TRACE CommandAccepted\r\n");

    for _ in 0..32 {
        assert_eq!(read_blocks(&mut device, 0, 1), first);
    }

    let io = device.io.diagnostics().unwrap();
    assert!(io.sent(pending));
    let (ticket, notice) = io.send_console(&mut device.device.log.console).unwrap();
    assert!(notice.starts_with(b"WARN stream dropped="));
    assert!(io.sent(ticket));
}

#[test]
fn foreground_turns_interleave_with_storage_and_preserve_the_status_packet() {
    use mountweazle_core::foreground::{
        Stopped::{Complete, Idle},
        Turn, poll,
    };
    let mut device =  Device::default();
    let     log    = &mut device.device.log;
    let     rx     =  poll(
                          &mut device.io,
                          log,
                          0,
                          Turn {
                              rx: Some(Idle),
                              tx: Some(Idle),
                          },
                      )
                      .unwrap()
                      .receive
                      .unwrap();
    let active = poll(
                     &mut device.io,
                     log,
                     1,
                     Turn {
                         rx: Some(Complete((rx, b"FoLlOw trace\n"))),
                         tx: Some(Idle),
                     },
                 )
                 .unwrap();
    let (mut tx, reply) = active.transmit.unwrap();
    assert!(reply.starts_with(b"OK"));

    for tick in 2..=100 {
        device.bulk_out(&cbw(&[0; 6], 0, false)).unwrap();
        let in_flight = device.queue_in().unwrap();
        let result    = poll(
                            &mut device.io,
                            &mut device.device.log,
                            tick,
                            Turn {
                                rx: None,
                                tx: Some(Complete(tx)),
                            },
                        )
                        .unwrap();
        let (new_tx, bytes) = result.transmit.unwrap();
        assert_eq!(
            bytes,
            format!("{}us TRACE CommandAccepted\r\n", tick - 1).as_bytes()
        );
        tx = new_tx;
        let mut packet = [0; PACKET];
        assert_eq!( device.finish_in(in_flight, &mut packet).unwrap(), 13);
        assert_eq!(&packet[..4],                                       b"USBS");
        assert_eq!( packet[12],                                        0);
    }
}

#[test]
fn alternating_synthetic_tracks_reconstruct_two_independent_fat12_images() {
    const CYLINDERS: usize = 80;
    const HEADS    : usize =  2;
    const TRACKS   : usize = CYLINDERS * HEADS;
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut device    = Device::diagnostic(b"status", b"active", &mut workspace);
    device.enable_synthetic_luns();
    let mut images = [Vec::new(), Vec::new()];

    for track in 0..TRACKS {
        for (index, sectors) in [18, 9].into_iter().enumerate() {
            let     bytes   = sectors * BLOCK;
            let mut request = cbw(
                                  &rw(false, (track * sectors) as u32, sectors as u16),
                                  bytes as u32,
                                  true,
                              );
            request[13] = (index + 1) as u8;
            device.bulk_out(&request).unwrap();

            for _ in 0..bytes / PACKET {
                let packet = input(&mut device);
                assert_eq!(packet.len(), PACKET);
                images[index].extend(packet);
            }

            status(&mut device, 0, 0);
        }
    }

    let mut serials = Vec::new();

    for (image, sectors, media, root_entries, cluster) in [
        (&images[0], 18, 0xf0, 224, 1),
        (&images[1],  9, 0xf9, 112, 2),
    ] {
        let word =
            |offset: usize| usize::from(u16::from_le_bytes([image[offset], image[offset + 1]]));
        assert_eq!( image.len(),      TRACKS * sectors * BLOCK);
        assert_eq!(&image[510..512], &[0x55, 0xaa]);
        assert_eq!(
            (word(11), word(19), word(24), word(26)),
            (BLOCK, TRACKS * sectors, sectors, HEADS)
        );
        assert_eq!(
            (image[13], word(14), image[16], word(17), image[21]),
            (cluster, 1, 2, root_entries, media)
        );
        serials.push(&image[39..43]);
        let fat_bytes  = word(22) * BLOCK;
        let data_start = BLOCK + 2 * fat_bytes + root_entries * 32;
        let clusters   = (image.len() - data_start) / (BLOCK * usize::from(cluster));
        assert!(clusters < 4085 && (clusters + 2) * 12 <= fat_bytes * 8);
        let first = &image[BLOCK..BLOCK + fat_bytes];
        assert_eq!( first,      &image[BLOCK + fat_bytes..BLOCK + 2 * fat_bytes]);
        assert_eq!(&first[..3], &[media, 0xff, 0xff]);
        assert!(first[3..].iter().all(|&byte| byte == 0));
        assert!(image[BLOCK + 2 * fat_bytes..].iter().all(|&byte| byte == 0));
    }

    assert_ne!(serials[0], serials[1]);
    assert_eq!(&read_blocks(&mut device, 1, 1)[..8], b"EFI PART");
}

#[test]
fn capacity_echo_cannot_redirect_or_relax_other_fields() {
    use mountweazle_core::{
        bot,
        scsi::{self, Medium},
    };
    const PLAIN: [u8; 10] = [0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    for lun in 0..=bot::MAX_LUN {
        for field in 0..=u8::MAX {
            let mut command = PLAIN;
            command[1] = field;
            let decoded = bot::Command {
                tag     : *b"test",
                transfer: bot::HostTransfer::In(8),
                lun,
                cdb: &command,
            };
            let normalized = scsi::floppy_capacity_cdb(&decoded, Medium::Synthetic720);
            let accepted   = field == 0 || (field & 0x1f == 0 && field >> 5 == lun);
            assert_eq!(normalized == PLAIN, accepted);
            assert_eq!(
                scsi::floppy_capacity_cdb(&decoded, Medium::Diagnostic),
                command
            );
        }
    }

    let mut echoed = PLAIN;
    echoed[1] = 0x20;

    for index in 0..echoed.len() {
        let mut changed = echoed;
        changed[index] ^= 1;
        let packet = bot::Command {
            tag     : *b"test",
            transfer: bot::HostTransfer::In(8),
            lun     : 1,
            cdb     : &changed,
        };
        assert_eq!(
            scsi::floppy_capacity_cdb(&packet, Medium::Synthetic720),
            changed
        );
    }
}

#[test]
fn capacity_compatibility_preserves_strict_planner_rejections() {
    use mountweazle_core::{bot, scsi};
    let     medium            =  scsi::Medium::Synthetic720;
    let mut reply             =  [0; scsi::REPLY_BYTES];
    let     invalid: &[&[u8]] = &[
        &[0x25, 0x40, 0, 0, 0, 0, 0, 0, 0, 0],       // different LUN
        &[0x25, 0x20, 0, 0, 0, 0, 0, 0, 0, 1],       // control
        &[0x25, 0x20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], // padded
        &[0x28, 0x20, 0, 0, 0, 0, 0, 0, 1, 0],       // READ
        &[0x2a, 0x20, 0, 0, 0, 0, 0, 0, 1, 0],       // WRITE
    ];

    for &cdb in invalid {
        let packet = bot::Command {
            tag     : *b"test",
            transfer: bot::HostTransfer::In(8),
            lun     : 1,
            cdb,
        };
        let unchanged = scsi::floppy_capacity_cdb(&packet, medium);
        assert_eq!(unchanged, cdb);
        assert_eq!(
            scsi::prepare(unchanged, scsi::Sense::default(), medium, &mut reply).err(),
            Some(scsi::Sense::BAD_FIELD)
        );
    }
}

#[test]
fn read_only_pc_geometry_probes_agree_across_fat_and_scsi() {
    use mountweazle_core::scsi::{self, Medium, Operation, Sense};
    // Independent BPB vectors: total sectors, sectors/track, sectors/cluster,
    // sectors/FAT, root entries, FAT media descriptor and INQUIRY product.
    let     cases   = [
        (
            Medium::Synthetic360,
            720u16,
            9,
            2,
            2u8,
            112,
            0xfd,
            b"SYNTHETIC 360K  ",
        ),
        (
            Medium::Synthetic720,
            1440,
            9,
            2,
            3,
            112,
            0xf9,
            b"SYNTHETIC 720K  ",
        ),
        (
            Medium::Synthetic1200,
            2400,
            15,
            1,
            7,
            224,
            0xf9,
            b"SYNTHETIC 1.2M  ",
        ),
        (
            Medium::Synthetic1440,
            2880,
            18,
            1,
            9,
            224,
            0xf0,
            b"SYNTHETIC 1.44M ",
        ),
        (
            Medium::Synthetic2880,
            5760,
            36,
            2,
            9,
            240,
            0xf0,
            b"SYNTHETIC 2.88M ",
        ),
    ];
    let mut serials = std::collections::BTreeSet::new();

    for (medium, total, track, cluster, fat, root, descriptor, product) in cases {
        let     blocks = u32::from(total);
        let mut reply  = [0; scsi::REPLY_BYTES];
        let     sense  = Sense::default();
        assert!(matches!(
            scsi::prepare(&[0x12, 0, 0, 0, 36, 0], sense, medium, &mut reply),
            Ok(Operation::Reply(36))
        ));
        assert_eq!( reply[1],      0x80);
        assert_eq!(&reply[16..32], product);
        assert!(matches!(
            scsi::prepare(
                &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                sense,
                medium,
                &mut reply
            ),
            Ok(Operation::Reply(8))
        ));
        assert_eq!(&reply[..4],  &(blocks - 1).to_be_bytes());
        assert_eq!(&reply[4..8], &512u32.to_be_bytes());
        let mut sector = [0; BLOCK];
        medium.synthetic_sector(0, &mut sector).unwrap();
        assert_eq!(&sector[11..19], &[0, 2, cluster, 1, 0, 2, root, 0]);
        assert_eq!(&sector[19..21], &total.to_le_bytes());
        assert_eq!(&sector[21..28], &[descriptor, fat, 0, track, 0, 2, 0]);
        assert_eq!(&sector[510..],  &[0x55, 0xaa]);
        assert!(serials.insert(sector[39..43].to_vec()));
        let overhead = 1 + 2 * u32::from(fat) + u32::from(root) * 32 / 512;
        let clusters = (blocks - overhead) / u32::from(cluster);
        assert!(clusters < 4085 && (clusters + 2) * 12 <= u32::from(fat) * 512 * 8);

        for lba in 1..blocks {
            sector.fill(0xa5);
            medium.synthetic_sector(lba, &mut sector).unwrap();
            let mut expected = [0; BLOCK];

            if lba == 1 || lba == 1 + u32::from(fat) {
                expected[..3].copy_from_slice(&[descriptor, 255, 255]);
            }

            assert_eq!(sector, expected, "{blocks} sectors, LBA {lba}");
        }

        assert_eq!(
            medium.synthetic_sector(blocks, &mut sector),
            Err(Sense::BAD_ADDRESS)
        );
        let mut command = [0x28, 0, 0, 0, 0, 0, 0, 0, 1, 0];
        command[2..6].copy_from_slice(&(blocks - 1).to_be_bytes());
        assert!(
            matches!(scsi::prepare(&command,sense,medium,&mut reply),Ok(Operation::Read{start,bytes:512}) if start==(blocks as usize-1)*512)
        );
        command[8] = 2;
        assert_eq!(
            scsi::prepare(&command, sense, medium, &mut reply).err(),
            Some(Sense::BAD_ADDRESS)
        );
        command[8] = 1;
        command[0] = 0x2a;
        assert_eq!(
            scsi::prepare(&command, sense, medium, &mut reply).err(),
            Some(Sense::PROTECTED)
        );

        if !matches!(medium, Medium::Synthetic720 | Medium::Synthetic1440) {
            assert_eq!(
                scsi::prepare_ufi_read(&[0; 12], sense, medium, &mut reply).err(),
                Some(Sense::BAD_FIELD)
            );
        }
    }
}

#[test]
fn diagnostic_reset_before_final_packet_preserves_both_banks_and_live_data() {
    let mut workspace   = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut device      = Device::diagnostic(b"status", b"active", &mut workspace);
    let     first       = START + 8;
    let     command     = cbw(&rw(true, first, 2), 1024, false);
    let     original    = [0x35; 2 * BLOCK];
    let     replacement = [0x49; 2 * BLOCK];
    device.bulk_out(&command).unwrap();

    for packet in original.as_chunks::<PACKET>().0 {
        device.bulk_out(packet).unwrap();
    }

    status(&mut device, 0, 0);
    let saved = device.committed_banks().map(|bank| *bank);

    for cut in 0..replacement.len() / PACKET {
        device.bulk_out(&command).unwrap();

        for packet in replacement.as_chunks::<PACKET>().0.iter().take(cut) {
            device.bulk_out(packet).unwrap();
        }

        device.reset();
        device.clear_halt(Pipe::In).unwrap();
        device.clear_halt(Pipe::Out).unwrap();
        assert_eq!(device.committed_banks(),           saved.each_ref());
        assert_eq!(read_blocks(&mut device, first, 2), original);
    }

    // Only a fresh, complete command can replace the original pair.
    device.bulk_out(&command).unwrap();

    for packet in replacement.as_chunks::<PACKET>().0 {
        device.bulk_out(packet).unwrap();
    }

    status(&mut device, 0, 0);
    assert_eq!(read_blocks(&mut device, first, 2), replacement);
}
