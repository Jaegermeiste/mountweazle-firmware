// SPDX-License-Identifier: MIT
//! EP0 class routing (USB 2.0 §9.3) and MSC Bulk-Only rev 1.0 §3.

// bmRequestType combines direction, class type and interface recipient.
// Only direction may vary when deciding who owns the setup packet.
           const DIRECTION_IN       : u8 = 0x80;
pub(crate) const CLASS_INTERFACE_OUT: u8 = 0x21;
pub(crate) const CLASS_INTERFACE_IN : u8 = CLASS_INTERFACE_OUT | DIRECTION_IN;

pub(crate) fn is_class_interface(request_type: u8) -> bool {
    request_type & !DIRECTION_IN == CLASS_INTERFACE_OUT
}

// MSC bRequest codes.
const GET_MAX_LUN    : u8 = 0xfe;
const BULK_ONLY_RESET: u8 = 0xff;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Another interface, recipient or class owns this setup packet.
    Unhandled,
    Stall,
    ReplyMaxLun(u8),
    /// Cancel pending bulk work before acknowledging the control transfer.
    Reset,
}

/// Called for a configured BOT interface. The endpoint-zero adapter handles
/// bus state and standard requests separately. Fields on the wire are LE.
pub fn dispatch(setup: [u8; 8], interface: u8, max_lun: u8) -> Action {
    let [
        kind,
        request,
        value_lo,
        value_hi,
        index_lo,
        index_hi,
        len_lo,
        len_hi,
    ] = setup;

    if !is_class_interface(kind) || index_lo != interface {
        return Action::Unhandled;
    }

    if [value_lo, value_hi, index_hi, len_hi] != [0; 4] {
        return Action::Stall;
    }

    match (kind, request, len_lo) {
        (CLASS_INTERFACE_IN, GET_MAX_LUN, 1) if max_lun <= crate::bot::MAX_LUN => {
            Action::ReplyMaxLun(max_lun)
        }

        (CLASS_INTERFACE_OUT, BULK_ONLY_RESET, 0) => Action::Reset,
        _                                         => Action::Stall,
    }
}
