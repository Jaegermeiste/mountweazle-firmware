// SPDX-License-Identifier: MIT
use mountweazle_core::{
    composite::{CodingTicket, Composite, Drained, Idle, Reply},
    flash_service::State,
    transport::{Phase, Transport},
};

const RESET  : [u8; 8] = [0x21, 0xff, 0, 0, 2, 0, 0, 0];
const MAX    : [u8; 8] = [0xa1, 0xfe, 0, 0, 2, 0, 1, 0];
const SET    : [u8; 8] = [0x21, 0x20, 0, 0, 0, 0, 7, 0];
const GET    : [u8; 8] = [0xa1, 0x21, 0, 0, 0, 0, 7, 0];
const CODING : [u8; 7] = [0x80, 0x25, 0, 0, 0, 0, 8];
const DEFAULT: [u8; 7] = [0, 0xc2, 1, 0, 0, 0, 8];

fn idle(mask: u8) -> Idle {
    Idle {
        bulk_out  : mask & 1 != 0,
        bulk_in   : mask & 2 != 0,
        storage   : mask & 4 != 0,
        cdc_out   : mask & 8 != 0,
        cdc_in    : mask & 16 != 0,
        cdc_notify: mask & 32 != 0,
        ep0       : mask & 64 != 0,
    }
}

fn coding(composite: &mut Composite) -> CodingTicket {
    let Reply::ReceiveCoding(ticket) = composite.setup(SET) else {
        panic!("missing OUT request")
    };
    ticket
}

#[test]
fn configured_topology_matches_wrapper_limit() {
    for maximum in 0..=u8::MAX {
        let mut composite = Composite::default();
        assert_eq!(composite.setup(MAX),         Reply::Stall);
        assert_eq!(composite.configure(maximum), maximum <= 15);

        if maximum > 15 {
            continue;
        }

        assert!(!composite.configure(0));
        assert_eq!(composite.setup(MAX), Reply::MaxLun(maximum));

        for lun in 0..=u8::MAX {
            let mut cbw = [0; 31];
            cbw[..4].copy_from_slice(b"USBC");
            cbw[13] = lun;
            cbw[14] = 6;
            assert_eq!(
                composite.command(&mut Transport::default(), &cbw).is_ok(),
                lun <= maximum
            );
        }
    }
}

#[test]
fn malformed_requests_never_start_reset_or_change_coding() {
    let mut composite = Composite::default();
    assert!(composite.configure(2));

    for setup in [RESET, MAX, GET, SET] {
        for field in 0..8 {
            for byte in 0..=u8::MAX {
                if byte == setup[field] {
                    continue;
                }

                let mut bad = setup;
                bad[field] = byte;
                assert!(
                    matches!(composite.setup(bad), Reply::Unhandled | Reply::Stall),
                    "{bad:?}"
                );
                assert!(composite.bulk().is_some());
            }
        }
    }

    assert_eq!(composite.setup(GET), Reply::LineCoding(DEFAULT));
}

#[test]
fn superseded_control_data_is_never_applied() {
    let mut composite = Composite::default();
    assert!(composite.configure(0));
    let stale = coding(&mut composite);
    assert_eq!(composite.setup(MAX), Reply::MaxLun(0));
    let active = coding(&mut composite);
    assert_eq!(composite.coding_out(stale, &CODING), None);
    assert_eq!(
        composite.coding_out(active, &CODING[..6]),
        Some(Reply::Stall)
    );
    assert_eq!(composite.coding_out(active, &CODING), None);
    assert_eq!(composite.setup(GET),                  Reply::LineCoding(DEFAULT));
    let active = coding(&mut composite);
    assert_eq!(composite.coding_out(active, &CODING), Some(Reply::Ack));
    assert_eq!(composite.setup(GET),                  Reply::LineCoding(CODING));
    let stale = coding(&mut composite);
    composite.bus_reset();
    assert_eq!(
        composite.drain(&mut Transport::default(), idle(127)),
        Some(Drained::Unconfigured)
    );
    assert!(composite.configure(2));
    let new = coding(&mut composite);
    assert_eq!(composite.coding_out(stale, &CODING), None);
    assert_eq!(composite.setup(GET),                 Reply::LineCoding(DEFAULT));
    assert_eq!(composite.coding_out(new, &CODING),   None);
}

#[test]
fn class_reset_preserves_diagnostics_and_only_current_setup_gets_status() {
    for mask in 0..8 {
        let mut composite = Composite::default();
        let mut transport = Transport::default();
        assert!(composite.configure(2));
        let rx = composite.diagnostics().unwrap().arm_out().unwrap();
        assert_eq!(composite.setup(RESET), Reply::CancelStorage);
        assert!(composite.bulk().is_none());

        if mask != 7 {
            assert_eq!(composite.drain(&mut transport, idle(mask)), None);
        }

        let port = composite.diagnostics().unwrap();
        assert_eq!(port.received(rx, b"STATUS\n", State::Idle), Some(7));
        assert_eq!(port.send().unwrap().1,                      b"journal idle\r\n");
        assert_eq!(
            composite.drain(&mut transport, idle(7)),
            Some(Drained::AckClassReset)
        );
        assert_eq!(transport.phase(),                        Phase::ClearInAfterReset);
        assert_eq!(composite.drain(&mut transport, idle(7)), None);
        assert_eq!(composite.setup(RESET),                   Reply::CancelStorage);
        assert_eq!(composite.setup(GET),                     Reply::LineCoding(DEFAULT));
        assert_eq!(
            composite.drain(&mut transport, idle(7)),
            Some(Drained::Superseded)
        );
        assert_eq!(composite.setup(RESET), Reply::CancelStorage);
        assert_eq!(composite.setup(RESET), Reply::CancelStorage);
        assert_eq!(
            composite.drain(&mut transport, idle(7)),
            Some(Drained::AckClassReset)
        );
        assert_eq!(composite.drain(&mut transport, idle(7)), None);
    }
}

#[test]
fn bus_reset_supersedes_class_and_requires_every_owner_idle() {
    for mask in 0..128 {
        let mut composite = Composite::default();
        let mut transport = Transport::default();
        assert!(composite.configure(0));
        let old  = composite.diagnostics().unwrap().arm_out().unwrap();
        let bulk = composite
                       .bulk()
                       .unwrap()
                       .queue_out(&transport, b"old")
                       .unwrap();
        assert_eq!(composite.setup(RESET), Reply::CancelStorage);
        composite.bus_reset();
        assert_eq!(composite.setup(RESET), Reply::Stall);

        if mask != 127 {
            assert_eq!(composite.drain(&mut transport, idle(mask)), None);
        }

        assert!(composite.diagnostics().is_none() && composite.bulk().is_none());
        assert!(!composite.configure(2));
        assert_eq!(
            composite.drain(&mut transport, idle(127)),
            Some(Drained::Unconfigured)
        );
        assert!(composite.configure(2));
        let io      = composite.bulk().unwrap();
        let current = io.queue_out(&transport, b"new").unwrap();
        assert!(io.take_out(bulk, true).is_err());
        assert!(io.take_out(current, true).is_ok());
        let port  = composite.diagnostics().unwrap();
        let fresh = port.arm_out().unwrap();
        assert_eq!(port.received(old, b"RECOVER\n", State::Idle),     None);
        assert_eq!(port.received(fresh, b"STATUS\n", State::Pending), Some(7));
        assert_eq!(port.send().unwrap().1,                            b"journal pending\r\n");
    }
}

#[test]
fn interrupt_notification_survives_only_storage_reset() {
    let mut composite = Composite::default();
    let mut transport = Transport::default();
    assert!(composite.serial_state().is_none());
    assert!(composite.configure(0));
    let (id, bytes) = composite.serial_state().unwrap();
    assert_eq!(bytes, [0xa1, 0x20, 0, 0, 0, 0, 2, 0, 0, 0]);
    assert!(!composite.notified(id, false));
    assert_eq!(composite.setup(RESET), Reply::CancelStorage);
    assert!(composite.serial_state().is_none());
    assert_eq!(
        composite.drain(&mut transport, idle(7)),
        Some(Drained::AckClassReset)
    );
    assert!(composite.notified(id, true));
    assert!(!composite.notified(id, true));
    let (old, _) = composite.serial_state().unwrap();
    composite.bus_reset();
    assert_eq!(composite.drain(&mut transport, idle(127 ^ 32)), None);
    assert!(!composite.notified(old, true));
    assert!(composite.serial_state().is_none());
    assert_eq!(
        composite.drain(&mut transport, idle(127)),
        Some(Drained::Unconfigured)
    );
    assert!(composite.configure(0));
    let (fresh, _) = composite.serial_state().unwrap();
    assert!(!composite.notified(old, true));
    assert!(composite.notified(fresh, true));
}

#[test]
fn intervening_cdc_setup_invalidates_halt_clear_status() {
    let mut composite = Composite::default();
    let mut transport = Transport::default();
    assert!(composite.configure(0));
    assert_eq!(composite.setup(RESET), Reply::CancelStorage);
    assert_eq!(
        composite.drain(&mut transport, idle(7)),
        Some(Drained::AckClassReset)
    );
    let clear = [2, 1, 0, 0, 0x84, 0, 0, 0];
    assert_eq!(composite.setup(clear), Reply::Unhandled);
    let old = composite
                  .bulk()
                  .unwrap()
                  .begin_clear(&transport, clear)
                  .unwrap();
    assert_eq!(composite.setup(GET),   Reply::LineCoding(DEFAULT));
    assert_eq!(composite.setup(clear), Reply::Unhandled);
    let io      = composite.bulk().unwrap();
    let current = io.begin_clear(&transport, clear).unwrap();
    assert!(io.finish_clear(&mut transport, old, true, true).is_err());
    assert_eq!(transport.phase(), Phase::ClearInAfterReset);
    io.finish_clear(&mut transport, current, true, true)
        .unwrap();
    assert_eq!(transport.phase(), Phase::ClearOutAfterReset);
}

#[test]
fn only_confirmed_recovery_crosses_a_full_drain_once() {
    use mountweazle_core::{diagnostic_disk::Layout, settings::Diagnostics};

    for acknowledged in [false, true] {
        for mask in 0..=127 {
            let mut composite = Composite::default();
            let mut transport = Transport::default();
            assert!(composite.configure(2));
            let port   = composite.diagnostics().unwrap();
            let input  = port.arm_out().unwrap();
            let packet = b"RECOVER\nSTATUS\n";
            assert_eq!(
                port.received(input, packet, State::Idle),
                Some(packet.len())
            );
            let (ticket, reply) = port.send().unwrap();
            assert!(reply.starts_with(b"diagnostics requested"));

            if acknowledged {
                assert!(port.sent(ticket));
            }

            assert!(!port.take_recovery_request());
            composite.bus_reset();
            composite.bus_reset();
            assert!(!composite.take_attach_recovery());

            if mask != 127 {
                assert_eq!(composite.drain(&mut transport, idle(mask)), None);
                assert!(!composite.take_attach_recovery());
            }

            assert_eq!(
                composite.drain(&mut transport, idle(127)),
                Some(Drained::Unconfigured)
            );

            if acknowledged {
                assert!(!composite.configure(2));
            }

            let recover = composite.take_attach_recovery();
            assert_eq!(recover, acknowledged);
            assert_eq!(
                Layout::for_attach([1; 16], [2; 16], Diagnostics::Disabled, true, recover)
                    .unwrap()
                    .is_some(),
                acknowledged
            );
            assert!(!composite.take_attach_recovery());
            assert!(composite.configure(2));
            assert!(!composite.diagnostics().unwrap().sent(ticket));
        }
    }
}

#[test]
fn only_class_interface_requests_are_claimed_even_with_reversed_direction() {
    let mut composite = Composite::default();
    assert!(composite.configure(2));

    for request_type in 0..=u8::MAX {
        let mut storage = MAX;
        let mut serial  = GET;
        storage[0] = request_type;
        serial[0]  = request_type;

        let expected = match request_type {
            0xa1 => (Reply::MaxLun(2), Reply::LineCoding(DEFAULT)),
            0x21 => (Reply::Stall, Reply::Stall),
            _    => (Reply::Unhandled, Reply::Unhandled),
        };

        assert_eq!(
            (composite.setup(storage), composite.setup(serial)),
            expected
        );
    }
}
