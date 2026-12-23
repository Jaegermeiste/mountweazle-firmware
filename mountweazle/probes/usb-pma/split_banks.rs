// SPDX-License-Identifier: MIT
//! Split PMA bridge for stopped banks. Serialize the entire turn against reset.
//! The caller owns the live attachment and register snapshot, applies a returned
//! plan once, and drains on error. Staging is never an acknowledgement.
use mountweazle_core::{
    bulk_io::{Channel, PACKET},
    completion::Ticket,
    foreground::Error,
    split_usb::SPLIT_PMA_BYTES,
    transport::Transport,
};

    const LOGICAL_BYTES: u32 = SPLIT_PMA_BYTES as u32;
    const ARM          : u32 = 3;
pub type  Image              = [u32; SPLIT_PMA_BYTES / 2];

/// Even a CDC-only turn must reject an aliased storage descriptor.
#[cfg(split_probe)]
pub fn valid(words: &Image) -> bool {
    unsafe extern "C" {
        fn mw_split_layout(words: *const u32, bytes: u32) -> bool;
    }
    // SAFETY: synchronous reads from a complete stopped table.
    unsafe { mw_split_layout(words.as_ptr(), LOGICAL_BYTES) }
}

unsafe extern "C" {
    fn mw_split_plan(words: *const u32, bytes: u32, register: u16, address: u8, action: u32)
    -> u16;
    fn mw_split_stage_in(
        words  : *mut u32,
        bytes  : u32,
        address: u8,
        data   : *const u8,
        length : u32,
    ) -> bool;
    fn mw_split_read_out(
        words   : *const u32,
        bytes   : u32,
        address : u8,
        data    : *mut u8,
        capacity: u32,
        length  : *mut u32,
    ) -> bool;
}

pub fn plan(words: &Image, register: u16, address: u8, action: u32) -> Result<u16, Error> {
    // SAFETY: fixed full logical extent, synchronous reads of the table only.
    let write = unsafe { mw_split_plan(words.as_ptr(), LOGICAL_BYTES, register, address, action) };

    if write == 0 {
        return Err(Error::Bank);
    }

    Ok(write)
}

pub fn stage<const TX: u8, const RX: u8>(
    words   : &mut Image,
    register: u16,
    channel : &Channel<TX, RX>,
    ticket  : Ticket<TX>,
) -> Result<u16, Error> {
    let data  = channel.transmit(ticket).ok_or(Error::Stale)?;
    let write = plan(words, register, TX, ARM)?;

    // SAFETY: exclusive backing and disjoint live packet, bounded by the channel.
    if !unsafe {
        mw_split_stage_in(
            words.as_mut_ptr(),
            LOGICAL_BYTES,
            TX,
            data.as_ptr(),
            data.len() as u32,
        )
    } {
        return Err(Error::Bank);
    }

    Ok(write)
}

/// Consume one captured OUT, after CTR consumption. Validate NAK using the
/// register planner but discard its plan. Only the transport can permit rearm.
pub fn receive<const TX: u8, const RX: u8>(
    words    : &Image,
    register : u16,
    channel  : &mut Channel<TX, RX>,
    transport: &Transport,
) -> Result<([u8; PACKET], usize), Error> {
    plan(words, register, RX, ARM)?;
    let mut data   = [0; PACKET];
    let mut length = 0;

    // SAFETY: full image, disjoint writable count and one packet, no retained pointers.
    if !unsafe {
        mw_split_read_out(
            words.as_ptr(),
            LOGICAL_BYTES,
            RX,
            data.as_mut_ptr(),
            PACKET as u32,
            &mut length,
        )
    } {
        return Err(Error::Bank);
    }

    let packet = data.get(..length as usize).ok_or(Error::Bank)?;
    let ticket = channel
                     .queue_out(transport, packet)
                     .map_err(|_| Error::Stale)?;
    channel.take_out(ticket, true).map_err(|_| Error::Stale)
}
