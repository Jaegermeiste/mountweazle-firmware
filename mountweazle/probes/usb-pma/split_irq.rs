// SPDX-License-Identifier: MIT
use super::{CTR, FAULT, ISTR, Registers};

// AT32F403A default mapping only, with CAN off and USBINTMAP clear.
// Masking CNTR alone allowed IRQ20 to starve foreground on the board.
// Exclusive privileged ownership of IRQ20 is required by both entries.
           const USB_LOW: u32      = 1 << 20;
           const ENABLE : *mut u32 = 0xe000_e100 as *mut u32;
           const DISABLE: *mut u32 = 0xe000_e180 as *mut u32;

// The top half owns CNTR until it hands the saved mask to the foreground.
// No PMA reads, logging, event acknowledgments or retry loops in IRQ context.
// Both callers require exclusive access to a valid USBD aperture. The
// foreground must serialize resume against vector entry and consume the
// token once, after servicing the latched event.
pub(super) const CNTR   : usize    = 0x40 / size_of::<u32>();
pub(super) const SOURCES: u16      = CTR | FAULT;

#[unsafe(no_mangle)]
unsafe extern "C" fn mw_split_irq(usbd: *mut u32) -> u32 {
    let reg     = Registers(usbd);
    let control = reg.read(CNTR);
    let saved   = control & SOURCES;

    if reg.read(ISTR) & saved == 0 {
        return 0;
    }

    // SAFETY: sole CNTR writer, unrelated enable bits remain unchanged.
    unsafe {
        DISABLE.write_volatile(USB_LOW);
        usbd.add(CNTR).write_volatile(u32::from(control & !saved));
        // Complete both peripheral writes before returning from exception.
        #[cfg(target_arch = "arm")]
        core::arch::asm!("dsb", "isb", options(nostack, preserves_flags));
    }
    #[cfg(split_scheduled)]
    mailbox().store(u32::from(saved), core::sync::atomic::Ordering::Release);
    u32::from(saved)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mw_split_resume(usbd: *mut u32, saved: u32, handled: u32) -> u32 {
    // SAFETY: same serialized handoff, preserve the original control path.
    unsafe { resume(usbd, saved, handled, false) }
}

const PENDING      : *mut u32 = 0xe000_e200 as *mut u32;
const CLEAR_PENDING: *mut u32 = 0xe000_e280 as *mut u32;

// Experimental alternative for the isolated three-source control only.
// PRIMASK stays set from before this call through the caller's DSB/ISB.
// No CAN, remap, shared IRQ owner or additional CNTR enables are permitted.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn mw_split_resume_quiet(
    usbd   : *mut u32,
    saved  : u32,
    handled: u32,
) -> u32 {
    // SAFETY: same aperture and ownership requirements as mw_split_resume.
    unsafe { resume(usbd, saved, handled, true) }
}

unsafe fn resume(usbd: *mut u32, saved: u32, handled: u32, quiet: bool) -> u32 {
    let reg    = Registers(usbd);
    let masked = reg.read(CNTR);

    if      handled                     != 1
        ||  saved                       == 0
        ||  saved & !u32::from(SOURCES) != 0
        ||  masked & SOURCES            != 0
        || !reg.healthy()
    {
        return 0;
    }

    if quiet {
        if masked != 0 || saved != u32::from(SOURCES) {
            return 0;
        }

        // Retire only a pending exception with no outstanding USB work.
        // The source may arrive between the ISTR sample and ICPR write.
        // SAFETY: only the default IRQ20 bit is owned and touched here.
        unsafe {
            if PENDING.read_volatile() & USB_LOW != 0 && reg.read(ISTR) & SOURCES == 0 {
                CLEAR_PENDING.write_volatile(USB_LOW);
                #[cfg(target_arch = "arm")]
                core::arch::asm!("dsb", options(nostack, preserves_flags));
            }
        }
    }

    // SAFETY: serialized restore. Interrupts arriving after the health
    // check stay latched, including bus faults. Never clear ISTR here.
    unsafe {
        usbd.add(CNTR).write_volatile(u32::from(masked) | saved);
        ENABLE.write_volatile(USB_LOW);
    }

    if u32::from(reg.read(ISTR)) & saved != 0 {
        if quiet {
            // SAFETY: re-pend only IRQ20. This closes the clear race even
            // if an edge was lost while CNTR was masked. Never clear ISTR.
            unsafe { PENDING.write_volatile(USB_LOW) };
        }

        2
    } else {
        1
    }
}

/// Idle turns must also exclude IRQ20. With PRIMASK held, a zero CNTR
/// means the interrupt won the race and its token already owns the banks.
#[cfg(split_scheduled)]
pub(super) unsafe fn park(usbd: *mut u32) -> Option<u32> {
    match Registers(usbd).read(CNTR) {
        0 => None,

        SOURCES => {
            // SAFETY: the caller exclusively owns IRQ20 and the valid aperture.
            unsafe {
                DISABLE.write_volatile(USB_LOW);
                usbd.add(CNTR).write_volatile(0);
                core::arch::asm!("dsb", "isb", options(nostack, preserves_flags));
            }
            Some(u32::from(SOURCES))
        }

        _ => Some(0),
    }
}

/// A single aligned word shared between IRQ20 and the privileged USB loop.
/// Platform initializes it to zero before enabling sources. The handler
/// disables its own vector before publication. Only the consumer rearms it.
#[cfg(split_scheduled)]
fn mailbox() -> &'static core::sync::atomic::AtomicU32 {
    unsafe extern "C" {
        static _scheduled_irq_token: core::sync::atomic::AtomicU32;
    }
    // SAFETY: the link reserves one initialized word outside both stacks.
    unsafe { &_scheduled_irq_token }
}

#[cfg(split_scheduled)]
pub(super) fn take() -> u32 {
    use core::sync::atomic::Ordering;
    let saved = mailbox().load(Ordering::Acquire);

    if saved != 0 {
        // IRQ20 is disabled until after service. Never clear an empty
        // slot, since the handler can preempt us after an empty read.
        mailbox().store(0, Ordering::Relaxed);
    }

    saved
}
