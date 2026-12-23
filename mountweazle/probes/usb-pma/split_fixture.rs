// SPDX-License-Identifier: MIT
//! Emulator ABI only. No physical addresses or interrupt vector installation.
//! Each emulator instance starts with fresh, disjoint, aligned storage.
use super::{
    ControllerLog, Pools,
    foreground::{Bank, Snapshot},
    split_banks::{Image, plan},
    split_loop::{Batch, Event, Observation, Submit, poll},
};
use core::{mem::MaybeUninit, num::NonZeroU32};
use mountweazle_core::{
    completion::Ticket,
    composite::{Drained, Idle, Reply},
    foreground::{Rx, Stopped, Tx},
    native_usb::BOT_IN,
    scsi::Sense,
    settings::validate,
    split_usb::{
        Attachment, DIAGNOSTIC_IN, DIAGNOSTIC_OUT, DIAGNOSTICS, DiagnosticIdle, SPLIT_PMA_BYTES,
        Split,
    },
};

const CTR_TX : u16 = 0x0080;
const CTR_RX : u16 = 0x8000;
const DTOG_TX: u16 = 0x0040;
const DTOG_RX: u16 = 0x4000;

/// Frozen endpoint registers before and after clearing one CTR. The
/// caller serializes capture, poll and rearm. Both zero denotes no IRQ.
#[repr(C)]
#[derive(Clone, Copy)]
struct Capture {
    pending: u16,
    stopped: u16,
}

#[repr(C)]
struct Interrupts {
    flags     : u32,
    floppy    : Capture,
    diagnostic: Capture,
    receive   : Capture,
    transmit  : Capture,
    // Write plans are valid only when the whole turn succeeds.
    rx_plan   : u16,
    tx_plan   : u16,
}

const RESET_DIAGNOSTIC: u32 =  4;
const RESET_BUS       : u32 =  8;
const STALE_ACK       : u32 = 16;

const CLEAR_DATA0     : u32 = 2;
const TX_NAK          : u16 =   0x20;
const RX_NAK          : u16 = 0x2000;
const ADDRESS_MASK    : u8  = 15;

// A stopped bank without a ticket can only report idle. An absent
// snapshot keeps a live ticket parked, independently in each direction.
fn console_bank<T>(capture: Capture, ticket: Option<T>, flag: u16) -> Result<Option<Bank<T>>, ()> {
    if capture.pending == 0 && capture.stopped == 0 {
        return Ok(None);
    }

    let state = match ticket {
        None if capture.pending == 0                              => Stopped::Idle,
        Some(active) if capture.pending == capture.stopped | flag => Stopped::Complete(active),
        _                                                         => return Err(()),
    };

    // The PMA planner validates endpoint, direction, NAK and both CTRs.
    Ok(Some(Bank {
        register: capture.stopped,
        state,
    }))
}

#[derive(Default)]
struct Pending<const TX: u8> {
    active  : Option<Ticket<TX>>,
    previous: Option<Ticket<TX>>,
}

impl<const TX: u8> Pending<TX> {
    fn observe(&self, capture: Capture, stale: bool) -> Result<Option<Observation<TX>>, ()> {
        if capture.pending == 0 && capture.stopped == 0 {
            return Ok(None);
        }

        let     endpoint = u16::from(TX & ADDRESS_MASK);
        let mut input    = TX_NAK | endpoint;
        let mut output   = RX_NAK | (endpoint + 1);

        let event = if let Some(active) = self.active {
            input |= capture.stopped & DTOG_TX;

            if capture.stopped != input || capture.pending != input | CTR_TX {
                return Err(());
            }

            Event::Ack(if stale {
                self.previous.ok_or(())?
            } else {
                active
            })
        } else {
            output |= capture.stopped & DTOG_RX;

            if stale || capture.stopped != output || capture.pending != output | CTR_RX {
                return Err(());
            }

            Event::Command
        };

        Ok(Some(Observation {
            input,
            output,
            event,
        }))
    }

    fn apply(&mut self, plan: Option<Submit<TX>>) -> u16 {
        let Some(plan) = plan else { return 0 };
        self.previous = self.active.take();

        match plan {
            Submit::Input(ticket, register) => {
                self.active = Some(ticket);
                register
            }

            Submit::Output(register) => register,
        }
    }
}

#[derive(Default)]
struct Ports {
    floppy    : Pending<BOT_IN>,
    diagnostic: Pending<DIAGNOSTIC_IN>,
    rx        : Option<Rx>,
    tx        : Option<Tx>,
}

// The emulator supplies exclusive, zeroed integer arrays, disjoint from
// the log, fixture and stacks. Freeze content before the first USB turn.
#[repr(C)]
pub(super) struct Buffers {
    sectors: [super::split_loop::Sector; 2],
    memory : MaybeUninit<super::Workspace>,
}

pub(super) struct Fixture {
    sectors   : &'static mut [super::split_loop::Sector; 2],
    volume    : super::Volume<'static>,
    senses    : [Sense; 3],
    owner     : Split,
    attachment: Attachment,
    ports     : Ports,
    clock     : u64,
    stopped   : bool,
}

/// Startup is measured separately from the recurrent foreground stack.
/// The harness only passes a live Fixture and ControllerLog after success.
#[unsafe(no_mangle)]
extern "C" fn mw_split_init(
    state  : &mut MaybeUninit<Fixture>,
    log    : &mut MaybeUninit<ControllerLog>,
    ufi    : u32,
    buffers: &'static mut Buffers,
) -> u32 {
    if !start_log(log) {
        return 0;
    }

    let Some(attachment) = attachment_for(ufi) else {
        return 0;
    };

    let memory     = buffers.memory.write(super::Workspace::empty());
    let Ok(volume) = super::Volume::new(b"synthetic", b"", memory) else {
        return 0;
    };
    start_ports(state, attachment, &mut buffers.sectors, volume)
}

// Keep startup phases out of one oversized stack frame under Thumb LTO.
#[inline(never)]
fn start_log(log: &mut MaybeUninit<ControllerLog>) -> bool {
    let Ok(pools) = Pools::new(NonZeroU32::MIN, 1) else {
        return false;
    };
    log.write(ControllerLog::new(1, pools));
    true
}

#[inline(never)]
fn attachment_for(ufi: u32) -> Option<Attachment> {
    let config: &[u8] = if ufi == 0 {
        b"[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n[drive_b]\nphysical_unit=1\ninstance_id=b\nprofile=test\n"
    } else {
        b"[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n[drive_b]\nphysical_unit=1\ninstance_id=b\nprofile=test\n[usb]\nfloppy_subclass=UFI\n"
    };

    let Ok(settings) = validate(config, &[Some(8..=20), Some(8..=20)]) else {
        return None;
    };
    Attachment::plan(
        &settings,
        [None; 2],
        [1; 16],
        [2; 16],
        false,
        SPLIT_PMA_BYTES,
    )
    .ok()
}

#[inline(never)]
fn start_ports(
    state     : &mut MaybeUninit<Fixture>,
    attachment: Attachment,
    sectors   : &'static mut [super::split_loop::Sector; 2],
    volume    : super::Volume<'static>,
) -> u32 {
    let mut owner = Split::default();

    if !owner.configure(&attachment) {
        return 0;
    }

    state.write(Fixture {
        sectors,
        volume,
        senses: [Sense::default(); 3],
        owner,
        attachment,
        ports  : Ports::default(),
        clock  : 0,
        stopped: false,
    });
    1
}

/// The synthetic IRQ source supplies one stopped notification per ready
/// channel and independent CDC snapshots. A bus reset wins over queued ACKs.
#[unsafe(no_mangle)]
extern "C" fn mw_measure_split(
    state     : &mut Fixture,
    log       : &mut ControllerLog,
    words     : &mut Image,
    interrupts: &mut Interrupts,
) -> u32 {
    interrupts.rx_plan = 0;
    interrupts.tx_plan = 0;
    let flags =  interrupts.flags;
    let owner = &mut state.owner;
    let ports = &mut state.ports;
    let idle  =  DiagnosticIdle {
        input  : true,
        output : true,
        storage: true,
    };

    if flags & RESET_BUS != 0 {
        owner.bus_reset();
        let primary = Idle {
            ep0       : true,
            bulk_out  : true,
            bulk_in   : true,
            storage   : true,
            cdc_out   : true,
            cdc_in    : true,
            cdc_notify: true,
        };
        *ports = Ports::default();
        state.stopped =
            owner.drain_primary(primary, idle).is_none() || !owner.configure(&state.attachment);
        return u32::from(!state.stopped);
    }

    if state.stopped {
        return 0;
    }

    state.stopped = true;
    let resetting = flags & RESET_DIAGNOSTIC != 0;

    if resetting {
        if     owner.setup([0x21, 0xff, 0, 0, DIAGNOSTICS, 0, 0, 0]) != Reply::CancelStorage
            || owner.drain_diagnostics(idle)                         != Some(Drained::AckClassReset)
        {
            return 0;
        }

        // Simulate separate CLEAR_FEATURE requests with a terminal EP0
        // ACK after each readback. Both banks start halted with DATA1.
        let Some((channel, transport)) = owner.diagnostic_io() else {
            return 0;
        };

        for (address, halted, nak) in [
            (DIAGNOSTIC_IN,    0x56,   0x26),
            (DIAGNOSTIC_OUT, 0x5007, 0x2007),
        ] {
            let Ok(ticket) = channel.begin_clear(transport, [2, 1, 0, 0, address, 0, 0, 0]) else {
                return 0;
            };
            let Ok(write)  = plan(words, halted, address, CLEAR_DATA0) else {
                return 0;
            };
            let observed   = halted ^ (write & 0x7070);

            if channel
                .finish_clear(transport, ticket, observed == nak, true)
                .is_err()
            {
                return 0;
            }
        }

        ports.diagnostic = Pending::default();
    }

    let Ok(floppy) = ports
        .floppy
        .observe(interrupts.floppy, flags & STALE_ACK != 0)
    else {
        return 0;
    };

    let diagnostic = if resetting {
        None
    } else {
        let Ok(event) = ports.diagnostic.observe(interrupts.diagnostic, false) else {
            return 0;
        };
        event
    };

    let Ok(rx)   = console_bank(interrupts.receive, ports.rx, CTR_RX) else {
        return 0;
    };
    let Ok(tx)   = console_bank(interrupts.transmit, ports.tx, CTR_TX) else {
        return 0;
    };
    let receive  = rx.is_some();
    let transmit = tx.is_some();
    let batch    = Batch {
        floppy,
        diagnostic,
        console: Snapshot { rx, tx },
    };
    state.clock += 1;
    let Ok(plans) = poll(
        owner,
        log,
        state.clock,
        words,
        batch,
        state.sectors,
        &mut super::split_loop::Source {
            senses    : &mut state.senses,
            attachment: &state.attachment,
            volume    : &state.volume,
        },
    ) else {
        return 0;
    };

    if receive {
        ports.rx = plans.console.rx.map(|(ticket, write)| {
                       interrupts.rx_plan = write;
                       ticket
                   });
    }

    if transmit {
        ports.tx = plans.console.tx.map(|(ticket, write)| {
                       interrupts.tx_plan = write;
                       ticket
                   });
    }

    state.stopped = false;
    u32::from(ports.floppy.apply(plans.floppy))
        | (u32::from(ports.diagnostic.apply(plans.diagnostic)) << 16)
}
