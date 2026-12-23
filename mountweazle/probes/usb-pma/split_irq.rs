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
const CNTR   : usize    = 0x40 / size_of::<u32>();
const SOURCES: u16      = CTR | FAULT;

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
    u32::from(saved)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mw_split_resume(usbd: *mut u32, saved: u32, handled: u32) -> u32 {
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

    // SAFETY: serialized restore. Interrupts arriving after the health
    // check stay latched, including bus faults. Never clear ISTR here.
    unsafe {
        usbd.add(CNTR).write_volatile(u32::from(masked) | saved);
        ENABLE.write_volatile(USB_LOW);
    }

    if u32::from(reg.read(ISTR)) & saved != 0 {
        2
    } else {
        1
    }
}
