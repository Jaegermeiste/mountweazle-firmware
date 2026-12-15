// SPDX-License-Identifier: MIT
use mountweazle_core::{
    bot::HostTransfer,
    bulk_io::{BulkIo, PACKET, Reset},
    transport::{Error, Phase, Pipe, Transport},
};

fn read(t: &mut Transport, len: u32) {
    let mut cbw = [0u8; 31];
    cbw[..8].copy_from_slice(b"USBCtest");
    cbw[8..12].copy_from_slice(&len.to_le_bytes());
    cbw[12] = 0x80;
    cbw[14] = 10;
    cbw[15] = 0x28;
    t.command(&cbw, 0).unwrap();
    t.plan(HostTransfer::In(len)).unwrap();
}

#[test]
fn bus_reset_supersedes_class_and_requires_fresh_configuration() {
    for mask in 0..8 {
        let mut io = BulkIo::default();
        let mut t = Transport::default();
        assert!(io.queue_out(&t, b"old").is_err());
        assert!(io.configure());
        let old = io.queue_out(&t, b"old").unwrap();
        io.begin_reset(Reset::Class);
        io.begin_reset(Reset::Bus);
        io.begin_reset(Reset::Class);
        let mut reset = io.drain(&mut t, mask & 1 != 0, mask & 2 != 0, mask & 4 != 0);
        if mask != 7 {
            assert_eq!(reset, None);
            assert!(!io.configure());
            assert!(io.take_out(old, true).is_err());
            reset = io.drain(&mut t, true, true, true);
        }
        assert_eq!(reset, Some(Reset::Bus));
        assert!(io.queue_out(&t, b"new").is_err());
        assert!(io.configure());
        let fresh = io.queue_out(&t, b"new").unwrap();
        assert!(io.take_out(old, true).is_err());
        assert!(io.take_out(fresh, false).is_err());
        let (data, len) = io.take_out(fresh, true).unwrap();
        assert_eq!(&data[..len], b"new");
    }
}

#[test]
fn only_ack_advances_data_and_status() {
    let mut io = BulkIo::default();
    let mut t = Transport::default();
    assert!(io.configure());
    read(&mut t, PACKET as u32 + 1);
    for len in 0..PACKET {
        assert_eq!(
            io.queue_in(&mut t, &[1; PACKET][..len]),
            Err(Error::InvalidCount)
        );
    }
    let first = io.queue_in(&mut t, &[1; PACKET]).unwrap();
    assert!(io.sent(&mut t, first, false).is_err());
    assert_eq!(io.transmit(first), Some([1; PACKET].as_slice()));
    assert_eq!(io.sent(&mut t, first, true), Ok(Some(PACKET)));
    assert_eq!(io.queue_in(&mut t, &[2, 3]), Err(Error::InvalidCount));
    let last = io.queue_in(&mut t, &[2]).unwrap();
    assert!(io.sent(&mut t, first, true).is_err());
    assert_eq!(io.sent(&mut t, last, true), Ok(Some(1)));
    t.finish(true).unwrap();
    assert_eq!(io.queue_in(&mut t, &[1]), Err(Error::InvalidCount));
    let csw = io.queue_in(&mut t, &[]).unwrap();
    assert_eq!(&io.transmit(csw).unwrap()[..8], b"USBStest");
    assert!(io.sent(&mut t, csw, false).is_err());
    assert_eq!(t.phase(), Phase::StatusInFlight);
    io.begin_reset(Reset::Class);
    assert_eq!(io.transmit(csw), None);
    assert!(io.sent(&mut t, csw, true).is_err());
    assert_eq!(io.drain(&mut t, true, true, false), None);
    assert_eq!(io.drain(&mut t, true, true, true), Some(Reset::Class));
    assert_eq!(t.phase(), Phase::ClearInAfterReset);
    assert!(io.queue_out(&t, b"bad").is_err());
    t.clear_halt(Pipe::In).unwrap();
    t.clear_halt(Pipe::Out).unwrap();
    assert!(io.queue_out(&t, b"new").is_ok());
}

#[test]
fn bus_reset_invalidates_every_in_packet_before_reusing_the_buffer() {
    const SECTOR: usize = mountweazle_core::scsi::BLOCK;
    const PACKETS: u8 = (SECTOR / PACKET) as u8;
    for cut in 0..=PACKETS {
        let mut io = BulkIo::default();
        let mut t = Transport::default();
        assert!(io.configure());
        read(&mut t, SECTOR as u32);
        for n in 0..cut {
            let done = io.queue_in(&mut t, &[n; PACKET]).unwrap();
            assert_eq!(io.sent(&mut t, done, true), Ok(Some(PACKET)));
        }
        let stale = if cut == PACKETS {
            t.finish(true).unwrap();
            io.queue_in(&mut t, &[]).unwrap()
        } else {
            io.queue_in(&mut t, &[cut; PACKET]).unwrap()
        };
        io.begin_reset(Reset::Bus);
        assert_eq!(io.transmit(stale), None);
        assert_eq!(io.drain(&mut t, true, false, true), None);
        assert_eq!(io.drain(&mut t, true, true, true), Some(Reset::Bus));
        assert_eq!(t.phase(), Phase::AwaitCommand);
        assert!(io.configure());
        read(&mut t, 1);
        let fresh = io.queue_in(&mut t, &[42]).unwrap();
        assert_eq!(io.transmit(stale), None);
        assert!(io.sent(&mut t, stale, true).is_err());
        assert_eq!(io.transmit(fresh), Some([42].as_slice()));
        assert_eq!(io.sent(&mut t, fresh, true), Ok(Some(1)));
        t.finish(true).unwrap();
        let csw = io.queue_in(&mut t, &[]).unwrap();
        assert_eq!(io.sent(&mut t, csw, true), Ok(None));
        assert_eq!(t.phase(), Phase::AwaitCommand);
    }
}
