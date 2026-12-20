// SPDX-License-Identifier: MIT
//! Wire-level integration checks using only one synthetic volatile scratch LUN.
#[path = "support/ram.rs"]
mod ram;

use mountweazle_core::composite::{Drained, Reply};
use mountweazle_core::diagnostic_disk::{DISK_SECTORS, START};
use mountweazle_core::scsi::BLOCK;
use mountweazle_core::transport::{Error, Phase, Pipe};
use ram::{Endpoints as Device, PACKET};

fn cbw(cdb: &[u8], length: u32, input: bool) -> [u8; 31] {
    let mut wire = [0; 31];
    wire[..8].copy_from_slice(b"USBCtest");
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

fn input(d: &mut Device) -> Vec<u8> {
    let mut packet = [0; PACKET];
    let n = d.bulk_in(&mut packet).unwrap();
    packet[..n].to_vec()
}

fn status(d: &mut Device, residue: u32, code: u8) {
    let mut expected = b"USBStest".to_vec();
    expected.extend(residue.to_le_bytes());
    expected.push(code);
    assert_eq!(input(d), expected);
}

fn read_blocks(d: &mut Device, lba: u32, count: u16) -> Vec<u8> {
    let bytes = usize::from(count) * BLOCK;
    d.bulk_out(&cbw(&rw(false, lba, count), bytes as u32, true))
        .unwrap();
    let mut data = Vec::new();
    for _ in 0..bytes / PACKET {
        data.extend(input(d));
    }
    status(d, 0, 0);
    data
}

fn sense(d: &mut Device, key: u8, asc: u8) {
    d.bulk_out(&cbw(&[3, 0, 0, 0, 18, 0], 18, true)).unwrap();
    let s = input(d);
    assert_eq!(
        (s.len(), s[0], s[2], s[7], s[12], s[13]),
        (18, 0x70, key, 10, asc, 0)
    );
    status(d, 0, 0);
}

#[test]
fn readiness_identity_and_capacity() {
    let mut d = Device::default();
    d.bulk_out(&cbw(&[0; 6], 0, false)).unwrap();
    status(&mut d, 0, 0);
    d.bulk_out(&cbw(&[0x12, 0, 0, 0, 36, 0], 64, true)).unwrap();
    let response = input(&mut d);
    assert_eq!(response.len(), 36);
    assert_eq!(&response[8..32], b"MW TEST RAM SCRATCH     ");
    assert_eq!(d.bulk_in(&mut [0; PACKET]), Err(Error::WrongPhase));
    d.clear_halt(Pipe::In).unwrap();
    status(&mut d, 28, 0);
    d.bulk_out(&cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true))
        .unwrap();
    assert_eq!(input(&mut d), [0, 0, 0, 1, 0, 0, 2, 0]);
    status(&mut d, 0, 0);
}

#[test]
fn write_and_read_multiple_packets_with_neighbor_preservation() {
    let mut d = Device::default();
    let mut data = vec![0; BLOCK];
    for (i, byte) in data.iter_mut().enumerate() {
        *byte = i as u8;
    }
    data[..4].copy_from_slice(b"USBC");
    d.bulk_out(&cbw(&rw(true, 1, 1), 512, false)).unwrap();
    for packet in data.chunks(PACKET) {
        d.bulk_out(packet).unwrap();
    }
    status(&mut d, 0, 0);
    let blocks = read_blocks(&mut d, 0, 2);
    assert_eq!(&blocks[..BLOCK], &[0; BLOCK]);
    assert_eq!(&blocks[BLOCK..], data);
}

#[test]
fn invalid_commands_report_sense_and_preserve_media() {
    let mut d = Device::default();
    for (cdb, asc) in [
        (rw(false, u32::MAX, 1).to_vec(), 0x21),
        (rw(true, 1, 2).to_vec(), 0x21),
        (vec![0xff; 6], 0x20),
        (vec![0x12, 1, 0, 0, 36, 0], 0x24),
        (vec![0x28; 6], 0x24),
    ] {
        d.bulk_out(&cbw(&cdb, 0, false)).unwrap();
        status(&mut d, 0, 1);
        sense(&mut d, 5, asc);
        sense(&mut d, 0, 0);
    }
    d.bulk_out(&cbw(&rw(false, 0, 0), 0, true)).unwrap();
    status(&mut d, 0, 0);
    assert_eq!(read_blocks(&mut d, 0, 2), vec![0; 2 * BLOCK]);
}

#[test]
fn interrupted_replacement_never_replays_or_partially_activates() {
    let mut d = Device::default();
    d.bulk_out(&cbw(&rw(true, 0, 1), 512, false)).unwrap();
    for _ in 0..8 {
        d.bulk_out(&[0x55; PACKET]).unwrap();
    }
    status(&mut d, 0, 0);
    for reset in [false, true] {
        d.bulk_out(&cbw(&rw(true, 0, 1), 512, false)).unwrap();
        d.bulk_out(&[0xaa; PACKET]).unwrap();
        if reset {
            d.reset();
            assert_eq!(d.bulk_out(&[0xbb; PACKET]), Err(Error::WrongPhase));
            assert_eq!(d.clear_halt(Pipe::Out), Err(Error::WrongPhase));
            d.clear_halt(Pipe::In).unwrap();
            d.clear_halt(Pipe::Out).unwrap();
        } else {
            d.bulk_out(&[0xcc; 3]).unwrap();
            d.clear_halt(Pipe::Out).unwrap();
            status(&mut d, 512, 1);
            sense(&mut d, 0xb, 0);
        }
        assert_eq!(read_blocks(&mut d, 0, 1), vec![0x55; BLOCK]);
    }
}

#[test]
fn wrong_direction_blocks_write_and_requires_recovery() {
    let mut d = Device::default();
    d.bulk_out(&cbw(&rw(true, 0, 1), 512, true)).unwrap();
    assert_eq!(d.device.transport.phase(), Phase::HaltForStatus(Pipe::In));
    d.clear_halt(Pipe::In).unwrap();
    status(&mut d, 512, 2);
    assert_eq!(d.device.transport.phase(), Phase::HaltBoth);
    d.reset();
    d.clear_halt(Pipe::In).unwrap();
    d.clear_halt(Pipe::Out).unwrap();
    assert_eq!(read_blocks(&mut d, 0, 1), vec![0; BLOCK]);
}

#[test]
fn ram_slots_apply_backpressure_and_reset_cancels_unconsumed_packets() {
    let mut ep = ram::Endpoints::default();
    let mut packet = [0; PACKET];
    let ready = cbw(&[0; 6], 0, false);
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
    assert_eq!(ep.queue_in(), Err(Error::WrongPhase));
    assert_eq!(ep.device.transport.phase(), Phase::Transfer(Pipe::In));
    assert_eq!(ep.consume_in(&mut packet).unwrap(), 8);
    assert_eq!(packet[..8], [0, 0, 0, 1, 0, 0, 2, 0]);
    ep.queue_in().unwrap();
    assert_eq!(ep.device.transport.phase(), Phase::StatusInFlight);
    assert_eq!(ep.queue_out(&ready), Err(Error::WrongPhase));
    ep.reset();
    assert_eq!(ep.consume_in(&mut packet), Err(Error::WrongPhase));
    ep.clear_halt(Pipe::In).unwrap();
    ep.clear_halt(Pipe::Out).unwrap();
    ep.queue_out(&ready).unwrap();
    ep.service_out().unwrap();
    ep.queue_in().unwrap();
    assert_eq!(ep.consume_in(&mut packet).unwrap(), 13);
    assert_eq!(&packet[..13], b"USBStest\0\0\0\0\0");
    assert_eq!(ep.device.transport.phase(), Phase::AwaitCommand);
}

#[test]
fn ep0_routes_only_bot_requests_and_drains_packets_before_reset_ack() {
    use mountweazle_core::control::{Action, dispatch};

    let get = [0xa1, 0xfe, 0, 0, 2, 0, 1, 0];
    let reset = [0x21, 0xff, 0, 0, 2, 0, 0, 0];
    let mut d = Device::default();
    d.bulk_out(&cbw(&[0; 6], 0, false)).unwrap();
    d.queue_in().unwrap();
    for (field, byte, expected) in [
        (0, 0x21, Action::Stall),
        (0, 0x81, Action::Unhandled),
        (1, 0xfd, Action::Stall),
        (2, 1, Action::Stall),
        (3, 1, Action::Stall),
        (4, 1, Action::Unhandled),
        (5, 1, Action::Stall),
        (6, 0, Action::Stall),
        (7, 1, Action::Stall),
    ] {
        let mut altered = get;
        altered[field] = byte;
        assert_eq!(dispatch(altered, 2, 0), expected);
    }
    for lun in 0..=15 {
        assert_eq!(dispatch(get, 2, lun), Action::ReplyMaxLun(lun));
    }
    assert_eq!(dispatch(get, 2, 16), Action::Stall);
    assert_eq!(d.device.transport.phase(), Phase::StatusInFlight);
    assert_eq!(d.control(reset), Reply::Ack);
    assert_eq!(d.consume_in(&mut [0; PACKET]), Err(Error::WrongPhase));
    assert_eq!(d.device.transport.phase(), Phase::ClearInAfterReset);
    d.clear_halt(Pipe::In).unwrap();
    d.clear_halt(Pipe::Out).unwrap();
    assert_eq!(d.control(get), Reply::MaxLun(0));
    d.bulk_out(&cbw(&[0; 6], 0, false)).unwrap();
    status(&mut d, 0, 0);
}

#[test]
fn diagnostic_lun_reads_status_and_rejects_protected_multiblock_write() {
    let mut workspace = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut d = Device::diagnostic(b"generation=7", b"known good", &mut workspace);
    d.bulk_out(&cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true))
        .unwrap();
    let mut capacity = (DISK_SECTORS - 1).to_be_bytes().to_vec();
    capacity.extend(512u32.to_be_bytes());
    assert_eq!(input(&mut d), capacity);
    status(&mut d, 0, 0);
    let original = read_blocks(&mut d, START + 2, 2);
    assert_eq!(&original[512..524], b"generation=7");
    let mut proposed = original.clone();
    proposed[96] = 0xe5;
    d.bulk_out(&cbw(&rw(true, START + 2, 2), 1024, false))
        .unwrap();
    for pkt in proposed.chunks(PACKET) {
        d.bulk_out(pkt).unwrap();
    }
    if d.device.transport.phase() == Phase::HaltForStatus(Pipe::Out) {
        d.clear_halt(Pipe::Out).unwrap();
    }
    status(&mut d, 1024, 1);
    sense(&mut d, 7, 0x27);
    assert_eq!(read_blocks(&mut d, START + 2, 2), original);
    d.bulk_out(&cbw(&rw(true, START + 8, 1), 512, false))
        .unwrap();
    for _ in 0..8 {
        d.bulk_out(&[0x57; 64]).unwrap();
    }
    status(&mut d, 0, 0);
    assert_eq!(read_blocks(&mut d, START + 8, 1), vec![0x57; 512]);
}

#[test]
fn diagnostic_write_success_requires_verified_durable_marker() {
    let mut ws = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut d = Device::diagnostic(b"status", b"active", &mut ws);
    let mut value = 0x51;
    for cut in [None, Some(513), Some(6143), None] {
        if let Some(n) = cut {
            d.cut_next_checkpoint(n);
        }
        value += 1;
        d.bulk_out(&cbw(&rw(true, START + 8, 1), 512, false))
            .unwrap();
        for _ in 0..8 {
            d.bulk_out(&[value; 64]).unwrap();
        }
        if cut.is_some() {
            assert_eq!(d.device.transport.phase(), Phase::HaltForStatus(Pipe::Out));
            d.clear_halt(Pipe::Out).unwrap();
            status(&mut d, 512, 1);
            sense(&mut d, 3, 0x0c);
            assert_eq!(read_blocks(&mut d, START + 8, 1), vec![0x52; 512]);
        } else {
            status(&mut d, 0, 0);
            assert_eq!(read_blocks(&mut d, START + 8, 1), vec![value; 512]);
        }
    }
}

#[test]
fn synthetic_luns_share_one_bot_pair_and_keep_sense_independent() {
    let mut ws = mountweazle_core::diagnostic_fat::Workspace::empty();
    let mut d = Device::diagnostic(b"status", b"active", &mut ws);
    d.enable_synthetic_luns();
    assert_eq!(d.control([0xa1, 0xfe, 0, 0, 2, 0, 1, 0]), Reply::MaxLun(2));
    for (lun, blocks) in [(1, 2880u32), (2, 1440)] {
        let mut c = cbw(&rw(false, 0, 1), 512, true);
        c[13] = lun;
        d.bulk_out(&c).unwrap();
        let mut boot = vec![];
        for _ in 0..8 {
            boot.extend(input(&mut d));
        }
        status(&mut d, 0, 0);
        assert_eq!(u32::from(u16::from_le_bytes([boot[19], boot[20]])), blocks);
    }
    let mut write = cbw(&rw(true, 0, 1), 512, false);
    write[13] = 1;
    d.bulk_out(&write).unwrap();
    d.clear_halt(Pipe::Out).unwrap();
    status(&mut d, 512, 1);
    sense(&mut d, 0, 0);
    let mut c = cbw(&[3, 0, 0, 0, 18, 0], 18, true);
    c[13] = 1;
    d.bulk_out(&c).unwrap();
    let data = input(&mut d);
    assert_eq!((data[2], data[12]), (7, 0x27));
    status(&mut d, 0, 0);
    assert_eq!(&read_blocks(&mut d, 1, 1)[..8], b"EFI PART");
}

#[test]
fn ufi_current_capacity_matches_read_capacity_and_fat12() {
    use mountweazle_core::scsi::Medium;
    for medium in [Medium::Synthetic720, Medium::Synthetic1440] {
        let mut d = Device::ufi(medium);
        let mut expected = vec![0, 0, 0, 8];
        expected.extend(medium.blocks().to_be_bytes());
        expected.extend([2, 0, 2, 0]);
        for alloc in [0u16, 1, 4, 11, 12, 13, 256, 65535] {
            let mut command = [0x23, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            command[7..9].copy_from_slice(&alloc.to_be_bytes());
            d.bulk_out(&cbw(&command, alloc.into(), true)).unwrap();
            if alloc != 0 {
                assert_eq!(input(&mut d), expected[..usize::from(alloc.min(12))]);
            }
            if alloc > 12 {
                assert_eq!(d.device.transport.phase(), Phase::HaltForStatus(Pipe::In));
                d.clear_halt(Pipe::In).unwrap();
            }
            status(&mut d, u32::from(alloc.saturating_sub(12)), 0);
        }
        let mut command = [0; 12];
        command[0] = 0x25;
        d.bulk_out(&cbw(&command, 8, true)).unwrap();
        let mut capacity = (medium.blocks() - 1).to_be_bytes().to_vec();
        capacity.extend(512u32.to_be_bytes());
        assert_eq!(input(&mut d), capacity);
        status(&mut d, 0, 0);
        command[..10].copy_from_slice(&rw(false, 0, 1));
        d.bulk_out(&cbw(&command, 512, true)).unwrap();
        let boot: Vec<_> = (0..8).flat_map(|_| input(&mut d)).collect();
        assert_eq!(boot[19..21], (medium.blocks() as u16).to_le_bytes());
        assert_eq!(boot[510..], [0x55, 0xaa]);
        status(&mut d, 0, 0);
    }
}

#[test]
fn ufi_read_probe_rejects_cross_subclass_and_unsupported_fields() {
    use mountweazle_core::scsi::{Medium, Sense, prepare, prepare_ufi_read};
    let mut reply = [0; mountweazle_core::scsi::REPLY_BYTES];
    let m = Medium::Synthetic720;
    let valid = [0x23, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0, 0];
    assert!(prepare(&valid, Sense::default(), m, &mut reply).is_err());
    for other in [Medium::Diagnostic, Medium::Scratch] {
        assert!(prepare_ufi_read(&valid, Sense::default(), other, &mut reply).is_err());
    }
    for n in 0..=16 {
        let mut cmd = valid.to_vec();
        cmd.resize(n, 0);
        assert_eq!(
            prepare_ufi_read(&cmd, Sense::default(), m, &mut reply).is_ok(),
            n == 12
        );
    }
    for i in [1, 2, 3, 4, 5, 6, 9, 10, 11] {
        let mut cmd = valid;
        cmd[i] = 0xff;
        assert!(prepare_ufi_read(&cmd, Sense::default(), m, &mut reply).is_err());
    }
    for op in [0x25, 0x28, 0x2a] {
        let mut cmd = [0; 12];
        cmd[0] = op;
        assert!(prepare_ufi_read(&cmd[..10], Sense::default(), m, &mut reply).is_err());
        if op == 0x2a {
            cmd[8] = 1; // a nonempty write to the protected fixture
        }
        assert_eq!(
            prepare_ufi_read(&cmd, Sense::default(), m, &mut reply).is_ok(),
            op != 0x2a
        );
        cmd[11] = 1;
        assert!(prepare_ufi_read(&cmd, Sense::default(), m, &mut reply).is_err());
    }
}

#[test]
fn late_out_data_and_status_cannot_complete_identical_reissued_commands() {
    for status_phase in [false, true] {
        let mut d = Device::default();
        let cmd = cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true);
        let old_out = d.queue_out(&cmd).unwrap();
        d.finish_out(old_out).unwrap();
        if status_phase {
            assert_eq!(input(&mut d).len(), 8);
        }
        let old_in = d.queue_in().unwrap();
        let mut buf = [0xaa; PACKET];
        d.begin_reset();
        assert_eq!(d.drain_reset(false), None);
        assert_eq!(d.finish_in(old_in, &mut buf), Err(Error::WrongPhase));
        assert!(d.queue_out(&cmd).is_err());
        assert_eq!(d.drain_reset(true), Some(Drained::AckClassReset));
        d.clear_halt(Pipe::In).unwrap();
        d.clear_halt(Pipe::Out).unwrap();
        let new_out = d.queue_out(&cmd).unwrap();
        assert_eq!(d.finish_out(old_out), Err(Error::WrongPhase));
        d.finish_out(new_out).unwrap();
        if status_phase {
            assert_eq!(input(&mut d).len(), 8);
        }
        let new_in = d.queue_in().unwrap();
        assert_eq!(d.finish_in(old_in, &mut buf), Err(Error::WrongPhase));
        assert_eq!(buf, [0xaa; PACKET]);
        assert_eq!(
            d.finish_in(new_in, &mut buf).unwrap(),
            if status_phase { 13 } else { 8 }
        );
        assert_eq!(d.finish_in(new_in, &mut buf), Err(Error::WrongPhase));
        if !status_phase {
            status(&mut d, 0, 0);
        }
        assert_eq!(d.device.transport.phase(), Phase::AwaitCommand);
    }
}

#[test]
fn ufi_identity_and_sense_survive_interleaved_diagnostic_traffic() {
    use mountweazle_core::{flash_service::State, scsi::Medium};
    let mut d = Device::ufi(Medium::Synthetic1440);
    for op in [0, 3, 0x12] {
        for pos in 1..12 {
            if pos == 4 && op != 0 {
                continue;
            }
            let mut invalid = [0; 12];
            invalid[0] = op;
            invalid[pos] = 1;
            d.bulk_out(&cbw(&invalid, 0, false)).unwrap();
            status(&mut d, 0, 1);
        }
    }
    for n in [8, 18, 18] {
        let mut sense = [0; 12];
        sense[0] = 3;
        sense[4] = n;
        d.bulk_out(&cbw(&sense, n.into(), true)).unwrap();
        let data = input(&mut d);
        assert_eq!(&data[..8], &[0x70, 0, 5, 0, 0, 0, 0, 10]);
        if n == 18 {
            assert_eq!(data[12], 0x24);
        }
        status(&mut d, 0, 0);
    }
    d.bulk_out(&cbw(&[0; 12], 0, false)).unwrap();
    status(&mut d, 0, 0);
    d.bulk_out(&cbw(&[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18, true))
        .unwrap();
    assert_eq!(input(&mut d)[2], 0);
    status(&mut d, 0, 0);
    let cmd = [0x12, 0, 0, 0, 36, 0, 0, 0, 0, 0, 0, 0];
    d.bulk_out(&cbw(&cmd, 36, true)).unwrap();
    let io = d.io.diagnostics().unwrap();
    let id = io.arm_out().unwrap();
    assert_eq!(io.received(id, b"STATUS\n", State::Pending), Some(7));
    let (ack, reply) = io.send().unwrap();
    let data = input(&mut d);
    assert_eq!(&data[..5], &[0, 0x80, 0, 1, 31]);
    assert_eq!(&data[32..], b"0.01");
    let old = d.queue_in().unwrap();
    d.control([0x21, 0xff, 0, 0, 2, 0, 0, 0]);
    assert!(d.finish_in(old, &mut [0; 64]).is_err());
    assert_eq!(reply, b"journal pending\r\n");
    assert!(d.io.diagnostics().unwrap().sent(ack));
    d.clear_halt(Pipe::In).unwrap();
    d.clear_halt(Pipe::Out).unwrap();
    d.bulk_out(&cbw(&cmd, 36, true)).unwrap();
    assert_eq!(input(&mut d), data);
    status(&mut d, 0, 0);
}

#[test]
fn logical_identity_uses_role_not_lun_geometry_or_backup_domain() {
    use mountweazle_core::{
        backup_identity::{Role::*, backup_id, lun_id},
        scsi::{Operation, UnitSerial},
    };
    // Python hashlib.sha256(domain + bytes(range(12))) independent vectors.
    let uid = [0x03020100, 0x07060504, 0x0b0a0908];
    let expected = [
        (DriveA, b"9cf9b56f52882fd0019f0143"),
        (DriveB, b"fff935019b38535bef3dd467"),
        (Diagnostics, b"f819f06aa3faf9061304b643"),
    ];
    let mut reply = [0; mountweazle_core::scsi::REPLY_BYTES];
    for order in [[0, 1, 2], [2, 0, 1], [1, 2, 0]] {
        for i in order {
            let (role, golden) = expected[i];
            let id = UnitSerial::new(role, uid).unwrap();
            assert_ne!(lun_id(role, uid).unwrap(), backup_id(uid));
            assert!(UnitSerial::new(role, [0; 3]).is_none());
            assert!(UnitSerial::new(role, [u32::MAX; 3]).is_none());
            assert!(matches!(
                id.inquiry(&[0x12, 1, 0, 0, 6, 0], &mut reply),
                Ok(Operation::Reply(6))
            ));
            assert_eq!(&reply[..6], &[0, 0, 0, 2, 0, 0x80]);
            for alloc in [0, 1, 4, 27, 28, 255] {
                let Ok(Operation::Reply(n)) = id.inquiry(&[0x12, 1, 0x80, 0, alloc, 0], &mut reply)
                else {
                    panic!()
                };
                assert_eq!(n, usize::from(alloc.min(28)));
                assert_eq!(&reply[..4], &[0, 0x80, 0, 24]);
                assert_eq!(&reply[4..28], golden);
            }
            for bad in [
                [0x12, 0, 0x80, 0, 28, 0],
                [0x12, 1, 0x83, 0, 28, 0],
                [0x12, 1, 0, 0, 28, 1],
            ] {
                assert!(id.inquiry(&bad, &mut reply).is_err());
            }
        }
    }
    let mut unique = std::collections::HashSet::new();
    for n in 1..=1024 {
        for role in [DriveA, DriveB, Diagnostics] {
            assert!(unique.insert(lun_id(role, [n, 2, 3]).unwrap()));
        }
    }
}

#[test]
fn transparent_vpd_distinguishes_three_roles_across_cold_attach() {
    for _ in 0..2 {
        let mut ws = mountweazle_core::diagnostic_fat::Workspace::empty();
        let mut d = Device::diagnostic(b"status", b"active", &mut ws);
        d.enable_synthetic_luns();
        d.identify_synthetic_luns([0x03020100, 0x07060504, 0x0b0a0908])
            .unwrap();
        for (lun, expected) in [
            (2, b"fff935019b38535bef3dd467"),
            (0, b"f819f06aa3faf9061304b643"),
            (1, b"9cf9b56f52882fd0019f0143"),
        ] {
            let mut c = cbw(&[0x12, 1, 0x80, 0, 28, 0], 28, true);
            c[13] = lun;
            d.bulk_out(&c).unwrap();
            let data = input(&mut d);
            assert_eq!(&data[4..], expected);
            status(&mut d, 0, 0);
        }
    }
}

#[test]
fn superseded_reset_releases_staged_data_without_a_status_ack() {
    let mut d = Device::default();
    let cmd = cbw(&[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, true);
    d.bulk_out(&cmd).unwrap();
    let old = d.queue_in().unwrap();
    d.begin_reset();
    assert!(matches!(
        d.control([0xa1, 0x21, 0, 0, 0, 0, 7, 0]),
        Reply::LineCoding(_)
    ));
    assert_eq!(d.drain_reset(true), Some(Drained::Superseded));
    d.clear_halt(Pipe::In).unwrap();
    d.clear_halt(Pipe::Out).unwrap();
    d.bulk_out(&cmd).unwrap();
    let new = d.queue_in().unwrap();
    let mut bytes = [0xaa; PACKET];
    assert_eq!(d.finish_in(old, &mut bytes), Err(Error::WrongPhase));
    assert_eq!(d.finish_in(new, &mut bytes), Ok(8));
    status(&mut d, 0, 0);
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
    let blank = [0xff; PAGE_BYTES];
    let mut page = blank;
    let (write, n) =
        journal_batch(&[&blank, &blank], &queue, &mut [0; PAGE_BYTES], &mut page).unwrap();
    assert_eq!(n, 16);
    let mut stored: [u8; PAGE_BYTES] = write.prepared().try_into().unwrap();
    let mut out = [0; BLOCK];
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
    let mut ws = Workspace::empty();
    let mut reports = Reports {
        boot_id: 7,
        generation: 8,
        ..Default::default()
    };
    reports.files[5] = snapshot;
    let mut d = Device::with_reports(b"status", b"active", reports, &mut ws);
    d.enable_synthetic_luns();
    d.identify_synthetic_luns([1, 2, 3]).unwrap();
    fn lookup(dir: &[u8], name: &[u8; 11]) -> (u32, usize) {
        let entry = dir
            .as_chunks::<32>()
            .0
            .iter()
            .find(|e| &e[..11] == name)
            .unwrap();
        let cluster = u16::from_le_bytes([entry[26], entry[27]]);
        (
            START + 3 + u32::from(cluster) - 2,
            u32::from_le_bytes(entry[28..].try_into().unwrap()) as usize,
        )
    }
    let (dir, _) = lookup(&read_blocks(&mut d, START + 2, 1), b"REPORTS    ");
    let (file, len) = lookup(&read_blocks(&mut d, dir, 1), b"EVENTS  LOG");
    assert_eq!(len, snapshot.len());
    d.bulk_out(&cbw(&rw(false, file, 1), BLOCK as u32, true))
        .unwrap();
    assert_eq!(input(&mut d), snapshot[..PACKET]);
    d.reset();
    d.clear_halt(Pipe::In).unwrap();
    d.clear_halt(Pipe::Out).unwrap();
    d.cut_next_checkpoint(513);
    d.bulk_out(&cbw(&rw(true, START + 8, 1), BLOCK as u32, false))
        .unwrap();
    for _ in 0..BLOCK / PACKET {
        d.bulk_out(&[0x57; PACKET]).unwrap();
    }
    d.clear_halt(Pipe::Out).unwrap();
    status(&mut d, BLOCK as u32, 1);
    sense(&mut d, 3, 0x0c);
    let data = read_blocks(&mut d, file, 1);
    assert_eq!(&data[..len], snapshot);
    assert!(data[len..].iter().all(|&b| b == 0));
}

#[test]
fn ufi_mode_pages_match_generated_media_and_cross_packet_boundary() {
    use mountweazle_core::scsi::{Medium, Operation, REPLY_BYTES, Sense, prepare_ufi_read};
    for (medium, code, rate, sectors) in [
        (Medium::Synthetic720, 0x1e, 250u16, 9),
        (Medium::Synthetic1440, 0x94, 500u16, 18),
    ] {
        let mut d = Device::ufi(medium);
        let mut cmd = [0x5a, 0, 0x3f, 0, 0, 0, 0, 0, 72, 0, 0, 0];
        d.bulk_out(&cbw(&cmd, 72, true)).unwrap();
        let mut all = input(&mut d);
        assert_eq!(all.len(), PACKET);
        all.extend(input(&mut d));
        status(&mut d, 0, 0);
        assert_eq!(all.len(), 72);
        assert_eq!(all[..8], [0, 70, code, 128, 0, 0, 0, 0]);
        assert_eq!(all[22..24], rate.to_be_bytes());
        assert_eq!(all[24..30], [2, sectors, 2, 0, 0, 80]);
        assert_eq!(all[39..41], [5, 30]);
        assert_eq!(all[48..50], 300u16.to_be_bytes());
        assert_eq!(all[52..56], [0x1b, 10, 0, 1]);
        assert_eq!(all[64..68], [0x1c, 6, 0, 5]);
        assert_eq!(medium.blocks(), 80 * 2 * u32::from(sectors));
        let mut reply = [0; REPLY_BYTES];
        for (code, offset, len) in [(1, 8, 12), (5, 20, 32), (0x1b, 52, 12), (0x1c, 64, 8)] {
            for pc in [0, 0x40, 0x80] {
                cmd[2] = pc | code;
                for alloc in 0..=u8::MAX {
                    cmd[8] = alloc;
                    let Ok(Operation::Reply(n)) =
                        prepare_ufi_read(&cmd, Sense::default(), medium, &mut reply)
                    else {
                        panic!()
                    };
                    assert_eq!(n, (8 + len).min(usize::from(alloc)));
                    assert_eq!(reply[1], (6 + len) as u8);
                    assert_eq!(reply[8..10], [code, (len - 2) as u8]);
                    if pc == 0x40 {
                        assert!(reply[10..].iter().all(|&v| v == 0));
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
        d.bulk_out(&cbw(&cmd, 255, true)).unwrap();
        d.clear_halt(Pipe::In).unwrap();
        status(&mut d, 255, 1);
        d.bulk_out(&cbw(&[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18, true))
            .unwrap();
        let data = input(&mut d);
        assert_eq!((data[2], data[12]), (5, 0x39));
        status(&mut d, 0, 0);
    }
}

fn ufi_read12(lba: u32, blocks: u32) -> [u8; 12] {
    let mut command = [0; 12];
    command[0] = 0xa8;
    command[2..6].copy_from_slice(&lba.to_be_bytes());
    command[6..10].copy_from_slice(&blocks.to_be_bytes());
    command
}

#[test]
fn ufi_read12_checks_full_width_before_scaling() {
    use mountweazle_core::scsi::{
        Medium, Operation, REPLY_BYTES, Sense, prepare, prepare_ufi_read,
    };
    for (medium, capacity) in [
        (Medium::Synthetic720, 1440u32),
        (Medium::Synthetic1440, 2880),
    ] {
        let mut reply = [0; REPLY_BYTES];
        let plan = |c: &[u8], out: &mut [u8; REPLY_BYTES]| {
            prepare_ufi_read(c, Sense::default(), medium, out)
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
                    _ => panic!("unexpected read intent"),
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
        let mut d = Device::ufi(medium);
        let command = cbw(&ufi_read12(0, 2), 1024, true);
        d.bulk_out(&command).unwrap();
        let first = input(&mut d);
        let old = d.queue_in().unwrap();
        d.reset();
        d.clear_halt(Pipe::In).unwrap();
        d.clear_halt(Pipe::Out).unwrap();
        d.bulk_out(&command).unwrap();
        assert!(d.finish_in(old, &mut [0; PACKET]).is_err());
        let data: Vec<_> = (0..1024 / PACKET).flat_map(|_| input(&mut d)).collect();
        status(&mut d, 0, 0);
        assert_eq!(&data[..PACKET], first);
        assert_eq!(&data[510..512], &[0x55, 0xaa]);
        assert_eq!(data[512], data[21]);
        let mut short = [0; 12];
        short[..10].copy_from_slice(&rw(false, 0, 2));
        d.bulk_out(&cbw(&short, 1024, true)).unwrap();
        assert_eq!(
            (0..1024 / PACKET)
                .flat_map(|_| input(&mut d))
                .collect::<Vec<_>>(),
            data
        );
        status(&mut d, 0, 0);
        for (cmd, asc) in [
            (ufi_read12(medium.blocks() - 1, 2), 0x21),
            (ufi_read12(0, 65537), 0x21),
            (
                {
                    let mut bad = ufi_read12(0, 1);
                    bad[1] = 1;
                    bad
                },
                0x24,
            ),
        ] {
            d.bulk_out(&cbw(&cmd, 512, true)).unwrap();
            assert_eq!(d.device.transport.phase(), Phase::HaltForStatus(Pipe::In));
            d.clear_halt(Pipe::In).unwrap();
            status(&mut d, 512, 1);
            d.bulk_out(&cbw(&[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18, true))
                .unwrap();
            let response = input(&mut d);
            assert_eq!((response[2], response[12], response[13]), (5, asc, 0));
            status(&mut d, 0, 0);
        }
        d.bulk_out(&cbw(&ufi_read12(u32::MAX, 0), 0, false))
            .unwrap();
        status(&mut d, 0, 0);
    }
}

// Independent examples based on usb_stor_ufi_command and usb_stor_Bulk_transport.
// CDB allocation and CBW transfer length need not be the same.
#[test]
fn linux_ufi_allocation_overrides_preserve_bot_residue() {
    use mountweazle_core::scsi::Medium;
    for (medium, code) in [(Medium::Synthetic720, 0x1e), (Medium::Synthetic1440, 0x94)] {
        let mut d = Device::ufi(medium);
        for (command, size) in [
            ([0x12, 0, 0, 0, 36, 0, 0, 0, 0, 0, 0, 0], 36u32),
            ([0x5a, 0, 0x3f, 0, 0, 0, 0, 0, 8, 0, 0, 0], 8),
            ([3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18),
        ] {
            for host in [size, 64, 72, 255] {
                d.bulk_out(&cbw(&command, host, true)).unwrap();
                let packet = input(&mut d);
                assert_eq!(packet.len(), size as usize);
                match command[0] {
                    0x12 => assert_eq!(&packet[..5], &[0, 128, 0, 1, 31]),
                    0x5a => assert_eq!(packet, [0, 70, code, 128, 0, 0, 0, 0]),
                    _ => assert_eq!(&packet[..8], &[0x70, 0, 0, 0, 0, 0, 0, 10]),
                }
                if host > size {
                    assert!(d.queue_in().is_err());
                    d.clear_halt(Pipe::In).unwrap();
                }
                status(&mut d, host - size, 0);
            }
        }
    }
}

#[test]
fn protected_ufi_writes_fail_before_data_and_report_precise_sense() {
    use mountweazle_core::scsi::Medium;
    for medium in [Medium::Synthetic720, Medium::Synthetic1440] {
        for opcode in [0x2a, 0xaa] {
            let mut d = Device::ufi(medium);
            let mut command = [0; 12];
            command[0] = opcode;
            d.bulk_out(&cbw(&command, 0, false)).unwrap();
            status(&mut d, 0, 0);
            let length = if opcode == 0x2a { 8 } else { 9 };
            command[length] = 1;
            for (position, value, expected) in [
                (1, 0, (7, 0x27)),
                (1, 1, (5, 0x24)),
                (11, 1, (5, 0x24)),
                (2, 1, (5, 0x21)),
            ] {
                let mut packet = command;
                packet[position] = value;
                d.bulk_out(&cbw(&packet, 512, false)).unwrap();
                assert_eq!(d.device.transport.phase(), Phase::HaltForStatus(Pipe::Out));
                assert!(d.bulk_out(&[0x55; PACKET]).is_err());
                d.clear_halt(Pipe::Out).unwrap();
                status(&mut d, 512, 1);
                d.bulk_out(&cbw(&[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18, true))
                    .unwrap();
                let sense = input(&mut d);
                assert_eq!((sense[2], sense[12]), expected);
                assert_eq!(sense[13], 0);
                status(&mut d, 0, 0);
            }
            d.bulk_out(&cbw(&ufi_read12(0, 1), 512, true)).unwrap();
            let data: Vec<_> = (0..BLOCK / PACKET).flat_map(|_| input(&mut d)).collect();
            assert_eq!(&data[3..11], b"MW TEST ");
            assert_eq!(&data[510..], &[0x55, 0xaa]);
            status(&mut d, 0, 0);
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
    const SLOTS: [&[u8]; 2] = [&BLANK, &BLANK];
    const EMPTY: Bank = [BLANK; 3];
    let mut scratch = Workspace::empty();
    let mut image = BLANK;
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        for cut in [None, Some(size_of::<Bank>() - 1)] {
            let mut source = Pair(Some([[0xa1; 16], [0x2d; 16]]));
            let attempt = Attempt::start(SLOTS, [&EMPTY; 2], &mut source).unwrap();
            let line = attempt.prompt();
            let mut ws = Workspace::empty();
            let mut d = Device::with_reports(&line, b"preserved", Default::default(), &mut ws);
            d.enable_synthetic_luns();
            d.identify_synthetic_luns([1, 2, 3]).unwrap();
            assert_eq!(&read_blocks(&mut d, START + 3, 1)[..line.len()], line);
            let mut fat = read_blocks(&mut d, START + 1, 1);
            // FAT12 cluster seven, odd entry, end of chain.
            fat[10] |= 0xf0;
            fat[11] = 0xff;
            let mut root = read_blocks(&mut d, START + 2, 1);
            let entry = &mut root[160..192];
            entry[..11].copy_from_slice(b"CONFIRM TXT");
            entry[11] = 0x20;
            entry[26..28].copy_from_slice(&7u16.to_le_bytes());
            entry[28..].copy_from_slice(&(line.len() as u32).to_le_bytes());
            let mut data = vec![0; BLOCK];
            data[..line.len()].copy_from_slice(&line);
            let sectors = [(1, fat), (2, root), (8, data)];
            for (step, index) in order.into_iter().enumerate() {
                let (lba, bytes) = &sectors[index];
                let last = step + 1 == sectors.len();
                if last && let Some(offset) = cut {
                    d.cut_next_checkpoint(offset);
                }
                d.bulk_out(&cbw(&rw(true, START + lba, 1), BLOCK as u32, false))
                    .unwrap();
                for packet in bytes.chunks(PACKET) {
                    d.bulk_out(packet).unwrap();
                }
                if last && cut.is_some() {
                    d.clear_halt(Pipe::Out).unwrap();
                    status(&mut d, BLOCK as u32, 1);
                    sense(&mut d, 3, 0x0c);
                } else {
                    status(&mut d, 0, 0);
                }
            }
            assert_eq!(&read_blocks(&mut d, START + 4, 1)[..9], b"preserved");
            image.fill(0xff);
            let result = attempt.confirm(d.committed_banks(), &mut scratch, &mut image);
            assert_eq!(result.is_ok(), cut.is_none());
            if cut.is_some() {
                assert_eq!(image, BLANK);
            }
            assert_eq!(history(SLOTS), History::RecoveryRequired);
            d.reset();
            let restarted = Attempt::start(
                SLOTS,
                d.committed_banks(),
                &mut Pair(Some([[0xb2; 16], [0x5c; 16]])),
            )
            .unwrap();
            assert!(
                restarted
                    .confirm(d.committed_banks(), &mut scratch, &mut image)
                    .is_err()
            );
        }
    }
}
