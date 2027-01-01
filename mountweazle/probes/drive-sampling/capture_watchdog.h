// SPDX-License-Identifier: MIT
#ifndef MW_RESET_REPLAY
#error "Watchdog rehearsal requires the checked reset profile"
#endif

// Single-shot backstop. Never service it after entry.
// Reset timing and the low-speed clock handshake need silicon evidence.
#define WATCH_CMD    REG(0x40003000)
#define WATCH_DIV    REG(0x40003004)
#define WATCH_RELOAD REG(0x40003008)
#define WATCH_STATUS REG(0x4000300c)
#define WATCH_DEBUG  REG(0xe0042004)
#define RESET_STATUS REG(0x40021024)

enum {
    pause_watchdog = 1u << 8,
    lick_enable    = 1u << 0,
    lick_stable    = 1u << 1,
    lick_running   = lick_enable | lick_stable,
    reset_reload   =  4095,
    select_reload  =   511,
    watch_polls    = 65536,
};

#ifdef MW_RETENTION_REPLAY
// Only fault 3 repurposes the checksum and timing fields. Save the exact
// failing read, never a second sample of a potentially transient register.
enum watch_stage {
    start_clock  = 0x01,
    before_start = 0x10,
    enable_lick  = 0x20,
    wait_lick    = 0x21,
    sync_reload  = 0x30,
    after_reload = 0x40,
    after_run    = 0x50,
    sample_clock = 0x60,
    final_clock  = 0x61,
    final_reset  = 0x62,
    final_debug  = 0x63,
};

static void watch_failure(uint32_t stage, uint32_t observed)
{
    MAIL->checksum     = observed;
    MAIL->worst_cycles = stage;
}

static int watch_check(uint32_t stage, uint32_t observed, uint32_t expected)
{
    if (observed == expected)
        return 1;

    watch_failure(stage, observed);
    return 0;
}

// Low nibble identifies pause, update, divider, reload or clock respectively.
static int watch_settings(uint32_t stage, uint32_t reload, uint32_t history)
{
    return watch_check(stage + 1, WATCH_DEBUG & pause_watchdog, 0)
        && watch_check(stage + 2, WATCH_STATUS, 0)
        && watch_check(stage + 3, WATCH_DIV, 0)
        && watch_check(stage + 4, WATCH_RELOAD, reload)
        && watch_check(stage + 5, RESET_STATUS, history);
}

#else
static int watchdog_ready(void)
{
    return !(WATCH_DEBUG & pause_watchdog) && !WATCH_STATUS && !WATCH_DIV
        && WATCH_RELOAD == select_reload
        && (RESET_STATUS & lick_running) == lick_running;
}
#endif

// RM 2.06 §4.3.10. Write only LICKEN. RSTFC is write-one-to-clear.
// A failed start leaves the passive control halted without a watchdog.
static int start_lick(uint32_t history)
{
    uint32_t observed = 0;
    RESET_STATUS = lick_enable;
    __asm__ volatile("dsb" ::: "memory");

    for (unsigned int poll = 0; poll < watch_polls; poll++) {
        observed = RESET_STATUS;
        if (observed == (history | lick_running))
            return 1;
        if (observed != (history | lick_enable)) {
#ifdef MW_RETENTION_REPLAY
            watch_failure(enable_lick, observed);
#endif
            return 0;
        }
    }

#ifdef MW_RETENTION_REPLAY
    watch_failure(wait_lick, observed);
#endif
    return 0;
}

static int arm_selection_watchdog(uint32_t history)
{
#ifdef MW_RETENTION_REPLAY
    if (!watch_settings(before_start, reset_reload, history))
        return 0;
#else
    if ((WATCH_DEBUG & pause_watchdog) || WATCH_STATUS || WATCH_DIV
        || WATCH_RELOAD != reset_reload || RESET_STATUS != history)
        return 0;
#endif
    if (!start_lick(history))
        return 0;

    WATCH_CMD = 0xcccc; // Start only after explicit enable and readiness.
#ifdef MW_RETENTION_REPLAY
    if (!watch_check(0x25, RESET_STATUS, history | lick_running)
        || !watch_check(0x22, WATCH_STATUS, 0))
        return 0;
#else
    if (RESET_STATUS != (history | lick_running) || WATCH_STATUS)
        return 0;
#endif
    WATCH_CMD    = 0x5555;
    WATCH_RELOAD = select_reload;
    for (unsigned int poll = 0; poll < watch_polls && WATCH_STATUS; poll++)
        __asm__ volatile("nop");
#ifdef MW_RETENTION_REPLAY
    int synchronized = watch_settings(sync_reload, select_reload, history | lick_running);
#else
    int synchronized = watchdog_ready();
#endif
    if (!synchronized) {
        WATCH_CMD = 0;
        return 0;
    }

    WATCH_CMD = 0xaaaa; // One reload before enabling either output.
    WATCH_CMD = 0;      // Close configuration access.
    __asm__ volatile("dsb" ::: "memory");
#ifdef MW_RETENTION_REPLAY
    return watch_settings(after_reload, select_reload, history | lick_running);
#else
    return watchdog_ready() && RESET_STATUS == (history | lick_running);
#endif
}
