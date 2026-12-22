// SPDX-License-Identifier: MIT
//! Build-only foreground EP0 adapter for synthetic PMA events. The controller
//! adapter must clear old CTR flags and flush its TX slot on SETUP or RESET.
#![no_std]
use mountweazle_core::native_usb::{DIAGNOSTIC_CONFIG, SERIAL_CHARS};

const CONFIG_BYTES  : u8      = 0;
const LANGUAGE_BYTES: u8      = 1;
const SERIAL_BYTES  : u8      = 2;
const GET_DESCRIPTOR: u16     = 0x0680;
const CONFIGURATION : u16     = 0x0200;
const STRING_ZERO   : u16     = 0x0300;
const SERIAL_INDEX  : u16     = 3;
const SERIAL        : u16     = STRING_ZERO + SERIAL_INDEX;
const EN_US         : u16     = 0x0409;
const STRING_TYPE   : u8      = 3;
const LANGUAGE      : [u8; 4] = [4, STRING_TYPE, EN_US as u8, (EN_US >> 8) as u8];
const SERIAL_LEN    : usize   = 2 + SERIAL_CHARS * 2;
const _: () = assert!(SERIAL_LEN <= MPS as usize);

const IDLE             : u8 =  0;
const DESCRIPTOR_IN    : u8 =  1;
const STATUS_OUT       : u8 =  2;
const ADDRESS_STATUS_IN: u8 =  3;
const STALL            : u8 =  4;
const MPS              : u8 = 64;

#[repr(C)]
#[derive(Default)]
pub struct Control {
    phase          : u8,
    address        : u8,
    pending_address: u8,
    offset         : u8,
    limit          : u8,
    descriptor     : u8,
    // Populate once from controller_serial before USB attachment.
    // Preserve across bus resets. No UID or flash read in this window.
    serial         : [u8; SERIAL_CHARS],
}

#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_reset(ep: &mut Control) {
    ep.phase           = IDLE;
    ep.address         = 0;
    ep.pending_address = 0;
    ep.offset          = 0;
    ep.limit           = 0;
    ep.descriptor      = CONFIG_BYTES;
}

/// USB setup fields are decoded from little-endian PMA words by the caller.
/// Each new SETUP supersedes the previous transfer, including a pending address.
#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_setup(
    ep          : &mut Control,
    kind_request: u16,
    value       : u16,
    index       : u16,
    length      : u16,
) {
    ep.pending_address = 0;
    ep.offset          = 0;
    ep.limit           = 0;
    ep.descriptor      = CONFIG_BYTES;

    ep.phase = match (kind_request, value, index, length) {
        (GET_DESCRIPTOR, STRING_ZERO, 0, 1..) => {
            ep.limit      = length.min(LANGUAGE.len() as u16) as u8;
            ep.descriptor = LANGUAGE_BYTES;
            DESCRIPTOR_IN
        }

        (GET_DESCRIPTOR, SERIAL, EN_US, 1..)
            if ep
                .serial
                .iter()
                .all(|b| matches!(b,b'0'..=b'9'|b'A'..=b'F')) =>
        {
            ep.limit      = length.min(SERIAL_LEN as u16) as u8;
            ep.descriptor = SERIAL_BYTES;
            DESCRIPTOR_IN
        }

        (GET_DESCRIPTOR, CONFIGURATION, 0, 1..) => {
            ep.limit = length.min(DIAGNOSTIC_CONFIG.len() as u16) as u8;
            DESCRIPTOR_IN
        }

        (0x0500, 0..=127, 0, 0) => {
            ep.pending_address = value as u8;
            ADDRESS_STATUS_IN
        }

        _ => STALL,
    };
}

/// Positive length or zero for status IN. Negative values distinguish STALL
/// (-2) and no queued IN (-1). Repeated peeks leave a packet retryable.
#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_tx_len(ep: &Control) -> i16 {
    match ep.phase {
        DESCRIPTOR_IN     => ep.limit.saturating_sub(ep.offset).min(MPS).into(),
        ADDRESS_STATUS_IN => 0,
        STALL             => -2,
        _                 => -1,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_tx_byte(ep: &Control, packet_offset: u8) -> i16 {
    if ep.phase != DESCRIPTOR_IN || i16::from(packet_offset) >= mw_ep0_tx_len(ep) {
        return -1;
    }

    let offset = usize::from(ep.offset) + usize::from(packet_offset);
    match ep.descriptor {
        CONFIG_BYTES   => DIAGNOSTIC_CONFIG.get(offset).copied(),
        LANGUAGE_BYTES => LANGUAGE.get(offset).copied(),

        SERIAL_BYTES => match offset {
            0               => Some(SERIAL_LEN as u8),
            1               => Some(STRING_TYPE),
            n if n % 2 == 1 => Some(0),
            n               => ep.serial.get((n - 2) / 2).copied(),
        },

        _ => None,
    }
    .map_or(-1, i16::from)
}

/// Call only for a confirmed IN packet from the current transfer.
/// A nonnegative return asks the controller to apply the acknowledged address.
#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_in_complete(ep: &mut Control) -> i16 {
    match ep.phase {
        ADDRESS_STATUS_IN => {
            ep.address = ep.pending_address;
            ep.phase   = IDLE;
            return ep.address.into();
        }

        DESCRIPTOR_IN => {
            ep.offset += mw_ep0_tx_len(ep) as u8;

            if ep.offset == ep.limit {
                ep.phase = STATUS_OUT;
            }
        }

        _ => {}
    }

    -1
}

#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_status_out(ep: &mut Control, length: u16) -> bool {
    let ok = ep.phase == STATUS_OUT && length == 0;
    ep.phase = if ok { IDLE } else { STALL };
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_descriptor_prefix_and_retransmit() {
        for requested in 1..=100 {
            let mut ep = Control::default();
            mw_ep0_setup(&mut ep, 0x0680, 0x0200, 0, requested);
            let mut offset = 0;

            while ep.phase == DESCRIPTOR_IN {
                let packet_bytes = mw_ep0_tx_len(&ep) as u8;
                assert!(packet_bytes > 0 && packet_bytes <= MPS);

                for i in 0..packet_bytes {
                    let byte = mw_ep0_tx_byte(&ep, i);
                    assert_eq!(byte, DIAGNOSTIC_CONFIG[offset + usize::from(i)].into());
                    assert_eq!(byte, mw_ep0_tx_byte(&ep, i));
                }

                assert_eq!(mw_ep0_tx_byte(&ep, packet_bytes), -1);
                offset += usize::from(packet_bytes);
                assert_eq!(mw_ep0_in_complete(&mut ep), -1);
            }

            assert_eq!(offset, usize::from(requested).min(DIAGNOSTIC_CONFIG.len()));
            assert!(mw_ep0_status_out(&mut ep, 0));
        }
    }

    #[test]
    fn reset_and_setup_cancel_transfers_and_pending_address() {
        let mut ep = Control::default();

        for complete_first_packet in [false, true] {
            mw_ep0_setup(&mut ep, 0x0680, 0x0200, 0, 255);

            if complete_first_packet {
                mw_ep0_in_complete(&mut ep);
            }

            mw_ep0_reset(&mut ep);
            assert_eq!(mw_ep0_tx_len(&ep),          -1);
            assert_eq!(mw_ep0_in_complete(&mut ep), -1);
        }

        mw_ep0_setup(&mut ep, 0x0500,  42, 0, 0);
        mw_ep0_setup(&mut ep, 0x0500, 128, 0, 0);
        assert_eq!(mw_ep0_tx_len(&ep),          -2);
        assert_eq!(mw_ep0_in_complete(&mut ep), -1);
        assert_eq!(ep.address,                   0);
        mw_ep0_setup(&mut ep, 0x0500, 42, 0, 0);
        assert_eq!(mw_ep0_tx_len(&ep),          0);
        assert_eq!(mw_ep0_in_complete(&mut ep), 42);
        mw_ep0_reset(&mut ep);
        assert_eq!(ep.address, 0);
    }
}

#[test]
fn cached_serial_prefixes_survive_reset_and_cancel_on_setup() {
    let mut ep = Control::default();
    mw_ep0_setup(&mut ep, GET_DESCRIPTOR, SERIAL, EN_US, 255);
    assert_eq!(mw_ep0_tx_len(&ep), -2);
    ep.serial =
        mountweazle_core::native_usb::controller_serial([0x03020100, 0x07060504, 0x0b0a0908])
            .unwrap();
    let expected = b"8B0A6328E4B8B86464B7C9C5";

    for length in 1..=255 {
        mw_ep0_reset(&mut ep);
        mw_ep0_setup(&mut ep, GET_DESCRIPTOR, SERIAL, EN_US, length);
        let response_bytes = length.min(50) as u8;
        assert_eq!(mw_ep0_tx_len(&ep), i16::from(response_bytes));

        for i in 0..response_bytes {
            let byte = match i {
                0               => 50,
                1               => 3,
                i if i % 2 == 1 => 0,
                i               => expected[usize::from(i / 2) - 1],
            };

            assert_eq!(mw_ep0_tx_byte(&ep, i), i16::from(byte));
        }

        assert_eq!(mw_ep0_tx_byte(&ep, response_bytes), -1);
        mw_ep0_setup(&mut ep, GET_DESCRIPTOR, STRING_ZERO, 0, 4);

        for (i, byte) in [4, 3, 9, 4].into_iter().enumerate() {
            assert_eq!(mw_ep0_tx_byte(&ep, i as u8), byte);
        }

        mw_ep0_in_complete(&mut ep);
        assert!(mw_ep0_status_out(&mut ep, 0));
    }

    mw_ep0_setup(&mut ep, GET_DESCRIPTOR, SERIAL, 0, 50);
    assert_eq!(mw_ep0_tx_len(&ep), -2);
    ep.serial[0] = b'Z';
    mw_ep0_setup(&mut ep, GET_DESCRIPTOR, SERIAL, EN_US, 50);
    assert_eq!(mw_ep0_tx_len(&ep), -2);
}
