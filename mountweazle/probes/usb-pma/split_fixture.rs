// SPDX-License-Identifier: MIT
//! Emulator ABI only. No physical addresses or interrupt vector installation.
//! Each emulator instance starts with fresh, disjoint, aligned storage.
#[cfg(not(split_scheduled))]
use super::split_loop::poll;
use super::{
    ControllerLog,
    foreground::{Bank, Snapshot},
    split_banks::{Image, plan},
    split_loop::{Batch, Event, Observation, Submit},
};
#[cfg(not(split_scheduled))]
use mountweazle_core::split_usb::SPLIT_PMA_BYTES;
#[cfg(split_scheduled)]
#[path = "split_binding.rs"]
pub mod binding;

use core::mem::MaybeUninit;
use mountweazle_core::{
    bulk_io::Channel,
    completion::Ticket,
    composite::{Drained, Idle, Reply},
    foreground::{Rx, Stopped, Tx},
    native_usb::{BOT_IN, BOT_OUT},
    scsi::Sense,
    split_usb::{
        Attachment, DIAGNOSTIC_IN, DIAGNOSTIC_OUT, DIAGNOSTICS, DiagnosticIdle, FLOPPY, Split,
    },
    transport::Transport,
};

#[cfg(split_store)]
#[path = "split_store.rs"]
mod store;

const CTR_TX : u16 = 0x0080;
const CTR_RX : u16 = 0x8000;
const DTOG_TX: u16 = 0x0040;
const DTOG_RX: u16 = 0x4000;

/// Frozen endpoint registers before and after clearing one CTR. The
/// caller serializes capture, poll and rearm. Both zero denotes no IRQ.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Capture {
    pending: u16,
    stopped: u16,
}

#[repr(C)]
#[derive(Default)]
struct Interrupts {
    flags            : u32,
    floppy           : Capture,
    diagnostic       : Capture,
    receive          : Capture,
    transmit         : Capture,
    // Write plans are valid only when the whole turn succeeds.
    floppy_second    : u16,
    diagnostic_second: u16,
    rx_plan          : u16,
    tx_plan          : u16,
}

const RESET_FLOPPY    : u32 = 64;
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
    fn observe(
        &self,
        capture: Capture,
        stale  : bool,
        clear  : u8,
    ) -> Result<Option<Observation<TX>>, ()> {
        if clear == 0 && capture.pending == 0 && capture.stopped == 0 {
            return Ok(None);
        }

        let     endpoint = u16::from(TX & ADDRESS_MASK);
        let mut input    = TX_NAK | endpoint;
        let mut output   = RX_NAK | (endpoint + 1);

        let event = if clear != 0 {
            if capture.pending != 0 || capture.stopped != 0 || self.active.is_some() || stale {
                return Err(());
            }

            Event::Clear(clear)
        } else if let Some(active) = self.active {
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

    fn apply(&mut self, plan: Option<Submit<TX>>, second: &mut u16) -> u16 {
        let Some(plan) = plan else { return 0 };
        self.previous = self.active.take();

        match plan {
            Submit::Input(ticket, register) => {
                self.active = Some(ticket);
                register
            }

            Submit::Output(register) => register,

            Submit::Halt(first, other) => {
                *second = other;
                first
            }
        }
    }
}

#[derive(Default)]
struct Ports {
    registers_armed: bool,
    floppy         : Pending<BOT_IN>,
    diagnostic     : Pending<DIAGNOSTIC_IN>,
    rx             : Option<Rx>,
    tx             : Option<Tx>,
}

// The emulator supplies exclusive, zeroed integer arrays, disjoint from
// the log, fixture and stacks. Freeze content before the first USB turn.
#[cfg(not(split_scheduled))]
#[repr(C)]
pub(super) struct Buffers {
    #[cfg(split_store)]
    storage: store::Memory,
    #[cfg(split_diag)]
    stage: super::split_loop::scratch::Stage,
    #[cfg(split_ram)]
    scratch: [super::split_loop::scratch::Overlay; 2],
    sectors: [super::split_loop::Sector; 2],
    memory : MaybeUninit<super::Workspace>,
}

// Retain one frame outside the recurrent thread stack. The layout probe
// charges its full size to static SRAM. It never aliases a USB bank.
pub struct Fixture {
    #[cfg(split_store)]
    store  : store::Owner,
    monitor: memory::Monitor,
    runtime: Runtime,
    frame  : Interrupts,
}

struct Runtime {
    #[cfg(mw_private_sram)]
    serial: Option<[u8; 50]>,
    #[cfg(split_scheduled)]
    backend: &'static mut dyn binding::Backend,
    #[cfg(split_diag)]
    stage  : &'static mut super::split_loop::scratch::Stage,
    link   : registers::ep0::Link,
    notify : Option<Ticket<{ mountweazle_core::native_usb::CDC_NOTIFY }>>,
    ep0    : registers::ep0::Phase,
    control: control::Control,
    #[cfg(split_ram)]
    scratch   : &'static mut [super::split_loop::scratch::Overlay; 2],
    sectors   : &'static mut [super::split_loop::Sector; 2],
    volume    : super::Volume<'static>,
    senses    : [Sense; 3],
    owner     : Split,
    attachment: Attachment,
    ports     : Ports,
    #[cfg(not(split_scheduled))]
    clock  : u64,
    stopped: bool,
}

/// Return from startup before entering the recurrent foreground loop.
/// The harness only passes a live Fixture and ControllerLog after success.
#[cfg(not(split_scheduled))]
#[unsafe(no_mangle)]
extern "C" fn mw_split_init(
    state: &mut MaybeUninit<Fixture>,
    log  : &mut MaybeUninit<ControllerLog>,
    #[cfg(not(split_store))] profile: u32,
    #[cfg(split_store)] pages: &'static mut store::Pages,
    buffers: &'static mut Buffers,
) -> u32 {
    memory::guards();

    #[cfg(split_ram)]
    if profile != 0 {
        return 0;
    }

    if !start_log(log, 1) {
        return 0;
    }

    #[cfg(split_store)]
    let Some((storage, attachment)) = store::Owner::boot(pages, &mut buffers.storage) else {
        return 0;
    };
    #[cfg(not(split_store))]
    let Some(attachment) = attachment_for(profile) else {
        return 0;
    };

    let memory     = buffers.memory.write(super::Workspace::empty());
    let Ok(volume) = super::Volume::new(b"synthetic", b"", memory) else {
        return 0;
    };
    start_ports(
        state,
        #[cfg(split_store)]
        storage,
        attachment,
        #[cfg(split_ram)]
        &mut buffers.scratch,
        #[cfg(split_diag)]
        &mut buffers.stage,
        &mut buffers.sectors,
        volume,
    )
}

// Keep startup phases out of one oversized stack frame under Thumb LTO.
#[cfg(not(split_scheduled))]
#[inline(never)]
fn start_log(log: &mut MaybeUninit<ControllerLog>, boot_id: u32) -> bool {
    #[cfg(split_store)]
    let timeout = store::TIMEOUT;
    #[cfg(not(split_store))]
    let timeout = core::num::NonZeroU32::MIN;

    let Ok(pools) = mountweazle_core::journal_pools::JournalPools::new(timeout, 1) else {
        return false;
    };
    log.write(ControllerLog::new(boot_id, pools));
    true
}

#[cfg(not(any(split_store, split_scheduled)))]
#[inline(never)]
fn attachment_for(profile: u32) -> Option<Attachment> {
    let config: &[u8] = if profile == 0 {
        b"[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n[drive_b]\nphysical_unit=1\ninstance_id=b\nprofile=test\n"
    } else if profile == 1 {
        b"[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n[drive_b]\nphysical_unit=1\ninstance_id=b\nprofile=test\n[usb]\nfloppy_subclass=UFI\n"
    } else if profile == 2 {
        // Corrupt synthetic settings exercise the real validation failure path.
        b"[system]\nschema_version=invalid\n"
    } else {
        return None;
    };

    let Ok(settings) = mountweazle_core::settings::validate(config, &[Some(8..=20), Some(8..=20)])
    else {
        return Attachment::cdc_only(SPLIT_PMA_BYTES).ok();
    };
    Attachment::plan(
        &settings,
        [None; 2],
        [1; 16],
        [2; 16],
        false,
        SPLIT_PMA_BYTES,
    )
    .or_else(|_| Attachment::cdc_only(SPLIT_PMA_BYTES))
    .ok()
}

#[inline(never)]
fn start_ports(
    state: &mut MaybeUninit<Fixture>,
    #[cfg(split_store)] storage: store::Owner,
    attachment: Attachment,
    #[cfg(split_ram)] scratch: &'static mut [super::split_loop::scratch::Overlay; 2],
    #[cfg(split_diag)] stage: &'static mut super::split_loop::scratch::Stage,
    sectors: &'static mut [super::split_loop::Sector; 2],
    volume : super::Volume<'static>,
    #[cfg(split_scheduled)] backend: &'static mut dyn binding::Backend,
) -> u32 {
    let mut owner = Split::default();

    if !owner.configure(&attachment) {
        return 0;
    }

    state.write(Fixture {
        #[cfg(split_store)]
        store: storage,
        monitor: memory::Monitor::default(),
        frame  : Interrupts::default(),
        runtime: Runtime {
            #[cfg(mw_private_sram)]
            serial: None,
            #[cfg(split_scheduled)]
            backend,
            link   : registers::ep0::Link::Configured,
            notify : None,
            ep0    : registers::ep0::Phase::default(),
            control: control::Control::default(),
            #[cfg(split_ram)]
            scratch,
            #[cfg(split_diag)]
            stage,
            sectors,
            volume,
            senses: [Sense::default(); 3],
            owner,
            attachment,
            ports: Ports::default(),
            #[cfg(not(split_scheduled))]
            clock: 0,
            stopped: false,
        },
    });
    1
}

/// The synthetic IRQ source supplies one stopped notification per ready
/// channel and independent CDC snapshots. A bus reset wins over queued ACKs.
#[cfg(not(split_scheduled))]
#[unsafe(no_mangle)]
extern "C" fn mw_measure_split(
    state     : &mut Fixture,
    log       : &mut ControllerLog,
    words     : &mut Image,
    interrupts: &mut Interrupts,
) -> u32 {
    dispatch(&mut state.runtime, log, words, interrupts)
}

#[inline(never)]
fn dispatch(
    state     : &mut Runtime,
    log       : &mut ControllerLog,
    words     : &mut Image,
    interrupts: &mut Interrupts,
) -> u32 {
    interrupts.floppy_second     = 0;
    interrupts.diagnostic_second = 0;
    interrupts.rx_plan           = 0;
    interrupts.tx_plan           = 0;
    let flags =  interrupts.flags;
    let owner = &mut state.owner;
    let ports = &mut state.ports;
    let idle  =  DiagnosticIdle {
        input  : true,
        output : true,
        storage: true,
    };

    let primary = Idle {
        ep0       : true,
        bulk_out  : true,
        bulk_in   : true,
        storage   : true,
        cdc_out   : true,
        cdc_in    : true,
        cdc_notify: true,
    };

    if flags & RESET_BUS != 0 {
        state.control.cancel();
        state.notify = None;
        state.link   = registers::ep0::Link::Configured;
        state.ep0    = registers::ep0::Phase::default();

        #[cfg(split_scheduled)]
        if !state.backend.cancel() {
            state.stopped = true;
            return 0;
        }

        owner.bus_reset();
        *ports = Ports::default();
        let Some(Drained::Unconfigured) = owner.drain_primary(primary, idle) else {
            state.stopped = true;
            return 0;
        };
        log.record_drain(&Drained::Unconfigured);

        // Both storage transports are drained. Repair before accepting any CBW.
        #[cfg(split_diag)]
        if state.volume.repair_generated_fat() {
            log.emit(mountweazle_core::events::Kind::DiagnosticRestored);
        }

        state.stopped = !owner.configure(&state.attachment);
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

        if !clear_reset::<DIAGNOSTIC_IN, DIAGNOSTIC_OUT>(owner.diagnostic_io(), words) {
            return 0;
        }

        ports.diagnostic = Pending::default();
    }

    let floppy = if flags & RESET_FLOPPY != 0 {
        if      resetting
            ||  owner.setup([0x21, 0xff, 0, 0, FLOPPY, 0, 0, 0]) != Reply::CancelStorage
            ||  owner.drain_primary(primary, idle)               != Some(Drained::AckClassReset)
            || !clear_reset::<BOT_IN, BOT_OUT>(owner.floppy_io(), words)
        {
            return 0;
        }

        ports.floppy = Pending::default();
        None
    } else {
        let Ok(floppy) = ports.floppy.observe(
            interrupts.floppy,
            flags & STALE_ACK != 0,
            (flags >> 8) as u8,
        ) else {
            return 0;
        };

        floppy
    };

    let diagnostic = if resetting {
        None
    } else {
        let Ok(event) = ports
            .diagnostic
            .observe(interrupts.diagnostic, false, (flags >> 16) as u8)
        else {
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
    #[cfg(split_scheduled)]
    let Ok(plans) = state.backend.poll(
        owner,
        log,
        words,
        batch,
        state.sectors,
        &mut super::split_loop::Source {
            senses    : &mut state.senses,
            attachment: &state.attachment,
            volume    : &mut state.volume,
        },
    ) else {
        return 0;
    };

    // A deferred next sector consumes the ACK with no replacement plan.
    // An unrelated turn with no observation must keep the live ticket.
    #[cfg(split_scheduled)]
    if interrupts.floppy.pending & CTR_TX != 0 && plans.floppy.is_none() {
        ports.floppy.previous = ports.floppy.active.take();
    }

    #[cfg(not(split_scheduled))]
    let Ok(plans) = poll(
        owner,
        log,
        state.clock,
        words,
        batch,
        state.sectors,
        &mut super::split_loop::Source {
            #[cfg(split_ram)]
            scratch: state.scratch,
            senses    : &mut state.senses,
            attachment: &state.attachment,
            #[cfg(split_diag)]
            stage: state.stage,
            volume: &mut state.volume,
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
    u32::from(
        ports
            .floppy
            .apply(plans.floppy, &mut interrupts.floppy_second),
    ) | (u32::from(
        ports
            .diagnostic
            .apply(plans.diagnostic, &mut interrupts.diagnostic_second),
    ) << 16)
}

// Model two separate EP0 requests after the addressed class reset drains.
// Both banks start halted in DATA1. Only a verified DATA0 NAK may advance.
fn clear_reset<const TX: u8, const RX: u8>(
    io   : Option<(&mut Channel<TX, RX>, &mut Transport)>,
    words: &Image,
) -> bool {
    let Some((channel, transport)) = io else {
        return false;
    };

    for (address, nak, mask) in [(TX, TX_NAK, 0x70), (RX, RX_NAK, 0x7000)] {
        let stopped    = nak | u16::from(address & ADDRESS_MASK);
        let halted     = stopped ^ mask;
        let Ok(ticket) = channel.begin_clear(transport, [2, 1, 0, 0, address, 0, 0, 0]) else {
            return false;
        };
        let Ok(write)  = plan(words, halted, address, CLEAR_DATA0) else {
            return false;
        };
        let observed   = halted ^ (write & 0x7070);

        if channel
            .finish_clear(transport, ticket, observed == stopped, true)
            .is_err()
        {
            return false;
        }
    }

    true
}

#[path = "split_registers.rs"]
mod registers;

#[path = "split_memory.rs"]
mod memory;

#[path = "split_control.rs"]
mod control;
