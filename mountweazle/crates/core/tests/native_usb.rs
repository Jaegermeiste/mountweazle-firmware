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
    let mut rest = bytes.as_slice();
    let mut interfaces = Vec::new();
    let mut endpoints = Vec::new();
    let mut owner = None;
    let mut association = None;
    let mut union = None;
    let mut pma_end = 192; // 64-byte descriptor table + two EP0 banks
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
    assert_eq!(union, Some((0, 1)));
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
    let mut port = DiagnosticPort::default();
    let get = [0xa1, 0x21, 0, 0, 0, 0, 7, 0];
    let set = [0x21, 0x20, 0, 0, 0, 0, 7, 0];
    let coding = [0x80, 0x25, 0, 0, 0, 0, 8];
    assert_eq!(port.control(set, &coding), PortReply::Ack);
    for len in [0, 6, 8] {
        assert_eq!(port.control(set, &vec![0; len]), PortReply::Stall);
    }
    let mut invalid = coding;
    invalid[5] = 5;
    assert_eq!(port.control(set, &invalid), PortReply::Stall);
    assert_eq!(port.control(get, &[]), PortReply::LineCoding(coding));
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
