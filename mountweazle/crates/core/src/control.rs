// SPDX-License-Identifier: MIT
//! Class requests on endpoint zero, USB Mass Storage Bulk-Only rev 1.0 §3.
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
    if kind & 0x7f != 0x21 || index_lo != interface {
        return Action::Unhandled;
    }
    if [value_lo, value_hi, index_hi, len_hi] != [0; 4] {
        return Action::Stall;
    }
    match (kind, request, len_lo) {
        (0xa1, 0xfe, 1) if max_lun <= crate::bot::MAX_LUN => Action::ReplyMaxLun(max_lun),
        (0x21, 0xff, 0) => Action::Reset,
        _ => Action::Stall,
    }
}
