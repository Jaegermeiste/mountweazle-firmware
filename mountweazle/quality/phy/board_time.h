// SPDX-License-Identifier: MIT
// Exclusive polled SysTick owner for the isolated 216 MHz SRAM replay.
// No timer interrupt. Never reset the elapsed time on a USB bus reset.
#include "../../probes/journal-sram/split_timing.h"

#define TICK_CTRL REG(0xe000e010u)
#define TICK_LOAD REG(0xe000e014u)
#define TICK_VAL  REG(0xe000e018u)

enum {
    tick_enable = 1,
    rolled      = 1u << 16,
    per_ms      = 216000 / 8,
    ready_reads = 256,
    max_delay   = 50 * per_ms,
    max_stalls  = 1024,
};

struct timer_state {
    uint32_t last;
    uint32_t remainder;
    uint32_t stalls;
};

_Static_assert(sizeof(struct timer_state) == 12, "timer reservation mismatch");
extern struct timer_state _timer;

static int timer_start(void)
{
    if (TICK_CTRL & 3)
        return 0;

    TICK_LOAD = MW_TIMER_MASK;
    TICK_VAL  = 0;
    TICK_CTRL = tick_enable;
    if ((TICK_CTRL & 7) != tick_enable || TICK_LOAD != MW_TIMER_MASK)
        return 0;

    uint32_t first = TICK_VAL;
    for (unsigned i = 0; i < ready_reads; ++i) {
        uint32_t now = TICK_VAL;
        if (first && now && now < first && first <= MW_TIMER_MASK) {
            _timer.last      = now;
            _timer.remainder = 0;
            _timer.stalls    = 0;
            _control[0]      = 0;
            return 1;
        }
        first = now;
    }
    return 0;
}

// Sample once per foreground turn. If zero falls between VAL and the
// destructive COUNTFLAG read, take the later value on the new lap.
int board_time(void)
{
    uint32_t now  = TICK_VAL;
    uint32_t ctrl = TICK_CTRL;
    if ((ctrl & 7) != tick_enable || TICK_LOAD != MW_TIMER_MASK || now > MW_TIMER_MASK)
        return 0;

    uint32_t last = _timer.last;
    if ((ctrl & rolled) && now && now <= last) {
        now = TICK_VAL;
        if (now && now <= last)
            return 0;
    }

    uint32_t delta = mw_elapsed(last, now);
    if (delta > max_delay || now > MW_TIMER_MASK)
        return 0;
    if (!delta)
        return ++_timer.stalls < max_stalls;

    uint32_t ticks = _timer.remainder + delta;
    uint32_t ms    = ticks / per_ms;
    if (ms > UINT32_MAX - _control[0])
        return 0;

    _timer.stalls    =  0;
    _timer.last      =  now;
    _timer.remainder =  ticks % per_ms;
    _control[0]      += ms;
    return 1;
}

// No drive pins are connected to the job word. Terminate this instance
// without dispatching any stale work or attempting a USB reset/restart.
void board_time_stop(void)
{
    ICER        = usb_irq;
    CNTR        = 0;
    DADDR       = 0;
    _control[1] = 0;
    TICK_CTRL   = 0;
    barrier();
}
