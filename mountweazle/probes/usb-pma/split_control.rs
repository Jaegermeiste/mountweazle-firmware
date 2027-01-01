// SPDX-License-Identifier: MIT
//! Storage requests after EP0 has frozen a SETUP packet. The serialized
//! EP0 owner keeps the returned clear ID until the status IN completes.
use super::super::split_banks::{Image, stage};
use super::registers::Registers;
use super::{
    ADDRESS_MASK, BOT_IN, BOT_OUT, CLEAR_DATA0, Channel, DIAGNOSTIC_IN, DIAGNOSTIC_OUT,
    DIAGNOSTICS, DiagnosticIdle, Drained, FLOPPY, Fixture, Idle, Pending, Reply, Transport, memory,
    plan,
};
use mountweazle_core::{bulk_io::ClearTicket, transport::Phase};

// Returned to the control owner. IGNORE consumes only a stale callback.
// MAX_LUN encodes one reply byte. Clear IDs occupy a disjoint range.
pub(super) const STOP               : u32 = 0;
pub(super) const STALL              : u32 = 1;
pub(super) const ACK                : u32 = 2;
pub(super) const PASS               : u32 = 3;
pub(super) const MAX_LUN            : u32 = 0x100;
           const IGNORE             : u32 = 4;
pub(super) const FIRST_CLEAR        : u32 = 0x10000;

           const ENDPOINT_OUT       : u8  = 0x02;
           const CLEAR_FEATURE      : u8  = 1;
           const CLASS_INTERFACE_OUT: u8  = 0x21;
           const CLASS_INTERFACE_IN : u8  = 0xa1;

enum Target {
    Floppy(ClearTicket<BOT_IN>),
    Diagnostics(ClearTicket<DIAGNOSTIC_IN>),
}

#[derive(Default)]
pub(super) struct Control {
    generation: u32,
    pending   : Option<(u8, Target)>,
}

impl Control {
    pub(super) fn cancel(&mut self) {
        self.pending = None;
    }
}

// Only the synchronous synthetic backend is idle at every call boundary.
// Retire both banks before discarding any software tickets.
// Never infer hardware idleness just from the Rust reset request.
fn stopped(reg: &Registers, words: &Image, input: u8, output: u8) -> bool {
    super::super::split_banks::valid(words)
        && [input, output].into_iter().all(|address| {
            reg.quiesce(address) && plan(words, reg.endpoint(address), address, CLEAR_DATA0).is_ok()
        })
        && reg.healthy()
}

// SAFETY contract for both entries is identical to mw_split_turn. The
// caller owns EP0, forwards each new SETUP before any corresponding status
// and drains older status IRQs before replacing the fixture. No hardware
// vector is installed. Pass unrelated requests on to their own handlers.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn mw_split_setup(
    fixture: &mut Fixture,
    words  : &Image,
    usbd   : *mut u32,
    setup  : &[u8; 8],
) -> u32 {
    memory::guards();
    let state = &mut fixture.runtime;
    state.control.cancel();

    if state.stopped || !state.ports.registers_armed || usbd.is_null() {
        state.stopped = true;
        return STOP;
    }

    let reg = Registers(usbd);
    state.stopped = true;

    if !reg.healthy() {
        return STOP;
    }

    let recipient =  setup[4];
    let storage   =  matches!(recipient, FLOPPY | DIAGNOSTICS);
    let clear     =  matches!(
        *setup,
        [
            ENDPOINT_OUT,
            CLEAR_FEATURE,
            0,
            0,
            BOT_IN | BOT_OUT | DIAGNOSTIC_IN | DIAGNOSTIC_OUT,
            0,
            0,
            0
        ]
    );
    let class     =  storage && matches!(setup[0], CLASS_INTERFACE_OUT | CLASS_INTERFACE_IN);
    let owner     = &mut state.owner;

    // Supersede old tickets even when the new request belongs to another
    // handler. Avoid consuming unrelated CDC requests twice.
    if !class && !clear {
        owner.supersede_setup();
        state.stopped = false;
        return PASS;
    }

    let result = match owner.setup(*setup) {
        Reply::MaxLun(limit) => MAX_LUN | u32::from(limit),

        Reply::CancelStorage => {
            let done = if recipient == FLOPPY {
                #[cfg(split_scheduled)]
                if !state.backend.cancel() {
                    return STOP;
                }

                if !stopped(&reg, words, BOT_IN, BOT_OUT) {
                    return STOP;
                }

                state.ports.floppy = Pending::default();
                owner.drain_primary(
                    Idle {
                        bulk_in : true,
                        bulk_out: true,
                        storage : true,
                        ..Idle::default()
                    },
                    DiagnosticIdle::default(),
                )
            } else {
                if !stopped(&reg, words, DIAGNOSTIC_IN, DIAGNOSTIC_OUT) {
                    return STOP;
                }

                state.ports.diagnostic = Pending::default();
                owner.drain_diagnostics(DiagnosticIdle {
                    input  : true,
                    output : true,
                    storage: true,
                })
            };

            if done != Some(Drained::AckClassReset) {
                return STOP;
            }

            ACK
        }

        Reply::Unhandled if clear => {
            let ticket = match recipient {
                BOT_IN | BOT_OUT => owner
                    .floppy_io()
                    .and_then(|(io, bot)| io.begin_clear(bot, *setup).ok())
                    .map(Target::Floppy),

                _ => owner
                    .diagnostic_io()
                    .and_then(|(io, bot)| io.begin_clear(bot, *setup).ok())
                    .map(Target::Diagnostics),
            };

            let Some(ticket) = ticket else {
                state.stopped = false;
                return STALL;
            };
            let Some(next) = state.control.generation.max(FIRST_CLEAR - 1).checked_add(1) else {
                return STOP;
            };

            if !reg.clear(words, recipient) {
                return STOP;
            }

            state.control.generation = next;
            state.control.pending    = Some((recipient, ticket));
            next
        }

        _ => STALL,
    };

    state.stopped = !reg.healthy();
    if state.stopped { STOP } else { result }
}

fn finish<const TX: u8, const RX: u8>(
    io     : Option<(&mut Channel<TX, RX>, &mut Transport)>,
    pending: &mut Pending<TX>,
    ticket : ClearTicket<TX>,
    reg    : &Registers,
    words  : &mut Image,
) -> bool {
    let Some((channel, transport)) = io else {
        return false;
    };

    if channel.finish_clear(transport, ticket, true, true).is_err() {
        return false;
    }

    match transport.phase() {
        Phase::ClearOutAfterReset => true,
        Phase::AwaitCommand       => channel.may_arm_out(transport) && reg.arm_receive(words, RX),

        Phase::StatusReady => {
            if !reg.pair_stopped(u16::from(TX & ADDRESS_MASK), u16::from(RX)) {
                return false;
            }

            let Ok(id)    = channel.queue_in(transport, &[]) else {
                return false;
            };
            let Ok(write) = stage(words, reg.endpoint(TX), channel, id) else {
                return false;
            };
            pending.active = Some(id);
            reg.publish(words, write)
        }

        _ => false,
    }
}

// A stale status callback cannot consume or acknowledge the next transfer.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn mw_split_status(
    fixture   : &mut Fixture,
    words     : &mut Image,
    usbd      : *mut u32,
    generation: u32,
) -> u32 {
    memory::guards();
    let state = &mut fixture.runtime;

    if state.stopped || usbd.is_null() {
        state.stopped = true;
        return STOP;
    }

    if generation != state.control.generation {
        return IGNORE;
    }

    let Some((address, target)) = state.control.pending.take() else {
        return IGNORE;
    };
    let reg                     = Registers(usbd);
    state.stopped = true;

    if !reg.healthy() || !reg.data0(address) {
        return STOP;
    }

    let ok = match target {
        Target::Floppy(ticket) => finish(
            state.owner.floppy_io(),
            &mut state.ports.floppy,
            ticket,
            &reg,
            words,
        ),

        Target::Diagnostics(ticket) => finish(
            state.owner.diagnostic_io(),
            &mut state.ports.diagnostic,
            ticket,
            &reg,
            words,
        ),
    };

    state.stopped = !ok || !reg.healthy();
    if state.stopped { STOP } else { ACK }
}
