// SPDX-License-Identifier: MIT
// Private controller-only Thumb fixture. Enter halted with interrupts masked,
// VTOR bound to this image, stack and mailbox initialized by the verifier.
#include <stddef.h>
#include <stdint.h>

#define REG(address) (*(volatile uint32_t *)(address))
#define CFG       REG(0x40021004)
#define APB2      REG(0x40021018)
#define PORT_A    REG(0x40010808)
#define PORT_B    REG(0x40010c08)
#define VTOR      REG(0xe000ed08)
#define DEBUG_CTL REG(0xe000edfc)
#define DWT_CTL   REG(0xe0001000)
#define CYCLES    REG(0xe0001004)
#define MAIL      ((volatile struct report *)0x20026000)
#define GUARD     0x4d573031u

// Only active captures include PA2 in both reads and retained evidence.
#ifdef MW_SELECT_REPLAY
#define WRITE_DATA_MASK (1u << 2)
#else
#define WRITE_DATA_MASK 0u
#endif

enum {
    trace_enable = 1u << 24,
    no_counter   = 1u << 25,
    run_counter  = 1,
    idle_a       = (1u << 1) | WRITE_DATA_MASK | (1u << 3) | (1u << 4),
    idle_b       = (1u << 6) | (1u << 7) | (1u << 9),
    sensed_b     = idle_b | (1u << 3) | (1u << 4) | (1u << 10),
    cycles_us    = 216,
    period       = 20 * cycles_us,
    samples      =  256,
    max_polls    = 1024,
};

enum result {
    in_progress = 1,
    guard_fault,
    clock_fault,
    unavailable,
    timeout,
    skew,
    torn,
    active,
    restore_failed,
    interrupted,
    complete    = 0x4d325631
};

struct report {
    uint32_t state, nonce, count, checksum, worst_cycles, guard;
    uint32_t records[samples][2];
    uint32_t tail;
};

_Static_assert(sizeof(struct report) == 2076, "mailbox layout");

static int guarded(void)
{
    return MAIL->guard == GUARD && MAIL->tail == GUARD && REG(0x20027000) == GUARD;
}

#ifdef MW_RESET_REPLAY
int start_sampler_clock(uint32_t history);
int sampler_clock_ready(void);
#endif

static int clock_ok(void)
{
#ifdef MW_RESET_REPLAY
    return sampler_clock_ready();
#else
    return CFG == 0xa869e40au && (APB2 & 12u) == 12u;
#endif
}

#if defined(MW_RETENTION_REPLAY) && defined(MW_SELECT_REPLAY)
#error "Passive retention control cannot select a drive"
#endif
#if defined(MW_RETENTION_REPLAY) || defined(MW_SELECT_REPLAY)
#include "capture_watchdog.h"
#endif
#ifdef MW_SELECT_REPLAY
#include "selection.h"
#endif
#ifdef MW_NMI_PIN
#if !defined(MW_CLOCK_LOSS_REPLAY) || !defined(MW_SELECT_REPLAY)
#error "NMI control requires monitored selection"
#endif
_Static_assert(MW_NMI_PIN == 14 || MW_NMI_PIN == 12,               "unsupported select pin");
_Static_assert(offsetof(struct report, records) + 254 * 8 == 2056, "NMI evidence offset");
#endif

// Unsigned differences cover one CYCCNT rollover. Every wait has an
// independent iteration bound. Never catch up by emitting a burst.
static enum result acquire(void)
{
    // Fold the observations before storing them. A later SRAM fault must
    // not get a matching checksum just because it preceded finalization.
    uint32_t hash  = (2166136261u ^ MAIL->nonce) * 16777619u;
    uint32_t worst = 0;
    uint32_t start = CYCLES;

    for (uint32_t index = 0; index < samples; index++) {
        uint32_t due = (index + 1) * period;
        uint32_t elapsed = 0;
        for (uint32_t poll = 0; poll < max_polls; poll++) {
            elapsed = CYCLES - start;
            if (elapsed >= due)
                break;
        }
        if (elapsed < due || elapsed - due > 2 * cycles_us)
            return timeout;

        uint32_t first_a = PORT_A & idle_a;
        uint32_t first_b = PORT_B & sensed_b;
        uint32_t last_b = PORT_B & sensed_b;
        uint32_t last_a = PORT_A & idle_a;
        uint32_t width = CYCLES - start - elapsed;

        if (!width || width > 2 * cycles_us)
            return skew;
        if (first_a != last_a || first_b != last_b)
            return torn;
#ifdef MW_SELECT_REPLAY
        if (!guarded() || !select_modes() || !select_levels(index, first_a, first_b))
            return active;
        uint32_t command = 0;
        if (!advance_selects(index + 1, start, due, &command))
            return timeout;
#else
        if (first_a != idle_a || (first_b & idle_b) != idle_b)
            return active;
        if (!clock_ok()) {
#ifdef MW_RETENTION_REPLAY
            watch_failure(sample_clock, index);
#endif
            return clock_fault;
        }
#endif

        if (width > worst)
            worst = width;

        uint32_t stamp = elapsed / cycles_us;
#ifdef MW_SELECT_REPLAY
        // Upper half is the pre-store command time in us, zero for no command.
        stamp |= command << 16;
#endif
        uint32_t levels = first_a | (first_b << 16);
        hash                    = (hash ^ stamp) * 16777619u;
        hash                    = (hash ^ levels) * 16777619u;
        MAIL->records[index][0] = stamp;
        MAIL->records[index][1] = levels;
        MAIL->count             = index + 1;
#ifdef MW_NMI_PIN
        // Eight validated samples under selection. Even a missing NMI
        // cannot advance to the next command. Let the watchdog expire.
        if (index + 1 == (MW_NMI_PIN == 14 ? assert_a : assert_b) + 8) {
            MAIL->worst_cycles = worst;
            MAIL->checksum     = (hash ^ worst) * 16777619u;
            __asm__ volatile("dsb" ::: "memory");
            REG(0xe000ed04) = 1u << 31; // ICSR.NMIPENDSET
            __asm__ volatile("dsb; isb" ::: "memory");
            for (;;)
                __asm__ volatile("nop");
        }
#endif
    }

    MAIL->worst_cycles = worst;
    MAIL->checksum     = (hash ^ worst) * 16777619u;
    return complete;
}

static enum result measure(void)
{
    uint32_t    debug = DEBUG_CTL;
    enum result result = unavailable;
    DEBUG_CTL = debug | trace_enable;
    __asm__ volatile("dsb; isb" ::: "memory");
    if (DEBUG_CTL & trace_enable) {
        uint32_t control = DWT_CTL;
        if (!(control & no_counter)) {
            uint32_t saved = CYCLES;
            if (!(control & run_counter))
                DWT_CTL = control | run_counter;
            if (DWT_CTL & run_counter) {
#ifdef MW_SELECT_REPLAY
                result = configure_selects() ? acquire() : active;
                if (!release_selects())
                    result = restore_failed;
#else
                result = acquire();
#endif
            }
            if (!(control & run_counter)) {
                DWT_CTL = control;
                CYCLES  = saved;
                if (CYCLES != saved)
                    result = restore_failed;
            }
            if (DWT_CTL != control)
                result = restore_failed;
        }
    }
    DEBUG_CTL = debug;
    __asm__ volatile("dsb; isb" ::: "memory");
    return DEBUG_CTL == debug ? result : restore_failed;
}

// A fault or missed breakpoint cannot resume into stock or another run.
__attribute__((noreturn, noinline)) static void stop(void)
{
    __asm__ volatile("bkpt #0");
    for (;;)
        __asm__ volatile("wfi");
}

__attribute__((noreturn)) void capture(void)
{
    uint32_t masked;
    __asm__ volatile("mrs %0, primask" : "=r"(masked));
    if (masked != 1 || VTOR != 0x20022000 || MAIL->state || !MAIL->nonce ||
        MAIL->count || MAIL->checksum || MAIL->worst_cycles)
        stop();

    MAIL->state = in_progress;
    enum result result = guard_fault;
    if (guarded()) {
#ifdef MW_RESET_REPLAY
        uint32_t history = REG(0x40021024);
#ifdef MW_RETENTION_REPLAY
        result = clock_fault;
        if (watch_check(start_clock, (uint32_t)start_sampler_clock(history), 1)
            && arm_selection_watchdog(history))
            result = measure();

        history |= lick_running;
        if (result == complete
            && (!watch_settings(after_run, select_reload, history)
                || !watch_check(final_clock, (uint32_t)clock_ok(), 1)
                || !watch_check(final_reset, REG(0x40021024), history)
                || !watch_check(final_debug, DEBUG_CTL, 0)))
            result = clock_fault;
#else
#ifdef MW_SELECT_REPLAY
        result  =  start_sampler_clock(history) && arm_selection_watchdog(history)
            ? measure() : clock_fault;
        history |= lick_running;
#else
        result = start_sampler_clock(history) ? measure() : clock_fault;
#endif
        if (result == complete && (!clock_ok() || REG(0x40021024) != history || DEBUG_CTL))
            result = clock_fault;
#endif
#else
        result = clock_ok() ? measure() : clock_fault;
#endif
    }
    if (!guarded())
        result = guard_fault;
    __asm__ volatile("dsb" ::: "memory");
    MAIL->state = result;
    __asm__ volatile("dsb" ::: "memory");
    stop();
}

#ifdef MW_SELECT_REPLAY
#define FAULT_HANDLER shutdown_selects
#else
#define FAULT_HANDLER stop
#endif

__attribute__((section(".vectors"), used))
const uintptr_t vectors[128] = {
    [0] = 0x20028000,
    [1] = (uintptr_t)capture,
    [2 ... 127] = (uintptr_t)FAULT_HANDLER,
};
