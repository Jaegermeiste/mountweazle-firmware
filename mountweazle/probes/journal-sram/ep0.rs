// SPDX-License-Identifier: MIT
//! Build-only foreground EP0 adapter for synthetic PMA events. The controller
//! adapter must clear old CTR flags and flush its TX slot on SETUP or RESET.
#![no_std]
use mountweazle_core::native_usb::DIAGNOSTIC_CONFIG;

const IDLE: u8 = 0;
const CONFIG_IN: u8 = 1;
const STATUS_OUT: u8 = 2;
const ADDRESS_STATUS_IN: u8 = 3;
const STALL: u8 = 4;
const MPS: u8 = 64;

#[repr(C)]
#[derive(Default)]
pub struct Control {
    phase: u8,
    address: u8,
    pending_address: u8,
    offset: u8,
    limit: u8,
}

#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_reset(ep: &mut Control) {
    *ep = Control::default();
}

/// USB setup fields are decoded from little-endian PMA words by the caller.
/// Each new SETUP supersedes the previous transfer, including a pending address.
#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_setup(
    ep: &mut Control,
    kind_request: u16,
    value: u16,
    index: u16,
    length: u16,
) {
    ep.pending_address = 0;
    ep.offset = 0;
    ep.limit = 0;
    ep.phase = match (kind_request, value, index, length) {
        (0x0680, 0x0200, 0, 1..) => {
            ep.limit = length.min(DIAGNOSTIC_CONFIG.len() as u16) as u8;
            CONFIG_IN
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
        CONFIG_IN => ep.limit.saturating_sub(ep.offset).min(MPS).into(),
        ADDRESS_STATUS_IN => 0,
        STALL => -2,
        _ => -1,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_tx_byte(ep: &Control, packet_offset: u8) -> i16 {
    if ep.phase != CONFIG_IN || i16::from(packet_offset) >= mw_ep0_tx_len(ep) {
        return -1;
    }
    DIAGNOSTIC_CONFIG
        .get(usize::from(ep.offset) + usize::from(packet_offset))
        .map_or(-1, |&b| i16::from(b))
}

/// Call only for a confirmed IN packet from the current transfer.
/// A nonnegative return asks the controller to apply the acknowledged address.
#[unsafe(no_mangle)]
pub extern "C" fn mw_ep0_in_complete(ep: &mut Control) -> i16 {
    match ep.phase {
        ADDRESS_STATUS_IN => {
            ep.address = ep.pending_address;
            ep.phase = IDLE;
            return ep.address.into();
        }
        CONFIG_IN => {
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
            while ep.phase == CONFIG_IN {
                let n = mw_ep0_tx_len(&ep) as u8;
                assert!(n > 0 && n <= MPS);
                for i in 0..n {
                    let byte = mw_ep0_tx_byte(&ep, i);
                    assert_eq!(byte, DIAGNOSTIC_CONFIG[offset + usize::from(i)].into());
                    assert_eq!(byte, mw_ep0_tx_byte(&ep, i));
                }
                assert_eq!(mw_ep0_tx_byte(&ep, n), -1);
                offset += usize::from(n);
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
            assert_eq!(mw_ep0_tx_len(&ep), -1);
            assert_eq!(mw_ep0_in_complete(&mut ep), -1);
        }
        mw_ep0_setup(&mut ep, 0x0500, 42, 0, 0);
        mw_ep0_setup(&mut ep, 0x0500, 128, 0, 0);
        assert_eq!(mw_ep0_tx_len(&ep), -2);
        assert_eq!(mw_ep0_in_complete(&mut ep), -1);
        assert_eq!(ep.address, 0);
        mw_ep0_setup(&mut ep, 0x0500, 42, 0, 0);
        assert_eq!(mw_ep0_tx_len(&ep), 0);
        assert_eq!(mw_ep0_in_complete(&mut ep), 42);
        mw_ep0_reset(&mut ep);
        assert_eq!(ep.address, 0);
    }
}
