// SPDX-License-Identifier: MIT
//! Wire-level integration checks using only one synthetic volatile scratch LUN.
#[path = "support/ram.rs"]
mod ram;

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
    d.device.transport.clear_halt(Pipe::In).unwrap();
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
            assert_eq!(
                d.device.transport.clear_halt(Pipe::Out),
                Err(Error::WrongPhase)
            );
            d.device.transport.clear_halt(Pipe::In).unwrap();
            d.device.transport.clear_halt(Pipe::Out).unwrap();
        } else {
            d.bulk_out(&[0xcc; 3]).unwrap();
            d.device.transport.clear_halt(Pipe::Out).unwrap();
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
    d.device.transport.clear_halt(Pipe::In).unwrap();
    status(&mut d, 512, 2);
    assert_eq!(d.device.transport.phase(), Phase::HaltBoth);
    d.reset();
    d.device.transport.clear_halt(Pipe::In).unwrap();
    d.device.transport.clear_halt(Pipe::Out).unwrap();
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
    ep.device.transport.clear_halt(Pipe::In).unwrap();
    ep.device.transport.clear_halt(Pipe::Out).unwrap();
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
    ep.device.transport.clear_halt(Pipe::In).unwrap();
    ep.device.transport.clear_halt(Pipe::Out).unwrap();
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
    assert_eq!(d.control(reset), Action::Reset);
    assert_eq!(d.consume_in(&mut [0; PACKET]), Err(Error::WrongPhase));
    assert_eq!(d.device.transport.phase(), Phase::ClearInAfterReset);
    d.device.transport.clear_halt(Pipe::In).unwrap();
    d.device.transport.clear_halt(Pipe::Out).unwrap();
    assert_eq!(d.control(get), Action::ReplyMaxLun(0));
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
        d.device.transport.clear_halt(Pipe::Out).unwrap();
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
            d.device.transport.clear_halt(Pipe::Out).unwrap();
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
    assert_eq!(
        d.control([0xa1, 0xfe, 0, 0, 2, 0, 1, 0]),
        mountweazle_core::control::Action::ReplyMaxLun(2)
    );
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
    d.device.transport.clear_halt(Pipe::Out).unwrap();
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
                d.device.transport.clear_halt(Pipe::In).unwrap();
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
    let mut reply = [0; 36];
    let m = Medium::Synthetic720;
    let valid = [0x23, 0, 0, 0, 0, 0, 0, 0, 12, 0, 0, 0];
    assert!(prepare(&valid, Sense::default(), m, &mut reply).is_err());
    for other in [Medium::Diagnostic, Medium::Scratch] {
        assert!(prepare_ufi_read(&valid, other, &mut reply).is_err());
    }
    for n in 0..=16 {
        let mut cmd = valid.to_vec();
        cmd.resize(n, 0);
        assert_eq!(prepare_ufi_read(&cmd, m, &mut reply).is_ok(), n == 12);
    }
    for i in [1, 2, 3, 4, 5, 6, 9, 10, 11] {
        let mut cmd = valid;
        cmd[i] = 0xff;
        assert!(prepare_ufi_read(&cmd, m, &mut reply).is_err());
    }
    for op in [0x25, 0x28, 0x2a] {
        let mut cmd = [0; 12];
        cmd[0] = op;
        assert!(prepare_ufi_read(&cmd[..10], m, &mut reply).is_err());
        assert_eq!(prepare_ufi_read(&cmd, m, &mut reply).is_ok(), op != 0x2a);
        cmd[11] = 1;
        assert!(prepare_ufi_read(&cmd, m, &mut reply).is_err());
    }
}
