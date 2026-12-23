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
    native_usb::{BOT_IN, CDC_IN, CDC_OUT},
    settings::validate,
    split_usb::{
        Attachment, DIAGNOSTIC_IN, DIAGNOSTIC_OUT, DIAGNOSTICS, DiagnosticIdle, SPLIT_PMA_BYTES,
        Split,
    },
};

const FLOPPY_READY    : u32 =  1;
const DIAGNOSTIC_READY: u32 =  2;
const RESET_DIAGNOSTIC: u32 =  4;
const RESET_BUS       : u32 =  8;
const STALE_ACK       : u32 = 16;
const HOLD_CONSOLE    : u32 = 32;
const CLEAR_DATA0     : u32 =  2;
const TX_NAK          : u16 =   0x20;
const RX_NAK          : u16 = 0x2000;
const ADDRESS_MASK    : u8  = 15;

#[derive(Default)]
struct Pending<const TX: u8> {
    active  : Option<Ticket<TX>>,
    previous: Option<Ticket<TX>>,
}

impl<const TX: u8> Pending<TX> {
    fn observe(&self, ready: bool, stale: bool) -> Option<Observation<TX>> {
        let endpoint = u16::from(TX & ADDRESS_MASK);
        let ticket   = if stale { self.previous } else { self.active };
        ready.then_some(Observation {
            input : TX_NAK | endpoint,
            output: RX_NAK | (endpoint + 1),
            event : ticket.map_or(Event::Command, Event::Ack),
        })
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
    buffers   : &'static mut Buffers,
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

    if !freeze_boot_sectors(buffers, &attachment) {
        return 0;
    }

    start_ports(state, attachment, buffers)
}

#[inline(never)]
fn freeze_boot_sectors(buffers: &mut Buffers, attachment: &Attachment) -> bool {
    use mountweazle_core::{diagnostic_disk::START, scsi::Medium};
    let Some(layout) = attachment.layout() else {
        return false;
    };
    let memory       = buffers.memory.write(super::Workspace::empty());
    let Ok(volume)   = super::Volume::new(b"synthetic", b"", memory) else {
        return false;
    };
    Medium::Synthetic1440
        .synthetic_sector(0, &mut buffers.sectors[0].data)
        .is_ok()
        && layout
            .read(&volume, START, &mut buffers.sectors[1].data)
            .is_ok()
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
        b"[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n"
    } else {
        b"[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n[usb]\nfloppy_subclass=UFI\n"
    };

    let Ok(settings) = validate(config, &[Some(8..=20), None]) else {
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
    buffers   : &'static mut Buffers,
) -> u32 {
    let mut owner = Split::default();

    if !owner.configure(&attachment) {
        return 0;
    }

    state.write(Fixture {
        buffers,
        owner,
        attachment,
        ports  : Ports::default(),
        clock  : 0,
        stopped: false,
    });
    1
}

/// The synthetic IRQ source supplies one stopped notification per ready
/// channel and retires CDC every turn. A bus reset wins over queued ACKs.
#[unsafe(no_mangle)]
extern "C" fn mw_measure_split(
    state: &mut Fixture,
    log  : &mut ControllerLog,
    words: &mut Image,
    flags: u32,
) -> u32 {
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

    let console_ready = flags & HOLD_CONSOLE == 0;
    let batch         = Batch {
        floppy    : ports
            .floppy
            .observe(flags & FLOPPY_READY != 0, flags & STALE_ACK != 0),
        diagnostic: ports
            .diagnostic
            .observe(!resetting && flags & DIAGNOSTIC_READY != 0, false),
        console   : Snapshot {
            rx: console_ready.then_some(Bank {
                register: RX_NAK | u16::from(CDC_OUT),
                state   : ports.rx.map_or(Stopped::Idle, Stopped::Complete),
            }),
            tx: console_ready.then_some(Bank {
                register: TX_NAK | u16::from(CDC_IN & ADDRESS_MASK),
                state   : ports.tx.map_or(Stopped::Idle, Stopped::Complete),
            }),
        },
    };
    state.clock += 1;
    let Ok(plans) = poll(
        owner,
        log,
        state.clock,
        words,
        batch,
        &mut state.buffers.sectors,
    ) else {
        return 0;
    };

    if console_ready {
        ports.rx = plans.console.rx.map(|(ticket, _)| ticket);
        ports.tx = plans.console.tx.map(|(ticket, _)| ticket);
    }

    state.stopped = false;
    u32::from(ports.floppy.apply(plans.floppy))
        | (u32::from(ports.diagnostic.apply(plans.diagnostic)) << 16)
}
