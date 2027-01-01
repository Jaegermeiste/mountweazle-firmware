// SPDX-License-Identifier: MIT
use mountweazle_core::{
    backup_identity::Role,
    composite::{Drained, Idle, Reply},
    flash_service::State,
    foreground::ConsoleOwner,
    settings::validate,
    split_usb::*,
    transport::Phase,
};
const SINGLE : &str = "[drive_a]\nphysical_unit=0\ninstance_id=one\nprofile=test\n";
const SECOND : &str = "[drive_b]\nphysical_unit=1\ninstance_id=two\nprofile=test\n";
const DISABLE: &str = "[diagnostics]\nenabled=false\n";
const IDLE   : Idle = Idle {
    ep0       : true,
    bulk_in   : true,
    bulk_out  : true,
    cdc_in    : true,
    cdc_out   : true,
    cdc_notify: true,
    storage   : true,
};
const EXTRA: DiagnosticIdle = DiagnosticIdle {
    input  : true,
    output : true,
    storage: true,
};

fn plan(config: &str, bytes: usize, recover: bool) -> Result<Attachment, PlanError> {
    let text      =
        format!("[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n{config}");
    let candidate = validate(text.as_bytes(), &[Some(8..=20), Some(8..=20)]).unwrap();
    Attachment::plan(&candidate, [None; 2], [1; 16], [2; 16], recover, bytes)
}

fn two() -> Attachment {
    plan(&format!("{SINGLE}{SECOND}"), 768, false).unwrap()
}

fn wrapper(lun: u8) -> [u8; 31] {
    let mut packet = [0; 31];
    packet[..4].copy_from_slice(b"USBC");
    packet[13] = lun;
    packet[14] = 6;
    packet
}

fn maximum(channel: u8) -> [u8; 8] {
    [0xa1, 0xfe, 0, 0, channel, 0, 1, 0]
}

fn reset(channel: u8) -> [u8; 8] {
    [0x21, 0xff, 0, 0, channel, 0, 0, 0]
}

#[test]
fn descriptors_and_memory_limits() {
    assert_eq!(SPLIT_PMA_BYTES,  592);
    assert_eq!(FLOPPY_PMA_BYTES, 464);

    for capacity in [512, 591] {
        assert!(matches!(
            plan(SINGLE, capacity, false),
            Err(PlanError::PacketMemory)
        ));
    }

    let disabled = format!("{SINGLE}{DISABLE}");
    assert!(matches!(
        plan(&disabled, 463, false),
        Err(PlanError::PacketMemory)
    ));
    let lone = plan(&disabled, 464, false).unwrap();
    assert_eq!(lone.descriptor().len(), 98);
    assert!(lone.layout().is_none());

    for (name, code) in [("SCSI", 6), ("UFI", 4)] {
        let config = format!("{SINGLE}[usb]\nfloppy_subclass={name}\n");
        let attach = plan(&config, 592, false).unwrap();
        assert!(attach.layout().is_some());
        let bytes = attach.descriptor();
        assert_eq!( bytes.len(),  121);
        assert_eq!(&bytes[2..5], &[121, 0, 4]);
        let mut interfaces = vec![];
        let mut endpoints  = vec![];
        let mut rest       = bytes;

        while !rest.is_empty() {
            let (header, next) = rest.split_at(rest[0] as usize);

            match header[1] {
                4 => interfaces.push((header[2], header[5], header[6], header[7])),
                5 => endpoints.push(header[2]),
                _ => (),
            }

            rest = next;
        }

        assert_eq!(
            interfaces,
            [(0, 2, 2, 0), (1, 10, 0, 0), (2, 8, code, 80), (3, 8, 6, 80)]
        );
        assert_eq!(endpoints, [129, 2, 131, 132, 5, 134, 7]);
    }
}

#[test]
fn interface_local_luns_and_isolated_errors() {
    let mut owner = Split::default();
    assert!(owner.command(FLOPPY, &wrapper(0)).is_err());
    assert!(owner.configure(&two()));
    assert!(!owner.configure(&two()));
    assert_eq!(owner.setup(maximum(FLOPPY)),      Reply::MaxLun(1));
    assert_eq!(owner.setup(maximum(DIAGNOSTICS)), Reply::MaxLun(0));
    assert!(owner.command(0, &wrapper(0)).is_err());
    assert_eq!(owner.command(FLOPPY, &wrapper(1)).unwrap().0, Role::DriveB);
    assert_eq!(
        owner.command(DIAGNOSTICS, &wrapper(0)).unwrap().0,
        Role::Diagnostics
    );
    assert!(owner.command(FLOPPY, &wrapper(0)).is_err());

    for (config, role) in [(SINGLE, Role::DriveA), (SECOND, Role::DriveB)] {
        let mut owner = Split::default();
        assert!(owner.configure(&plan(config, 768, false).unwrap()));
        assert!(owner.command(DIAGNOSTICS, &wrapper(1)).is_err());
        assert_eq!(owner.diagnostic_io().unwrap().1.phase(),      Phase::HaltBoth);
        assert_eq!(owner.command(FLOPPY, &wrapper(0)).unwrap().0, role);
    }
}

#[test]
fn class_and_bus_cancellation() {
    let mut owner = Split::default();
    assert!(owner.configure(&two()));
    let (bulk, transport) = owner.diagnostic_io().unwrap();
    assert!(!bulk.configure());
    assert!(
        bulk.begin_clear(transport, [2, 1, 0, 0, DIAGNOSTIC_IN, 0, 0, 0])
            .is_err()
    );
    assert!(bulk.begin_clear(transport, [0; 8]).is_err());
    let old = bulk.queue_out(transport, &wrapper(0)).unwrap();
    assert!(
        bulk.begin_clear(transport, [2, 1, 0, 0, DIAGNOSTIC_IN, 0, 0, 0])
            .is_err()
    );
    assert!(bulk.take_out(old, false).is_err());
    assert_eq!(owner.setup(reset(DIAGNOSTICS)), Reply::CancelStorage);
    owner.supersede_setup();
    assert_eq!(owner.drain_diagnostics(EXTRA), Some(Drained::Superseded));

    assert_eq!(owner.setup(reset(DIAGNOSTICS)), Reply::CancelStorage);
    assert!(owner.diagnostic_io().is_none());
    assert_eq!(owner.drain_diagnostics(Default::default()), None);
    assert_eq!(owner.setup(maximum(FLOPPY)),                Reply::MaxLun(1));
    assert_eq!(owner.drain_diagnostics(EXTRA),              Some(Drained::Superseded));
    assert_eq!(owner.drain_diagnostics(EXTRA),              None);
    assert_eq!(owner.setup(reset(DIAGNOSTICS)),             Reply::CancelStorage);
    assert_eq!(owner.drain_diagnostics(EXTRA),              Some(Drained::AckClassReset));
    let (bulk, transport) = owner.diagnostic_io().unwrap();
    assert!(
        bulk.begin_clear(transport, [2, 1, 0, 0, 0x84, 0, 0, 0])
            .is_err()
    );
    let clear = bulk
                    .begin_clear(transport, [2, 1, 0, 0, DIAGNOSTIC_IN, 0, 0, 0])
                    .unwrap();
    bulk.finish_clear(transport, clear, true, true).unwrap();
    let clear = bulk
                    .begin_clear(transport, [2, 1, 0, 0, DIAGNOSTIC_OUT, 0, 0, 0])
                    .unwrap();
    bulk.finish_clear(transport, clear, true, true).unwrap();
    assert_eq!(owner.setup(reset(FLOPPY)), Reply::CancelStorage);
    assert!(owner.floppy_io().is_none());
    assert!(owner.diagnostic_io().is_some());
    assert_eq!(
        owner.drain_primary(IDLE, EXTRA),
        Some(Drained::AckClassReset)
    );
    assert!(owner.floppy_io().is_some());
    owner.setup(reset(DIAGNOSTICS));
    owner.bus_reset();
    assert_eq!(owner.setup(maximum(DIAGNOSTICS)), Reply::Stall);
    assert!(owner.diagnostic_io().is_none());
    assert_eq!(owner.drain_primary(IDLE, Default::default()), None);
    assert_eq!(
        owner.drain_primary(
            IDLE,
            DiagnosticIdle {
                input: true,
                output: false,
                storage: true
            }
        ),
        None
    );
    assert_eq!(
        owner.drain_primary(
            IDLE,
            DiagnosticIdle {
                storage: false,
                ..EXTRA
            }
        ),
        None
    );
    assert_eq!(owner.drain_primary(Default::default(), EXTRA), None);
    assert_eq!(
        owner.drain_primary(IDLE, EXTRA),
        Some(Drained::Unconfigured)
    );
    assert!(owner.configure(&two()));
    let (bulk, transport) = owner.diagnostic_io().unwrap();
    let fresh             = bulk.queue_out(transport, &wrapper(0)).unwrap();
    assert!(bulk.take_out(old, true).is_err());
    assert_eq!(bulk.take_out(fresh, true).unwrap().1, 31);
}

#[test]
fn recovery_restores_diagnostics_independently() {
    let mut owner  = Split::default();
    let     config = format!("{SINGLE}{DISABLE}");
    assert!(owner.configure(&plan(&config, 512, false).unwrap()));
    assert_eq!(owner.setup(maximum(DIAGNOSTICS)), Reply::Stall);
    assert!(owner.command(DIAGNOSTICS, &wrapper(0)).is_err());
    let Reply::ReceiveCoding(ticket) = owner.setup([0x21, 0x20, 0, 0, 0, 0, 7, 0]) else {
        panic!()
    };
    assert_eq!(
        owner.coding_out(ticket, &[0, 0xc2, 1, 0, 0, 0, 8]),
        Some(Reply::Ack)
    );
    let (ticket, _) = owner.serial_state().unwrap();
    assert!(owner.notified(ticket, true));
    let port  = owner.console().unwrap();
    let input = port.arm_out().unwrap();
    assert_eq!(port.received(input, b"RECOVER\n", State::Idle), Some(8));
    let (output, _) = port.send().unwrap();
    assert!(port.sent(output));
    owner.bus_reset();
    assert_eq!(
        owner.drain_primary(IDLE, Default::default()),
        Some(Drained::Unconfigured)
    );
    assert!(owner.recovery_due());
    assert!(owner.configure(&plan(&config, 768, true).unwrap()));
    assert_eq!(owner.setup(maximum(DIAGNOSTICS)), Reply::MaxLun(0));
}

#[test]
fn planner_uses_frozen_command_set_and_logical_role() {
    use mountweazle_core::scsi::{Medium::*, Operation, REPLY_BYTES, Sense};
    let mut reply = [0; REPLY_BYTES];
    let     media = [Synthetic1440, Synthetic720];
    let     sense = [Sense::default(); 3];

    for (value, len, expected) in [
        ("SCSI",  6, Ok(())),
        ("SCSI", 10, Ok(())),
        ("SCSI", 12, Ok(())),
        ("SCSI", 16, Ok(())),
        ("UFI",  16, Err(Sense::BAD_FIELD)),
        ("UFI",  12, Ok(())),
        ("UFI",   6, Err(Sense::BAD_FIELD)),
    ] {
        let mut owner  = Split::default();
        let     config = format!("{SECOND}[usb]\nfloppy_subclass={value}\n");
        assert!(owner.configure(&plan(&config, 768, false).unwrap()));
        let mut inquiry = wrapper(0);
        inquiry[14] = len;
        inquiry[15] = 0x12;
        inquiry[19] =  36;
        inquiry[8]  =  36;
        inquiry[12] = 128;
        let (role, result) = owner
                                 .prepare(FLOPPY, &inquiry, media, sense, &mut reply)
                                 .unwrap();
        assert_eq!(role, Role::DriveB);
        assert_eq!(
            result.map(|operation| assert!(matches!(operation, Operation::Reply(36)))),
            expected
        );

        if expected.is_ok() {
            assert_eq!(&reply[16..30], b"SYNTHETIC 720K");
            assert_eq!( reply[3],      if value == "UFI" { 1 } else { 2 });
        }

        inquiry[14] = 6;
        let (role, result) = owner
                                 .prepare(DIAGNOSTICS, &inquiry, media, sense, &mut reply)
                                 .unwrap();
        assert_eq!(role, Role::Diagnostics);
        assert!(matches!(result, Ok(Operation::Reply(36))));
        assert_eq!(&reply[16..30], b"DIAGNOSTIC RAM");
    }

    let mut owner = Split::default();
    assert!(
        owner
            .prepare(FLOPPY, &wrapper(0), media, sense, &mut reply)
            .is_err()
    );
    assert_eq!(reply, [0; REPLY_BYTES]);
    let text      =
        format!("[system]\nschema_version=1\n{SINGLE}[profile.test]\nhead_settle_ms=12\n");
    let candidate = validate(text.as_bytes(), &[Some(8..=20), None]).unwrap();
    assert!(matches!(
        Attachment::plan(
            &candidate,
            [Some(Diagnostic), None],
            [1; 16],
            [2; 16],
            false,
            768
        ),
        Err(PlanError::InvalidMedium)
    ));
    assert!(matches!(
        Attachment::plan(&candidate, [None; 2], [1; 16], [1; 16], false, 768),
        Err(PlanError::InvalidIdentity)
    ));
}

#[test]
fn delayed_diagnostic_storage_blocks_drain_and_repeated_reset_is_safe() {
    use mountweazle_core::{bulk_io::Reset, transport::Transport};
    let mut transport = Transport::default();
    let mut bulk      = DiagnosticBulk::default();
    bulk.begin_reset(Reset::Class);
    assert_eq!(bulk.drain(&mut transport, true, true, true), None);
    assert!(bulk.configure());
    bulk.begin_reset(Reset::Class);
    bulk.begin_reset(Reset::Class);
    assert_eq!(bulk.drain(&mut transport, true, false, true), None);
    assert_eq!(bulk.drain(&mut transport, true, true, false), None);
    assert_eq!(
        bulk.drain(&mut transport, true, true, true),
        Some(Reset::Class)
    );
}

#[test]
fn simultaneous_bulk_commands_keep_distinct_packets_status_and_tags() {
    use mountweazle_core::{bot::HostTransfer, bulk_io::PACKET};
    let mut owner = Split::default();
    assert!(owner.configure(&two()));
    let mut inquiry = wrapper(0);
    inquiry[8]  =   1;
    inquiry[12] = 128;
    inquiry[15] = 0x12;

    for interface in [FLOPPY, DIAGNOSTICS] {
        inquiry[4] = interface;
        owner.command(interface, &inquiry).unwrap();
    }

    let (bulk, transport) = owner.floppy_io().unwrap();
    transport.plan(HostTransfer::In(1)).unwrap();
    let floppy = bulk.queue_in(transport, &[FLOPPY]).unwrap();
    assert!(bulk.queue_in(transport, &[FLOPPY]).is_err());
    assert!(bulk.queue_out(transport, &[0; PACKET + 1]).is_err());
    let (bulk, transport) = owner.diagnostic_io().unwrap();
    transport.plan(HostTransfer::In(1)).unwrap();
    assert!(bulk.queue_in(transport, &[]).is_err());
    let diagnostic = bulk.queue_in(transport, &[DIAGNOSTICS]).unwrap();
    assert!(bulk.queue_in(transport, &[DIAGNOSTICS]).is_err());
    assert_eq!(bulk.transmit(diagnostic), Some([DIAGNOSTICS].as_slice()));
    assert!(bulk.sent(transport, diagnostic, false).is_err());
    bulk.sent(transport, diagnostic, true).unwrap();
    transport.finish(true).unwrap();
    assert!(bulk.queue_in(transport, &[1]).is_err());
    let status = bulk.queue_in(transport, &[]).unwrap();
    assert_eq!(bulk.transmit(status).unwrap()[4], DIAGNOSTICS);
    assert!(bulk.transmit(diagnostic).is_none());
    bulk.sent(transport, status, true).unwrap();
    assert!(bulk.queue_out(transport, &[0; PACKET + 1]).is_err());
    let (bulk, transport) = owner.floppy_io().unwrap();
    assert_eq!(bulk.transmit(floppy), Some([FLOPPY].as_slice()));
    bulk.sent(transport, floppy, true).unwrap();
    transport.finish(true).unwrap();
    let status = bulk.queue_in(transport, &[]).unwrap();
    assert_eq!(bulk.transmit(status).unwrap()[4], FLOPPY);
    bulk.sent(transport, status, true).unwrap();
}

#[test]
fn split_scsi_advertises_protection_and_rejects_writes_before_data() {
    use mountweazle_core::scsi::{Medium::*, Operation, REPLY_BYTES, Sense};

    for (interface, lun) in [(FLOPPY, 0), (FLOPPY, 1), (DIAGNOSTICS, 0)] {
        let mut reply   = [0; REPLY_BYTES];
        let mut command = |cdb: &[u8], length: u32, direction: u8| {
            let mut owner = Split::default();
            assert!(owner.configure(&two()));
            let mut packet = wrapper(lun);
            packet[8..12].copy_from_slice(&length.to_le_bytes());
            packet[12] = direction;
            packet[14] = cdb.len() as u8;
            packet[15..15 + cdb.len()].copy_from_slice(cdb);
            let (_, result) = owner
                                  .prepare(
                                      interface,
                                      &packet,
                                      [Synthetic1440, Synthetic720],
                                      [Sense::default(); 3],
                                      &mut reply,
                                  )
                                  .unwrap();
            (result, reply)
        };
        let (result, bytes) = command(&[0x1a, 8, 63, 0, 32, 0], 32, 128);
        assert!(matches!(result, Ok(Operation::Reply(4))));
        assert_eq!(&bytes[..4], &[3, 0, 128, 0]);
        let (result, bytes) = command(&[0x5a, 0, 63, 0, 0, 0, 0, 0, 4, 0], 4, 128);
        assert!(matches!(result, Ok(Operation::Reply(4))));
        assert_eq!(&bytes[..4], &[0, 6, 0, 128]);
        let (result, _) = command(&[0x2a, 0, 0, 0, 0, 0, 0, 0, 1, 0], 512, 0);
        assert!(matches!(result, Err(Sense::PROTECTED)));
    }
}

#[test]
fn scheduled_commands_share_transparent_padding_rules() {
    for subclass in ["SCSI", "UFI"] {
        let config     = format!("{SINGLE}{SECOND}[usb]\nfloppy_subclass={subclass}\n");
        let attachment = plan(&config, 768, false).unwrap();

        for lun in [0, 1] {
            for width in [6, 10, 12, 16] {
                let mut packet = wrapper(lun);
                packet[4..8] .copy_from_slice(b"test");
                packet[8..12].copy_from_slice(&18u32.to_le_bytes());
                packet[12] = 128;
                packet[14] = width;
                packet[15] =  3;
                packet[19] = 18;

                let decode = |packet: &[u8; 31]| {
                    let mut owner = Split::default();
                    assert!(owner.configure(&attachment));
                    let (_, command) = owner.command(FLOPPY, packet).unwrap();
                    assert_eq!(command.lun,  lun);
                    assert_eq!(command.tag, *b"test");
                    assert_eq!(
                        command.transfer,
                        mountweazle_core::bot::HostTransfer::In(18)
                    );
                    command.cdb.len()
                };

                let declared = usize::from(width);
                assert_eq!(
                    decode(&packet),
                    if subclass == "SCSI" { 6 } else { declared }
                );
                packet[14 + declared] = 1;
                assert_eq!(decode(&packet), declared);
                packet[14 + declared] = 0;
                packet[15]            = 0x2a;
                assert_eq!(decode(&packet), declared);
            }
        }
    }
}

#[test]
fn padded_request_sense_is_limited_to_exact_transparent_requests() {
    use mountweazle_core::scsi::{Medium::*, Operation, REPLY_BYTES, Sense};
    const PADDED: [u8; 12] = [3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0];

    for lun in [0, 1] {
        let check = |interface, cdb: &[u8], flags, requested: u32| {
            let mut split = Split::default();
            assert!(split.configure(&two()));
            let mut packet = wrapper(lun);
            packet[8..12].copy_from_slice(&requested.to_le_bytes());
            packet[12] = flags;
            packet[14] = cdb.len() as u8;
            packet[15..15 + cdb.len()].copy_from_slice(cdb);
            let mut reply       = [0; REPLY_BYTES];
            let     (_, result) = split
                                      .prepare(
                                          interface,
                                          &packet,
                                          [Synthetic1440, Synthetic720],
                                          [Sense::BAD_FIELD, Sense::PROTECTED, Sense::default()],
                                          &mut reply,
                                      )
                                      .unwrap();
            (result, reply)
        };
        let (result, reply) = check(FLOPPY, &PADDED, 128, 18);
        assert!(matches!(result, Ok(Operation::Sense(18))));

        let expected = if lun == 0 {
            Sense::BAD_FIELD
        } else {
            Sense::PROTECTED
        };

        assert_eq!(reply[..18], expected.fixed());

        for width in 1..=16 {
            let mut cdb = [0; 16];
            cdb[..6].copy_from_slice(&PADDED[..6]);
            let supported   = matches!(width, 6 | 10 | 12 | 16);
            let (result, _) = check(FLOPPY, &cdb[..width], 128, 18);
            assert_eq!(result.is_ok(), supported);

            if lun == 0 {
                assert_eq!(
                    check(DIAGNOSTICS, &cdb[..width], 128, 18).0.is_ok(),
                    supported
                );
            }

            if !supported {
                continue;
            }

            for index in 0..width {
                if index == 4 {
                    continue;
                }

                let mut changed = cdb;
                changed[index] ^= 1;
                assert!(check(FLOPPY, &changed[..width], 128, 18).0.is_err());
            }

            for allocation in [0, 1, 17, 18, 32, 252, 255] {
                cdb[4] = allocation;
                let (result, _) = check(FLOPPY, &cdb[..width], 128, u32::from(allocation));
                assert!(
                    matches!(result, Ok(Operation::Sense(bytes)) if bytes == usize::from(allocation.min(18)))
                );
            }
        }

        for width in [10, 12, 16] {
            let mut capacity = [0; 16];
            capacity[0] = 0x25;
            assert!(matches!(
                check(FLOPPY, &capacity[..width], 128, 8).0,
                Ok(Operation::Reply(8))
            ));
            capacity[width - 1] = 1;
            assert!(check(FLOPPY, &capacity[..width], 128, 8).0.is_err());
        }

        for opcode in [0x7f, 0x88, 0x8a, 0xff] {
            let mut unknown = [0; 16];
            unknown[0] = opcode;
            assert!(matches!(
                check(FLOPPY, &unknown, 128, 512).0,
                Err(Sense::BAD_OPCODE)
            ));
        }
    }
}

#[test]
fn pending_sense_belongs_to_the_attached_drive() {
    use mountweazle_core::scsi::{Medium::*, Operation, REPLY_BYTES, Sense};

    assert!(!Operation::Sense(0).retires_sense(3));
    assert!(Operation::Sense(18).retires_sense(3));
    assert!(!Operation::Reply(36).retires_sense(0x12));
    assert!(Operation::Ready.retires_sense(0));

    for opcode in [0, 3, 0x12] {
        let mut split  = Split::default();
        let     config = format!("{SECOND}[usb]\nfloppy_subclass=UFI\n");
        assert!(split.configure(&plan(&config, 768, false).unwrap()));
        let mut packet = wrapper(0);
        packet[14] = 12;
        packet[15] = opcode;
        packet[19] = if opcode == 0 { 0 } else { 18 };
        let mut reply          = [0; REPLY_BYTES];
        let     (role, result) = split
                                     .prepare(
                                         FLOPPY,
                                         &packet,
                                         [Synthetic1440, Synthetic720],
                                         [Sense::default(), Sense::BAD_ADDRESS, Sense::default()],
                                         &mut reply,
                                     )
                                     .unwrap();
        assert_eq!(role, Role::DriveB);

        match opcode {
            0 => assert!(matches!(result, Err(Sense::BAD_ADDRESS))),
            3 => assert_eq!(reply[..18], Sense::BAD_ADDRESS.fixed()),
            _ => assert!(matches!(result, Ok(Operation::Reply(18)))),
        }
    }
}

#[test]
fn unavailable_storage_leaves_only_the_mount_console() {
    use mountweazle_core::native_usb::CDC_ONLY_CONFIG;
    assert_eq!(CDC_PMA_BYTES, 336);
    assert!(matches!(
        Attachment::cdc_only(335),
        Err(PlanError::PacketMemory)
    ));
    let fallback = Attachment::cdc_only(336).unwrap();
    assert_eq!(fallback.descriptor(), CDC_ONLY_CONFIG);
    assert!(fallback.layout().is_none());
    let mut owner = Split::default();
    assert!(owner.configure(&two()));
    assert!(!owner.configure(&fallback));
    let old = owner.console().unwrap().arm_out().unwrap();
    owner.bus_reset();
    assert!(!owner.configure(&fallback));
    assert_eq!(
        owner.drain_primary(IDLE, EXTRA),
        Some(Drained::Unconfigured)
    );
    assert!(owner.configure(&fallback));
    assert!(owner.floppy_io().is_none());
    assert!(owner.diagnostic_io().is_none());

    for interface in [FLOPPY, DIAGNOSTICS] {
        assert_eq!(owner.setup(maximum(interface)), Reply::Stall);
        assert_eq!(owner.setup(reset(interface)),   Reply::Stall);
        assert!(owner.command(interface, &wrapper(0)).is_err());
    }

    let port   = owner.console().unwrap();
    let ticket = port.arm_out().unwrap();
    assert_eq!(port.received(old, b"RECOVER\n", State::Idle), None);
    // Stock GET_INFO must never trigger a binary reply or a mode change.
    assert_eq!(port.received(ticket, &[0, 3, 0], State::Idle), Some(3));
    assert!(port.send().is_none());
    let ticket = port.arm_out().unwrap();
    assert_eq!(port.received(ticket, b"\n", State::Idle), Some(1));
    let (out, reply) = port.send().unwrap();
    assert_eq!(reply, b"ERROR unknown command\r\n");
    assert!(port.sent(out));
    assert!(!owner.recovery_due());
}

#[test]
fn only_acknowledged_recovery_survives_repeated_storage_failure() {
    let     fallback = Attachment::cdc_only(CDC_PMA_BYTES).unwrap();
    let mut owner    = Split::default();

    for ack in [false, true] {
        assert!(owner.configure(&fallback));
        let port  = owner.console().unwrap();
        let input = port.arm_out().unwrap();
        assert_eq!(port.received(input, b"recover\n", State::Idle), Some(8));
        let (output, _) = port.send().unwrap();

        if ack {
            assert!(port.sent(output));
        }

        owner.bus_reset();
        assert_eq!(
            owner.drain_primary(IDLE, EXTRA),
            Some(Drained::Unconfigured)
        );
        assert_eq!(owner.recovery_due(), ack);
    }

    assert!(owner.configure(&fallback));
    owner.bus_reset();
    assert_eq!(
        owner.drain_primary(IDLE, EXTRA),
        Some(Drained::Unconfigured)
    );

    for policy in ["enabled=false", "auto_assign_drive_letter=true"] {
        let config = format!("{SINGLE}[diagnostics]\n{policy}\n");
        assert!(!owner.configure(&plan(&config, SPLIT_PMA_BYTES, false).unwrap()));
        assert!(owner.recovery_due());
    }

    assert!(owner.configure(&two()));
    assert_eq!(owner.setup(maximum(DIAGNOSTICS)), Reply::MaxLun(0));
    assert!(!owner.recovery_due());
}
