// SPDX-License-Identifier: MIT
#ifndef MW_SPLIT_TIMING_H
#define MW_SPLIT_TIMING_H

#include <stdbool.h>
#include <stdint.h>

// Private SRAM probe only. SysTick counts down at HCLK/8 on the qualified
// 216 MHz bench. The 50 ms threshold is a regression limit for this probe.
enum {
    MW_TIMER_MASK    = 0x00ffffff,
    MW_STARTUP_TICKS = 50 * 27000,
    MW_TIME_BUCKETS  = 16
};

static inline uint32_t mw_elapsed(uint32_t start, uint32_t end)
{
    return (start - end) & MW_TIMER_MASK;
}

// Clear COUNTFLAG before sampling start and read it after sampling end.
// One crossing of zero is normal. The emulator independently bounds work
// since a 24-bit counter alone cannot detect multiple wraps or a hung CPU.
static inline bool mw_startup_ready(uint32_t start, uint32_t end, bool crossed_zero)
{
    uint32_t ticks = mw_elapsed(start, end);

    return start <= MW_TIMER_MASK && end <= MW_TIMER_MASK &&
           crossed_zero == (end > start || end == 0) && ticks != 0 && ticks <= MW_STARTUP_TICKS;
}

// Bin zero covers 0–1 ticks. The final bin includes all samples >= 32768.
static inline unsigned mw_tick_bucket(uint32_t ticks)
{
    unsigned bucket = 0;

    while (ticks > 1 && bucket < MW_TIME_BUCKETS - 1) {
        ticks >>= 1;
        bucket++;
    }
    return bucket;
}

#endif
