// SPDX-License-Identifier: MIT
use mountweazle_core::{
    bot::HostTransfer,
    bulk_io::{BulkIo, PACKET, Reset},
    transport::{Error, Phase, Pipe, Transport},
};

fn read(transport: &mut Transport, len: u32) {
    let mut cbw = [0u8; 31];
    cbw[..8]  .copy_from_slice(b"USBCtest");
    cbw[8..12].copy_from_slice(&len.to_le_bytes());
    cbw[12] = 0x80;
    cbw[14] = 10;
    cbw[15] = 0x28;
    transport.command(&cbw, 0).unwrap();
    transport.plan(HostTransfer::In(len)).unwrap();
}

#[test]
fn bus_reset_supersedes_class_and_requires_fresh_configuration() {
    for mask in 0..8 {
        let mut io        = BulkIo::default();
        let mut transport = Transport::default();
        assert!(io.queue_out(&transport, b"old").is_err());
        assert!(io.queue_in(&mut transport, &[]).is_err());
        assert!(io.configure());
        assert!(io.queue_out(&transport, &[0; PACKET + 1]).is_err());
        let old = io.queue_out(&transport, b"old").unwrap();
        io.begin_reset(Reset::Class);
        io.begin_reset(Reset::Bus);
        io.begin_reset(Reset::Class);
        let mut reset = io.drain(&mut transport, mask & 1 != 0, mask & 2 != 0, mask & 4 != 0);

        if mask != 7 {
            assert_eq!(reset, None);
            assert!(!io.configure());
            assert!(io.take_out(old, true).is_err());
            reset = io.drain(&mut transport, true, true, true);
        }

        assert_eq!(reset, Some(Reset::Bus));
        assert!(io.queue_out(&transport, b"new").is_err());
        assert!(io.configure());
        let fresh = io.queue_out(&transport, b"new").unwrap();
        assert!(io.take_out(old, true).is_err());
        assert!(io.take_out(fresh, false).is_err());
        let (data, len) = io.take_out(fresh, true).unwrap();
        assert_eq!(&data[..len], b"new");
    }
}

#[test]
fn only_ack_advances_data_and_status() {
    let mut io        = BulkIo::default();
    let mut transport = Transport::default();
    assert!(io.configure());
    read(&mut transport, PACKET as u32 + 1);

    for len in 0..PACKET {
        assert_eq!(
            io.queue_in(&mut transport, &[1; PACKET][..len]),
            Err(Error::InvalidCount)
        );
    }

    let first = io.queue_in(&mut transport, &[1; PACKET]).unwrap();
    assert!(io.queue_in(&mut transport, &[1; PACKET]).is_err());
    assert!(io.sent(&mut transport, first, false).is_err());
    assert_eq!(io.transmit(first),                   Some([1; PACKET].as_slice()));
    assert_eq!(io.sent(&mut transport, first, true), Ok(Some(PACKET)));
    assert_eq!(io.transmit(first),                   None);
    assert_eq!(
        io.queue_in(&mut transport, &[2, 3]),
        Err(Error::InvalidCount)
    );
    let last = io.queue_in(&mut transport, &[2]).unwrap();
    assert_eq!(io.transmit(first), None);
    assert!(io.sent(&mut transport, first, true).is_err());
    assert_eq!(io.sent(&mut transport, last, true), Ok(Some(1)));
    assert_eq!(io.queue_in(&mut transport, &[]),    Err(Error::InvalidCount));
    transport.finish(true).unwrap();
    assert_eq!(io.queue_in(&mut transport, &[1]), Err(Error::InvalidCount));
    let csw = io.queue_in(&mut transport, &[]).unwrap();
    assert_eq!(&io.transmit(csw).unwrap()[..8], b"USBStest");
    assert!(io.sent(&mut transport, csw, false).is_err());
    assert_eq!(transport.phase(), Phase::StatusInFlight);
    io.begin_reset(Reset::Class);
    assert_eq!(io.transmit(csw), None);
    assert!(io.sent(&mut transport, csw, true).is_err());
    assert_eq!(io.drain(&mut transport, true, true, false), None);
    assert_eq!(
        io.drain(&mut transport, true, true, true),
        Some(Reset::Class)
    );
    assert_eq!(transport.phase(), Phase::ClearInAfterReset);
    assert!(io.queue_out(&transport, b"bad").is_err());
    transport.clear_halt(Pipe::In).unwrap();
    transport.clear_halt(Pipe::Out).unwrap();
    assert!(io.queue_out(&transport, b"new").is_ok());
    assert_eq!(io.transmit(csw), None);
}

#[test]
fn bus_reset_invalidates_every_in_packet_before_reusing_the_buffer() {
    const SECTOR : usize = mountweazle_core::scsi::BLOCK;
    const PACKETS: u8    = (SECTOR / PACKET) as u8;

    for cut in 0..=PACKETS {
        let mut io        = BulkIo::default();
        let mut transport = Transport::default();
        assert!(io.configure());
        read(&mut transport, SECTOR as u32);

        for pattern in 0..cut {
            let done = io.queue_in(&mut transport, &[pattern; PACKET]).unwrap();
            assert_eq!(io.sent(&mut transport, done, true), Ok(Some(PACKET)));
        }

        let stale = if cut == PACKETS {
            transport.finish(true).unwrap();
            io.queue_in(&mut transport, &[]).unwrap()
        } else {
            io.queue_in(&mut transport, &[cut; PACKET]).unwrap()
        };

        io.begin_reset(Reset::Bus);
        assert_eq!(io.transmit(stale),                          None);
        assert_eq!(io.drain(&mut transport, true, false, true), None);
        assert_eq!(io.drain(&mut transport, true, true, true),  Some(Reset::Bus));
        assert_eq!(transport.phase(),                           Phase::AwaitCommand);
        assert!(io.configure());
        read(&mut transport, 1);
        let fresh = io.queue_in(&mut transport, &[42]).unwrap();
        assert_eq!(io.transmit(stale), None);
        assert!(io.sent(&mut transport, stale, true).is_err());
        assert_eq!(io.transmit(fresh),                   Some([42].as_slice()));
        assert_eq!(io.sent(&mut transport, fresh, true), Ok(Some(1)));
        transport.finish(true).unwrap();
        let csw = io.queue_in(&mut transport, &[]).unwrap();
        assert_eq!(io.sent(&mut transport, csw, true), Ok(None));
        assert_eq!(transport.phase(),                  Phase::AwaitCommand);
    }
}

const CLEAR_IN : [u8; 8] = [2, 1, 0, 0, 0x84, 0, 0, 0];
const CLEAR_OUT: [u8; 8] = [2, 1, 0, 0, 0x05, 0, 0, 0];

#[test]
fn malformed_clear_and_superseded_ack_cannot_release_a_new_recovery() {
    let mut io        = BulkIo::default();
    let mut transport = Transport::default();
    assert!(io.configure());
    assert!(transport.command(b"bad", 0).is_err());
    assert!(io.begin_clear(&transport, CLEAR_IN).is_err());
    assert!(!io.may_arm_out(&transport));
    io.begin_reset(Reset::Class);
    assert_eq!(
        io.drain(&mut transport, true, true, true),
        Some(Reset::Class)
    );

    for setup in [CLEAR_IN, CLEAR_OUT] {
        for byte in 0..setup.len() {
            for value in 0..=u8::MAX {
                if value != setup[byte] {
                    let mut malformed = setup;
                    malformed[byte] = value;
                    assert!(io.begin_clear(&transport, malformed).is_err());
                }
            }
        }

        let aborted = io.begin_clear(&transport, setup).unwrap();
        assert!(io.begin_clear(&transport, setup).is_err());
        io.cancel_clear();
        let current = io.begin_clear(&transport, setup).unwrap();
        assert!(
            io.finish_clear(&mut transport, aborted, true, true)
                .is_err()
        );

        for (data0, ack) in [(false, false), (false, true), (true, false)] {
            assert!(
                io.finish_clear(&mut transport, current, data0, ack)
                    .is_err()
            );
            assert!(!io.may_arm_out(&transport));
        }

        io.finish_clear(&mut transport, current, true, true)
            .unwrap();
        assert!(
            io.finish_clear(&mut transport, current, true, true)
                .is_err()
        );
        assert_eq!(io.may_arm_out(&transport), setup == CLEAR_OUT);
    }

    let ticket = io.queue_out(&transport, b"cmd").unwrap();
    assert!(!io.may_arm_out(&transport));
    io.take_out(ticket, true).unwrap();
}

#[test]
fn repeated_resets_reject_control_status_from_the_previous_generation() {
    for reason in [Reset::Class, Reset::Bus] {
        let mut io        = BulkIo::default();
        let mut transport = Transport::default();
        assert!(io.configure());
        io.begin_reset(Reset::Class);
        io.drain(&mut transport, true, true, true).unwrap();
        let old = io.begin_clear(&transport, CLEAR_IN).unwrap();
        io.begin_reset(reason);
        assert!(io.finish_clear(&mut transport, old, true, true).is_err());
        assert!(io.begin_clear(&transport, CLEAR_IN).is_err());
        assert_eq!(io.drain(&mut transport, true, true, true), Some(reason));

        if reason == Reset::Bus {
            assert!(!io.may_arm_out(&transport));
            assert!(io.configure());
            io.begin_reset(Reset::Class);
            io.drain(&mut transport, true, true, true).unwrap();
        }

        let new = io.begin_clear(&transport, CLEAR_IN).unwrap();
        assert!(io.finish_clear(&mut transport, old, true, true).is_err());
        io.finish_clear(&mut transport, new, true, true).unwrap();
        assert_eq!(transport.phase(), Phase::ClearOutAfterReset);
    }
}

#[test]
fn final_out_waits_for_handler_and_short_device_transfer_halts_before_status() {
    let mut transport = Transport::default();
    let mut io        = BulkIo::default();
    assert!(io.configure());
    let mut cbw = [0; 31];
    cbw[..8].copy_from_slice(b"USBCtail");
    cbw[8]  = 64;
    cbw[14] = 10;
    cbw[15] = 0x2a;
    transport.command(&cbw, 0).unwrap();
    transport.plan(HostTransfer::Out(3)).unwrap();
    assert_eq!(io.queue_out(&transport, &[1; 4]), Err(Error::InvalidCount));
    let ticket              = io.queue_out(&transport, &[1; 3]).unwrap();
    let (_, received_bytes) = io.take_out(ticket, true).unwrap();
    transport
        .progress(Pipe::Out, received_bytes as u32)
        .unwrap();
    assert!(!io.may_arm_out(&transport));
    assert!(io.queue_out(&transport, &[2]).is_err());
    transport.finish(true).unwrap();
    assert!(io.queue_in(&mut transport, &[]).is_err());
    assert!(io.begin_clear(&transport, CLEAR_IN).is_err());
    let clear = io.begin_clear(&transport, CLEAR_OUT).unwrap();
    io.finish_clear(&mut transport, clear, true, true).unwrap();
    let status = io.queue_in(&mut transport, &[]).unwrap();
    assert_eq!(&io.transmit(status).unwrap()[8..], &[61, 0, 0, 0, 0]);
    assert!(!io.may_arm_out(&transport));
    io.sent(&mut transport, status, true).unwrap();
    assert!(io.may_arm_out(&transport));
}
