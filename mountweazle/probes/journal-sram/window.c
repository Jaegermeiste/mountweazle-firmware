// SPDX-License-Identifier: MIT
// Link probe only. No flash commands, vector activation or USB attachment.
#define WINDOW __attribute__((section(".journal_window"), __noinline__))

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
struct journal_poll_state {
    uint32_t last_tick;
    uint32_t remaining_ticks;
    bool_t expired;
};

WINDOW bool_t journal_poll_busy(struct journal_poll_state *state)
{
    uint32_t now = stk_now();
    uint32_t delta = stk_diff(state->last_tick, now);
    bool_t busy = !!(flash->sr & FLASH_SR_BSY);
    state->last_tick = now;
    if (delta >= state->remaining_ticks) {
        state->remaining_ticks = 0;
        state->expired = TRUE;
    } else {
        state->remaining_ticks -= delta;
    }
    return busy;
}
