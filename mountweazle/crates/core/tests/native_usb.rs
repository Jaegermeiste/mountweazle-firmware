// SPDX-License-Identifier: MIT
use mountweazle_core::control::{Action, dispatch};
use mountweazle_core::native_usb::{DIAGNOSTIC_CONFIG, MASS_STORAGE};

#[test]
fn walk_wire_descriptors_and_budget_each_endpoint() {
    let bytes = &DIAGNOSTIC_CONFIG;
    assert_eq!(
        usize::from(u16::from_le_bytes([bytes[2], bytes[3]])),
        bytes.len()
    );
    let mut rest        = bytes.as_slice();
    let mut interfaces  = Vec::new();
    let mut endpoints   = Vec::new();
    let mut owner       = None;
    let mut association = None;
    let mut union       = None;
    let mut pma_end     = 192; // 64-byte descriptor table + two EP0 banks

    while !rest.is_empty() {
        let length = usize::from(rest[0]);
        assert!((2..=rest.len()).contains(&length));
        let (desc, next) = rest.split_at(length);
        rest = next;

        match desc[1] {
            11 => association = Some((desc[2], desc[3])),

            4 => {
                owner = Some(desc[2]);
                interfaces.push((desc[2], desc[4], desc[5], desc[6], desc[7]));
            }

            0x24 if desc[2] == 6 => union = Some((desc[3], desc[4])),

            5 => {
                let size = u16::from_le_bytes([desc[4], desc[5]]);
                endpoints.push((owner.unwrap(), desc[2], desc[3], size, pma_end));
                pma_end += size;
            }

            _ => {}
        }
    }

    assert_eq!(interfaces.len(), usize::from(bytes[4]));
    assert_eq!(
        interfaces,
        [(0, 1, 2, 2, 0), (1, 2, 10, 0, 0), (2, 2, 8, 6, 0x50)]
    );
    assert_eq!(association, Some((0, 2)));
    assert_eq!(union,       Some((0, 1)));
    assert_eq!(
        endpoints,
        [
            (0, 0x81, 3, 16, 192),
            (1, 2, 2, 64, 208),
            (1, 0x83, 2, 64, 272),
            (2, 0x84, 2, 64, 336),
            (2, 5, 2, 64, 400)
        ]
    );
    assert_eq!(512 - pma_end, 48);

    for iface in [0, 1] {
        assert_eq!(
            dispatch([0x21, 0xff, 0, 0, iface, 0, 0, 0], MASS_STORAGE, 0),
            Action::Unhandled
        );
    }
}

#[test]
fn diagnostic_line_changes_are_isolated_from_bot_and_legacy() {
    use mountweazle_core::native_usb::{DiagnosticPort, PortReply};
    let mut port   = DiagnosticPort::default();
    let     get    = [0xa1, 0x21, 0, 0, 0, 0, 7, 0];
    let     set    = [0x21, 0x20, 0, 0, 0, 0, 7, 0];
    let     coding = [0x80, 0x25, 0, 0, 0, 0, 8];
    assert_eq!(port.control(set, &coding), PortReply::Ack);

    for len in [0, 6, 8] {
        assert_eq!(port.control(set, &vec![0; len]), PortReply::Stall);
    }

    let mut invalid = coding;
    invalid[5] = 5;
    assert_eq!(port.control(set, &invalid), PortReply::Stall);
    assert_eq!(port.control(get, &[]),      PortReply::LineCoding(coding));
    assert_eq!(
        port.control([0x21, 0x22, 3, 0, 0, 0, 0, 0], &[]),
        PortReply::Ack
    );
    assert!(port.dtr());
    assert_eq!(port.serial_state(), [0xa1, 0x20, 0, 0, 0, 0, 2, 0, 0, 0]);
    assert_eq!(
        port.control([0x21, 0xff, 0, 0, 2, 0, 0, 0], &[]),
        PortReply::Unhandled
    );
    assert_eq!(dispatch(set, MASS_STORAGE, 0), Action::Unhandled);
}

#[test]
fn native_serial_uses_a_separate_domain_and_no_writable_state() {
    use mountweazle_core::{
        backup_identity::{Role::*, backup_id, lun_id, native_id},
        native_usb::controller_serial,
    };

    // Independent SHA-256 vectors for UID bytes 00..0b and 0c..17.
    for (uid, expected) in [
        (
            [0x03020100, 0x07060504, 0x0b0a0908],
            b"8B0A6328E4B8B86464B7C9C5",
        ),
        (
            [0x0f0e0d0c, 0x13121110, 0x17161514],
            b"38F53B58F507B638621A36E6",
        ),
    ] {
        assert_eq!(controller_serial(uid).as_ref(), Some(expected));
        let id = native_id(uid).unwrap();
        assert_ne!(id, backup_id(uid));

        for role in [DriveA, DriveB, Diagnostics] {
            assert_ne!(Some(id), lun_id(role, uid));
        }
    }

    for invalid in [[0; 3], [u32::MAX; 3]] {
        assert_eq!(controller_serial(invalid), None);
    }
}

#[test]
fn multiple_lines_survive_every_packet_split_and_reply_backpressure() {
    use mountweazle_core::{flash_service::State, native_usb::DiagnosticIo};
    let commands = b"STATUS\r\nSTATUS\nBAD\nSTATUS\nRECOVER\n";

    for cut in 0..=commands.len() {
        let mut io      = DiagnosticIo::default();
        let mut replies = Vec::new();

        for chunk in [&commands[..cut], &commands[cut..]] {
            if chunk.is_empty() {
                continue;
            }

            let ticket = io.arm_out().unwrap();
            assert_eq!(io.received(ticket, chunk, State::Idle), Some(chunk.len()));
            assert_eq!(io.received(ticket, chunk, State::Idle), None);

            while let Some((id, reply)) = io.send() {
                replies.push(reply);
                assert!(io.send().is_none());
                assert!(!io.take_recovery_request());
                assert!(io.sent(id));
                assert!(!io.sent(id));
            }
        }

        assert_eq!(
            replies.as_slice(),
            &[
                b"journal idle\r\n".as_slice(),
                b"journal idle\r\n",
                b"ERROR unknown command\r\n",
                b"journal idle\r\n",
                b"diagnostics requested for next attach\r\n"
            ]
        );
        assert!(io.take_recovery_request());
        assert!(!io.take_recovery_request());
    }
}

#[test]
fn full_packet_drains_one_line_per_send_and_bus_reset_discards_the_suffix() {
    use mountweazle_core::{
        flash_service::State,
        native_usb::{BULK_PACKET, DiagnosticIo},
    };
    let lines = [b'\n'; BULK_PACKET as usize];

    for cut in 0..=lines.len() {
        let mut io = DiagnosticIo::default();
        let     rx = io.arm_out().unwrap();
        assert_eq!(io.received(rx, &lines, State::Idle), Some(lines.len()));

        for _ in 0..cut {
            assert!(io.arm_out().is_none());
            let (tx, message) = io.send().unwrap();
            assert_eq!(message, b"ERROR unknown command\r\n");
            assert!(io.sent(tx));
        }

        let pending = io.send();
        assert_eq!(pending.is_none(), cut == lines.len());
        io.begin_reset();
        assert!(!io.drain_reset(false));
        assert!(io.send().is_none());
        assert!(io.drain_reset(true));

        if let Some((late, _)) = pending {
            assert!(!io.sent(late));
        }

        assert!(io.send().is_none());
        assert!(io.arm_out().is_some());
    }
}

#[test]
fn invalid_count_cannot_join_two_fragments_into_a_recovery_command() {
    use mountweazle_core::{
        flash_service::State,
        native_usb::{BULK_PACKET, DiagnosticIo},
    };
    let mut io = DiagnosticIo::default();

    for (input, accepted) in [
        ( b"RECO".as_slice(),             4),
        (&[0; BULK_PACKET as usize + 1],  0),
        ( b"VER\nSTATUS\n",              11),
    ] {
        let rx = io.arm_out().unwrap();
        assert_eq!(io.received(rx, input, State::Pending), Some(accepted));
    }

    for expected in [
        b"ERROR unknown command\r\n".as_slice(),
        b"journal pending\r\n",
    ] {
        let (tx, msg) = io.send().unwrap();
        assert_eq!(msg, expected);
        assert!(io.sent(tx));
    }

    assert!(!io.take_recovery_request());
}

#[test]
fn bot_reset_preserves_cdc_backlog_but_bus_reset_retires_it() {
    use mountweazle_core::{
        bulk_io::{BulkIo, Reset},
        flash_service::State,
        native_usb::DiagnosticIo,
        transport::{Phase, Transport},
    };
    let mut bot       = BulkIo::default();
    let mut transport = Transport::default();
    assert!(bot.configure());
    let mut io       = DiagnosticIo::default();
    let     commands = b"STATUS\nSTATUS\nRECOVER\n";
    let     input    = io.arm_out().unwrap();
    assert_eq!(
        io.received(input, commands, State::Pending),
        Some(commands.len())
    );
    let (first, message) = io.send().unwrap();
    assert_eq!(message, b"journal pending\r\n");
    bot.begin_reset(Reset::Class);
    assert!(bot.drain(&mut transport, true, true, false).is_none());
    assert!(io.sent(first));
    let (second, message) = io.send().unwrap();
    assert_eq!(message, b"journal pending\r\n");
    assert_eq!(
        bot.drain(&mut transport, true, true, true),
        Some(Reset::Class)
    );
    assert_eq!(transport.phase(), Phase::ClearInAfterReset);
    assert!(!io.sent(first));
    assert!(io.sent(second));
    let (late, message) = io.send().unwrap();
    assert!(message.starts_with(b"diagnostics requested"));
    assert!(!io.take_recovery_request());
    bot.begin_reset(Reset::Bus);
    io.begin_reset();
    assert_eq!(
        bot.drain(&mut transport, true, true, true),
        Some(Reset::Bus)
    );
    assert!(io.drain_reset(true));
    assert!(!io.sent(late));
    assert!(!io.take_recovery_request());
    assert!(io.send().is_none());
}

#[test]
fn recover_waits_for_all_accepted_replies_including_trailing_status() {
    use mountweazle_core::{flash_service::State, native_usb::DiagnosticIo};
    let mut io       = DiagnosticIo::default();
    let     input    = io.arm_out().unwrap();
    let     commands = b"RECOVER\nSTATUS\n";
    assert_eq!(
        io.received(input, commands, State::Idle),
        Some(commands.len())
    );
    let (first, _) = io.send().unwrap();
    assert!(io.sent(first));
    assert!(io.arm_out().is_none());
    assert!(!io.take_recovery_request());
    let (last, status) = io.send().unwrap();
    assert_eq!(status, b"journal idle\r\n");
    assert!(!io.take_recovery_request());
    assert!(io.sent(last));
    assert!(io.take_recovery_request());
    assert!(!io.take_recovery_request());
}

#[test]
fn status_identifies_the_failed_stage_even_after_backpressure() {
    use mountweazle_core::{
        flash_service::{Fault, State},
        native_usb::DiagnosticIo,
    };

    for (fault, reason) in [
        (Fault::Erase,      "erase error"   ),
        (Fault::Program,    "program error" ),
        (Fault::Protection, "protected"     ),
        (Fault::Readback,   "readback error"),
    ] {
        let mut io     = DiagnosticIo::default();
        let     rx     = io.arm_out().unwrap();
        let     packet = b"status\nStAtUs\n";
        assert_eq!(
            io.received(rx, packet, State::VolatileOnly(fault)),
            Some(packet.len())
        );

        for _ in 0..2 {
            let (ticket, reply) = io.send().unwrap();
            assert_eq!(reply, format!("journal volatile: {reason}\r\n").as_bytes());
            assert!(io.sent(ticket));
        }
    }
}
