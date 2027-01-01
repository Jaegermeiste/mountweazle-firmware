// SPDX-License-Identifier: MIT
#ifndef MW_RESET_REPLAY
#error "Watchdog rehearsal requires the checked reset profile"
#endif

// Simulation-only single-shot backstop. Never service it after entry.
// Reset timing and the low-speed clock handshake need silicon evidence.
#define WATCH_CMD    REG(0x40003000)
#define WATCH_DIV    REG(0x40003004)
#define WATCH_RELOAD REG(0x40003008)
#define WATCH_STATUS REG(0x4000300c)
#define WATCH_DEBUG  REG(0xe0042004)
#define RESET_STATUS REG(0x40021024)

enum {
    pause_watchdog = 1u << 8,
    lick_running   =     3,
    reset_reload   =  4095,
    select_reload  =   511,
    watch_polls    = 65536,
};

static int watchdog_ready(void)
{
    return !(WATCH_DEBUG & pause_watchdog) && !WATCH_STATUS && !WATCH_DIV
        && WATCH_RELOAD == select_reload
        && (RESET_STATUS & lick_running) == lick_running;
}

static int arm_selection_watchdog(uint32_t history)
{
    if ((WATCH_DEBUG & pause_watchdog) || WATCH_STATUS || WATCH_DIV
        || WATCH_RELOAD != reset_reload || RESET_STATUS != history)
        return 0;

    WATCH_CMD = 0xcccc; // Start with the reset divider and reload.
    for (unsigned int poll = 0; poll < watch_polls; poll++) {
        if (RESET_STATUS == (history | lick_running))
            break;
    }
    if (RESET_STATUS != (history | lick_running) || WATCH_STATUS)
        return 0;

    WATCH_CMD    = 0x5555;
    WATCH_RELOAD = select_reload;
    for (unsigned int poll = 0; poll < watch_polls && WATCH_STATUS; poll++)
        __asm__ volatile("nop");
    if (!watchdog_ready()) {
        WATCH_CMD = 0;
        return 0;
    }

    WATCH_CMD = 0xaaaa; // One reload before enabling either output.
    WATCH_CMD = 0;      // Close configuration access.
    __asm__ volatile("dsb" ::: "memory");
    return watchdog_ready() && RESET_STATUS == (history | lick_running);
}
