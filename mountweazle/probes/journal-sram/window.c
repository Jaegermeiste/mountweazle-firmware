// SPDX-License-Identifier: MIT
#include "adapter.h"
#include "usb/hw_usbd.h"

// Link probe only. No flash commands, vector activation or USB attachment.
#define WINDOW __attribute__((section(".journal_window"), __noinline__))

/* Include the complete cached control state in the SRAM link budget. */
struct ep0_control mw_ep0_storage;
extern void IRQ_19(void);
extern char _journal_load[], _journal_start[], _journal_end[];

void journal_copy_window(void)
{
    memcpy(_journal_start, _journal_load, (unsigned long)_journal_end - (unsigned long)_journal_start);
    cpu_sync();
}

static WINDOW void unexpected_vector(void)
{
    for (;;)
        cpu_relax();
}

// Keep a separate exception table. Do not borrow flash handlers or return to
// an interrupted flash caller from an unexpected exception in a busy window.
__attribute__((section(".journal_vectors"), __aligned__(512)))
const unsigned long journal_vectors[84] = {
    [0] = (unsigned long)_irq_stacktop,
    [1 ... 83] = (unsigned long)unexpected_vector,
    [16 + 19] = (unsigned long)IRQ_19,
};

// The caller stays in SRAM while BSY is set, including after timeout.
// The time budget is in down-counter ticks; sample at least once per wrap.
WINDOW bool_t journal_poll_busy(struct journal_clock *clock,
                                struct ep0_control *control,
                                const struct ep0_registers *registers)
{
    uint32_t now  = stk_now();
    bool     busy = !!(flash->sr & FLASH_SR_BSY);
    return mw_ep0_poll_registers(registers, clock, control, now, busy);
}

// Deliberately never called by stock firmware. Fixed default PMA only;
// a relocated USB personality must supply its validated base separately.
WINDOW bool_t journal_poll_default_ep0(struct journal_clock *clock,
                                      struct ep0_control *control)
{
    static const struct ep0_registers regs __attribute__((section(".journal_constants"))) = {
        &usb->istr, &usb->epr[0], &usb->daddr, &usb->btable, usb_buf
    };
    return journal_poll_busy(clock, control, &regs);
}
