// SPDX-License-Identifier: MIT
//! Configured split fixture only. One control pipe serializes CDC and both
//! BOT interfaces. A newer SETUP supersedes even a coalesced TX completion.
use super::super::{CTR_TX, Fixture, Image, Reply, control};
use super::{HALT_RX, HALT_TX, PRESERVE, RX_CAPACITY, RX_COUNT, RX_NAK, Registers, TX_NAK};
use mountweazle_core::composite::CodingTicket;

const CONTROL : u16   =  0x200;
const SETUP   : u16   =  0x800;
const CTR_RX  : u16   = 0x8000;
const TX_WORD : usize = 64 / 2;
const RX_WORD : usize = 128 / 2;
const TX_COUNT: usize = 1;
const IDLE    : u16   = HALT_RX | TX_NAK;
const SEND    : u16   = RX_NAK | HALT_TX;
const STALL   : u16   = 0x1010;

#[derive(Default)]
pub(in super::super) enum Phase {
    #[default]
    Idle,
    DataIn,
    StatusOut,
    StatusIn(u32),
    CodingOut(CodingTicket),
}

fn transmit(words: &mut Image, bytes: &[u8]) {
    for (index, pair) in bytes.chunks(2).enumerate() {
        let value = u16::from_le_bytes([pair[0], pair.get(1).copied().unwrap_or(0)]);
        // SAFETY: validated table, stopped EP0, at most seven bytes.
        unsafe { core::ptr::write_volatile(&mut words[TX_WORD + index], u32::from(value)) };
    }

    // SAFETY: publish the length before arming TX.
    unsafe { core::ptr::write_volatile(&mut words[TX_COUNT], bytes.len() as u32) };
}

fn request(
    fixture: &mut Fixture,
    words  : &mut Image,
    reg    : &Registers,
    setup  : [u8; 8],
) -> Option<Phase> {
    // SAFETY: same exclusive owner and validated aperture as mw_split_turn.
    let result = unsafe { control::mw_split_setup(fixture, words, reg.0, &setup) };

    match result {
        control::STOP                         => None,
        control::ACK | control::FIRST_CLEAR.. => Some(Phase::StatusIn(result)),

        control::MAX_LUN..=0x101 => {
            transmit(words, &[result as u8]);
            Some(Phase::DataIn)
        }

        control::PASS => Some(match fixture.runtime.owner.setup(setup) {
            Reply::Ack => Phase::StatusIn(control::ACK),

            Reply::LineCoding(bytes) => {
                transmit(words, &bytes);
                Phase::DataIn
            }

            Reply::ReceiveCoding(ticket) => Phase::CodingOut(ticket),
            _                            => Phase::Idle,
        }),

        _ => Some(Phase::Idle),
    }
}

pub(super) fn poll(fixture: &mut Fixture, words: &mut Image, reg: &Registers) -> bool {
    let old   = reg.endpoint(0);
    let rx    = old & CTR_RX != 0;
    let setup = old & SETUP != 0;

    if      old & 0x070f   != CONTROL
        ||  old & PRESERVE == 0
        ||  (setup && !rx)
        ||  old & HALT_TX  != TX_NAK
        ||  old & HALT_RX  != RX_NAK
        || !super::super::super::split_banks::valid(words)
        || !reg.healthy()
    {
        return false;
    }

    let mut packet = [0; 8];
    let mut count  = 0;

    if rx {
        // SAFETY: exclusive stopped control bank. Ignore unused upper halves.
        let descriptor = unsafe { core::ptr::read_volatile(&words[RX_COUNT]) } & 0xffff;

        if descriptor & 0xfc00 != RX_CAPACITY {
            return false;
        }

        count = (descriptor & 0x3ff) as usize;

        for (index, pair) in packet.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            // SAFETY: fixed first four logical halfwords in the verified RX bank.
            let value = unsafe { core::ptr::read_volatile(&words[RX_WORD + index]) };
            pair.copy_from_slice(&(value as u16).to_le_bytes());
        }
    }

    let previous = core::mem::take(&mut fixture.runtime.ep0);

    let next = if setup && count == packet.len() {
        let Some(reply) = request(fixture, words, reg, packet) else {
            return false;
        };
        reply
    } else {
        match (previous, old & (SETUP | PRESERVE), count) {
            (Phase::DataIn, CTR_TX, _)    => Phase::StatusOut,
            (Phase::StatusOut, CTR_RX, 0) => return finish(reg, words, old, IDLE),

            (Phase::StatusIn(id), CTR_TX, _) => {
                // SAFETY: only the matched status completion may advance recovery.
                if id != control::ACK
                    && unsafe { control::mw_split_status(fixture, words, reg.0, id) }
                        != control::ACK
                {
                    return false;
                }

                return finish(reg, words, old, IDLE);
            }

            (Phase::CodingOut(ticket), CTR_RX, 7)
                if fixture.runtime.owner.coding_out(ticket, &packet[..7]) == Some(Reply::Ack) =>
            {
                Phase::StatusIn(control::ACK)
            }

            _ => Phase::Idle,
        }
    };

    let target = match next {
        Phase::Idle => {
            fixture.runtime.control.cancel();
            fixture.runtime.owner.supersede_setup();
            STALL
        }

        Phase::DataIn => SEND,

        Phase::StatusIn(_) => {
            transmit(words, &[]);
            SEND
        }

        Phase::StatusOut | Phase::CodingOut(_) => IDLE,
    };

    fixture.runtime.ep0 = next;
    finish(reg, words, old, target)
}

fn finish(reg: &Registers, words: &mut Image, old: u16, target: u16) -> bool {
    if reg.endpoint(0) != old || !reg.healthy() {
        return false;
    }

    let write = CONTROL | (!old & PRESERVE) | ((old ^ target) & (HALT_RX | HALT_TX));
    // SAFETY: restore RX capacity before releasing the sampled CTR bits.
    unsafe {
        core::ptr::write_volatile(&mut words[RX_COUNT], RX_CAPACITY);
        reg.0.write_volatile(u32::from(write));
    }
    reg.healthy()
}
