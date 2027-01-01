// SPDX-License-Identifier: MIT
//! Serialized foreground adapter for the retained Thumb probe. The platform
//! supplies an already configured split table with all data endpoints at NAK.
//! Only one owner may consume CTR and publish plans. Never mix synthetic
//! captures with this path on the same attachment.
use super::{
    ADDRESS_MASK, BOT_IN, BOT_OUT, Capture, ControllerLog, DIAGNOSTIC_IN, DIAGNOSTIC_OUT, DTOG_RX,
    DTOG_TX, Fixture, Image, Interrupts, RX_NAK, TX_NAK, dispatch,
};
use mountweazle_core::native_usb::{CDC_IN, CDC_OUT};
use mountweazle_core::split_usb::{DIAGNOSTICS, FLOPPY};

const CONSOLE_RX   : u16   = CDC_OUT as u16;
const CONSOLE_TX   : u16   = (CDC_IN & ADDRESS_MASK) as u16;
const FLOPPY_RX    : u16   = BOT_OUT as u16;
const FLOPPY_TX    : u16   = (BOT_IN & ADDRESS_MASK) as u16;
const DIAGNOSTIC_RX: u16   = DIAGNOSTIC_OUT as u16;
const DIAGNOSTIC_TX: u16   = (DIAGNOSTIC_IN & ADDRESS_MASK) as u16;

const ISTR         : usize = 0x44 / size_of::<u32>();
const CTR          : u16   = 0x8000;
const FAULT        : u16   = 0x4400; // RESET or PMA overrun
const PRESERVE     : u16   = 0x8080;
const ARM_TX       : u16   =   0x10;
const ARM_RX       : u16   = 0x1000;
const HALT_TX      : u16   =   0x30;
const HALT_RX      : u16   = 0x3000;
const RX_CAPACITY  : u32   = 0x8400;
const TABLE_STRIDE : usize = 4;
const RX_COUNT     : usize = 3;

unsafe extern "C" {
    fn mw_split_capture(usbd: *mut u32, status: u32) -> u32;
}

pub(super) struct Registers(pub(super) *mut u32);

impl Registers {
    pub(super) fn endpoint(&self, address: u8) -> u16 {
        self.read(usize::from(address & ADDRESS_MASK))
    }

    pub(super) fn data0(&self, address: u8) -> bool {
        let nak = if address & 0x80 != 0 { TX_NAK } else { RX_NAK };
        self.endpoint(address) == nak | u16::from(address & ADDRESS_MASK)
    }

    pub(super) fn clear(&self, words: &Image, address: u8) -> bool {
        let Ok(write) = super::plan(words, self.endpoint(address), address, super::CLEAR_DATA0)
        else {
            return false;
        };

        if !self.healthy() {
            return false;
        }

        // SAFETY: caller owns this validated, stopped storage bank.
        unsafe {
            self.0
                .add(usize::from(address & ADDRESS_MASK))
                .write_volatile(u32::from(write))
        };
        self.data0(address) && self.healthy()
    }

    pub(super) fn arm_receive(&self, words: &mut Image, address: u8) -> bool {
        self.publish(words, PRESERVE | ARM_RX | u16::from(address))
    }

    fn read(&self, index: usize) -> u16 {
        // SAFETY: caller provides the aligned aperture through ISTR.
        unsafe { self.0.add(index).read_volatile() as u16 }
    }

    pub(super) fn healthy(&self) -> bool {
        self.read(ISTR) & FAULT == 0
    }

    // The opposite bank can receive a staged reply before publish().
    // Refuse a stale or live peer before touching any of its packet bytes.
    pub(super) fn pair_stopped(&self, input: u16, output: u16) -> bool {
        self.read(usize::from(input)) & !DTOG_TX == TX_NAK | input
            && self.read(usize::from(output)) & !DTOG_RX == RX_NAK | output
    }

    // Preserve DTOG. Only arm or stall a stopped, single-direction bulk
    // bank. An immediate host completion after VALID is a new event.
    pub(super) fn publish(&self, words: &mut Image, write: u16) -> bool {
        if write == 0 {
            return true;
        }

        let index  = usize::from(write & u16::from(ADDRESS_MASK));
        let change = write & !u16::from(ADDRESS_MASK);

        let receive = match index as u16 {
            CONSOLE_RX | FLOPPY_RX | DIAGNOSTIC_RX => true,
            CONSOLE_TX | FLOPPY_TX | DIAGNOSTIC_TX => false,
            _                                      => return false,
        };

        let (nak, toggle, arm, halt) = if receive {
            (RX_NAK, DTOG_RX, ARM_RX, HALT_RX)
        } else {
            (TX_NAK, DTOG_TX, ARM_TX, HALT_TX)
        };

        if      (change != PRESERVE | arm && change != PRESERVE | halt)
            ||  self.read(index) & !toggle != nak | index as u16
            || !self.healthy()
        {
            return false;
        }

        if receive && change == PRESERVE | arm {
            let count = &mut words[index * TABLE_STRIDE + RX_COUNT];
            // SAFETY: exclusive stopped RX descriptor. Restore capacity
            // before VALID, clearing the previous received byte count.
            unsafe { core::ptr::write_volatile(count, RX_CAPACITY) };
        }

        if !self.healthy() {
            return false;
        }

        // SAFETY: index is a checked data endpoint in the supplied aperture.
        unsafe { self.0.add(index).write_volatile(u32::from(write)) };
        self.healthy()
    }
}

/// Returns zero on a latched failure requiring physical stop and drain,
/// one on success. Unexpected completions latch a stop.
/// The caller must supply disjoint live fixture storage and the correctly
/// mapped register aperture. No physical vector is installed by this probe.
#[cfg_attr(not(split_scheduled), unsafe(no_mangle))]
unsafe extern "C" fn mw_split_turn(
    fixture: &mut Fixture,
    log    : &mut ControllerLog,
    words  : &mut Image,
    usbd   : *mut u32,
) -> u32 {
    super::memory::guards();
    let Fixture {
        runtime: state,
        frame,
        ..
    } = fixture;

    if state.stopped || usbd.is_null() {
        state.stopped = true;
        return 0;
    }

    let     registers = Registers(usbd);
    let mut status    = registers.read(ISTR);

    // A completion arriving during the idle poll can briefly select EP0
    // without a control completion. Resample once before touching any bank.
    // A real EP0 event keeps priority. Never discard reset or overrun.
    if     status & (CTR | FAULT | u16::from(ADDRESS_MASK)) == CTR
        && registers.endpoint(0) & PRESERVE                 == 0
    {
        status = registers.read(ISTR);

        if status & CTR == 0 {
            state.stopped = true;
            return 0;
        }
    }

    *frame = Interrupts::default();
    let first = !state.ports.registers_armed;

    if status & FAULT != 0 || (first && status & CTR != 0 && state.link == ep0::Link::Configured) {
        state.stopped = true;
        return 0;
    }

    if status & CTR != 0 {
        let index = status & u16::from(ADDRESS_MASK);

        if index == 0 {
            let ok = ep0::poll(fixture, words, &registers);
            #[cfg(split_scheduled)]
            let ok = ok && (first || fixture.runtime.backend.observe());
            fixture.runtime.stopped |= !ok;

            if ok && first && fixture.runtime.link == ep0::Link::Configured {
                // No idle poll is guaranteed before the first notification
                // completes. Arm the data channels during configuration ACK.
                let ready = service(fixture, log, words, &registers, first);

                if ready != 0 {
                    log.emit(mountweazle_core::events::Kind::UsbConfigured);
                }

                return ready;
            }

            return u32::from(ok);
        }

        if index == 1 {
            let ok = ep0::notified(fixture, &registers);
            #[cfg(split_scheduled)]
            let ok = ok && fixture.runtime.backend.observe();
            fixture.runtime.stopped |= !ok;
            return u32::from(ok);
        }

        if state.link != ep0::Link::Configured {
            state.stopped = true;
            return 0;
        }

        // SAFETY: the caller serializes access to this USBD instance.
        let pair    = unsafe { mw_split_capture(usbd, u32::from(status)) };
        let capture = Capture {
            pending: pair as u16,
            stopped: (pair >> 16) as u16,
        };

        if pair == 0 || capture.stopped & u16::from(ADDRESS_MASK) != index {
            state.stopped = true;
            return 0;
        }

        match index {
            CONSOLE_RX                    => frame.receive = capture,
            CONSOLE_TX                    => frame.transmit = capture,
            FLOPPY_TX | FLOPPY_RX         => frame.floppy = capture,
            DIAGNOSTIC_TX | DIAGNOSTIC_RX => frame.diagnostic = capture,

            _ => {
                state.stopped = true;
                return 0;
            }
        }
    }

    if state.link != ep0::Link::Configured {
        return 1;
    }

    service(fixture, log, words, &registers, first)
}

fn service(
    fixture  : &mut Fixture,
    log      : &mut ControllerLog,
    words    : &mut Image,
    registers: &Registers,
    first    : bool,
) -> u32 {
    let Fixture {
        runtime: state,
        frame,
        ..
    } = fixture;

    // Asynchronous work can stage a sector during a CDC or idle turn.
    // Validate both banks before the scheduler touches PMA in that case.
    #[cfg(split_scheduled)]
    let deferred = state.backend.waiting();
    #[cfg(not(split_scheduled))]
    let deferred = false;

    if ((first || deferred || frame.floppy.pending != 0)
        && !registers.pair_stopped(FLOPPY_TX, FLOPPY_RX))
        || ((first || frame.diagnostic.pending != 0)
            && !registers.pair_stopped(DIAGNOSTIC_TX, DIAGNOSTIC_RX))
        || !registers.healthy()
    {
        state.stopped = true;
        return 0;
    }

    // Idle CDC banks need a turn even without a storage or CDC interrupt.
    if state.ports.rx.is_none() && frame.receive.pending == 0 {
        frame.receive.stopped = registers.read(usize::from(CDC_OUT));
    }

    if state.ports.tx.is_none() && frame.transmit.pending == 0 {
        frame.transmit.stopped = registers.read(usize::from(CDC_IN & ADDRESS_MASK));
    }

    let plans = dispatch(state, log, words, frame);

    if state.stopped || !registers.healthy() {
        state.stopped = true;
        return 0;
    }

    super::memory::guards();

    let interfaces = if first {
        state.attachment.descriptor()[4]
    } else {
        0
    };

    if !publish_all(registers, words, frame, plans, interfaces) {
        state.stopped = true;
        return 0;
    }

    state.ports.registers_armed = true;
    1
}

// Keep the plan array out of the deeper dispatch call chain.
#[inline(never)]
fn publish_all(
    registers : &Registers,
    words     : &mut Image,
    frame     : &Interrupts,
    plans     : u32,
    interfaces: u8,
) -> bool {
    let initial = |address: u8, interface: u8| {
        if interface < interfaces {
            PRESERVE | ARM_RX | u16::from(address)
        } else {
            0
        }
    };

    for write in [
        plans as u16,
        frame.floppy_second,
        (plans >> 16) as u16,
        frame.diagnostic_second,
        frame.rx_plan,
        frame.tx_plan,
        initial(BOT_OUT, FLOPPY),
        initial(DIAGNOSTIC_OUT, DIAGNOSTICS),
    ] {
        if !registers.publish(words, write) {
            return false;
        }
    }

    true
}

#[path = "split_ep0.rs"]
pub(super) mod ep0;

impl Registers {
    // One direction per storage EPR. Toggle VALID to DISABLED first.
    // If hardware wins the race, NAK becomes STALL instead. Neither
    // outcome can accept another packet while we retire the old CTR.
    pub(super) fn quiesce(&self, address: u8) -> bool {
        let index = u16::from(address & ADDRESS_MASK);

        let (valid, nak, toggle, completion) = if address & 0x80 == 0 {
            (HALT_RX, RX_NAK, DTOG_RX, CTR)
        } else {
            (HALT_TX, TX_NAK, DTOG_TX, super::CTR_TX)
        };

        let sample = self.endpoint(address);

        if sample & !(valid | toggle | completion) != index || !self.healthy() {
            return false;
        }

        // SAFETY: only validated storage indices in the caller's aperture.
        let     write  = |bits: u16| unsafe {
            self.0
                .add(usize::from(index))
                .write_volatile(u32::from(index | bits))
        };
        let mut frozen = sample;

        if sample & valid == valid {
            if sample & completion != 0 {
                return false;
            }

            write(PRESERVE | valid);
            frozen = self.endpoint(address);
            let disabled = sample ^ valid;
            let raced    = disabled ^ toggle ^ (valid ^ nak) ^ completion;

            if (frozen != disabled && frozen != raced) || !self.healthy() {
                return false;
            }
        } else if sample & valid == 0 {
            return false;
        }

        // Preserve an existing halt until CLEAR_FEATURE.
        let target = if sample & valid == valid {
            nak
        } else {
            sample & valid
        };

        let expected = index | target | (frozen & toggle);

        if frozen != expected {
            write((PRESERVE ^ completion) | ((frozen ^ expected) & valid));
        }

        self.endpoint(address) == expected && self.healthy()
    }
}

#[path = "split_irq.rs"]
mod irq;

// Consume one deferred IRQ20 token in thread mode. The platform guarantees
// exclusive USB ownership, default mapping, CAN off and disjoint live storage
// as for mw_split_turn. Keep ordinary interrupts available during dispatch.
// Returns 0 for stop and drain, 1 for idle or 2 for work awaiting delivery.
#[cfg(target_arch = "arm")]
#[unsafe(no_mangle)]
unsafe extern "C" fn mw_split_service(
    fixture: &mut Fixture,
    log    : &mut ControllerLog,
    words  : &mut Image,
    usbd   : *mut u32,
    saved  : u32,
) -> u32 {
    if saved != u32::from(irq::SOURCES) || usbd.is_null() || Registers(usbd).read(irq::CNTR) != 0 {
        #[cfg(split_scheduled)]
        fixture.runtime.backend.cancel();
        fixture.runtime.stopped = true;
        return 0;
    }

    // SAFETY: the handler gated IRQ20 and handed off the aperture above.
    let handled = unsafe { mw_split_turn(fixture, log, words, usbd) };

    #[cfg(split_scheduled)]
    if handled == 0 {
        fixture.runtime.backend.cancel();
    }

    let previous: u32;

    // SAFETY: privileged thread mode. Serialize only restore and recheck.
    // Preserve an outer critical section even on a latched failure.
    unsafe {
        core::arch::asm!(
            "mrs {}, PRIMASK",
            "cpsid i",
            out(reg) previous,
            options(nostack, preserves_flags)
        );
        let outcome = irq::mw_split_resume_quiet(usbd, saved, handled);

        if outcome == 0 {
            fixture.runtime.stopped = true;
        }

        core::arch::asm!(
            "dsb", "isb", "msr PRIMASK, {}",
            in(reg) previous,
            options(nostack, preserves_flags)
        );

        #[cfg(split_scheduled)]
        if outcome == 0 && handled != 0 {
            fixture.runtime.backend.cancel();
        }

        outcome
    }
}

/// Thread-mode tick without an interrupt token. Same exclusive aperture,
/// storage and privileged mode requirements as mw_split_service. A return
/// of 2 also covers an IRQ that claimed the aperture before this tick.
#[cfg(split_scheduled)]
#[unsafe(no_mangle)]
unsafe extern "C" fn mw_split_idle(
    fixture: &mut Fixture,
    log    : &mut ControllerLog,
    words  : &mut Image,
    usbd   : *mut u32,
) -> u32 {
    if usbd.is_null() || fixture.runtime.stopped {
        fixture.runtime.stopped = true;
        fixture.runtime.backend.cancel();
        return 0;
    }

    let previous: u32;
    // SAFETY: serialize only ownership acquisition. Restore the caller's mask
    // before drive scheduling, including on the already-claimed path.
    let token = unsafe {
        core::arch::asm!(
            "mrs {}, PRIMASK",
            "cpsid i",
            out(reg) previous,
            options(nostack, preserves_flags)
        );
        let token = irq::park(usbd);
        core::arch::asm!("msr PRIMASK, {}", in(reg) previous, options(nostack, preserves_flags));
        token
    };
    let Some(saved) = token else {
        return 2;
    };
    // SAFETY: same storage, ownership just transferred under PRIMASK.
    unsafe { mw_split_service(fixture, log, words, usbd, saved) }
}

/// One thread-mode turn. The handler publishes the saved mask directly.
/// Same ownership requirements and result codes as mw_split_idle.
#[cfg(split_scheduled)]
#[unsafe(no_mangle)]
unsafe extern "C" fn mw_split_poll(
    fixture: &mut Fixture,
    log    : &mut ControllerLog,
    words  : &mut Image,
    usbd   : *mut u32,
) -> u32 {
    // SAFETY: sole foreground consumer. An interrupt after an empty
    // read leaves CNTR masked, so park defers to the next turn.
    unsafe {
        match irq::take() {
            0     => mw_split_idle(fixture, log, words, usbd),
            saved => mw_split_service(fixture, log, words, usbd, saved),
        }
    }
}
