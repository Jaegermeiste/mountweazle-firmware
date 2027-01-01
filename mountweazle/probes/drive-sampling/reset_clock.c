// SPDX-License-Identifier: MIT
// V4.1 SRAM replay only. No stock handoff or physical loader.
#include <stdint.h>

#ifndef MW_RESET_REPLAY
#error "Clock transition belongs to the isolated replay"
#endif

#define REG(address) (*(volatile uint32_t *)(address))
#define SOURCE  REG(0x40021000)
#define CONFIG  REG(0x40021004)
#define AHB     REG(0x40021014)
#define APB2    REG(0x40021018)
#define APB1    REG(0x4002101c)
#define HISTORY REG(0x40021024)
#define MISC1   REG(0x40021030)
#define MISC3   REG(0x40021054)
#define SYSTICK REG(0xe000e010)
#define DEBUG   REG(0xe000edfc)
#define PORT_A  REG(0x40010808)
#define PORT_B  REG(0x40010c08)

enum {
    external_on    = 1u << 16,
    external_ready = 1u << 17,
    pll_on         = 1u << 24,
    pll_ready      = 1u << 25,
    misc3_reset    = 13,
    post_pll_bit   = 1u << 6,
    auto_step      = 3u << 4,
    gpio_clocks    =    12,
    polls          =  4096,
    settle_ticks   = 16384,
};

// 8 MHz HEXT x27, undivided AHB, both APBs /2. USB stays gated.
static const uint32_t profile = 0xa869e400u;

static int quiet(void)
{
    if (AHB != 0x14 || APB1 || (SYSTICK & 3) || MISC1)
        return 0;
    for (unsigned int i = 0; i < 3; i++)
        if (REG(0xe000e100 + i * 4) || REG(0xe000e200 + i * 4))
            return 0;
    return 1;
}

static int inputs(void)
{
    // Full SWJ reset state on this V4.1. PA13..15 and PB4 are pulled
    // inputs (8), all other fields are floating inputs (4). Read only.
    return REG(0x40010800) == 0x44444444 && REG(0x40010804) == 0x88844444u
        && REG(0x40010c00) == 0x44484444 && REG(0x40010c04) == 0x44444444;
}

static int locked(void)
{
    return (SOURCE & ~0xff00u) == (0x83 | external_on | external_ready | pll_on | pll_ready);
}

// RM 2.07 section 4.3.14 reserves bit 6. This V4.1 reads 0x4d after
// switching to PLL. Keep both writes and all pre-switch checks exact.
static int post_pll_misc3_ok(void)
{
    return (MISC3 & ~(uint32_t)post_pll_bit) == misc3_reset;
}

#ifdef MW_CLOCK_LOSS_REPLAY
// RM 2.06 §§4.3.1–3. Arm only after watchdog admission. No automatic
// switch back to HEXT, even if the oscillator later looks ready.
#define CLOCK_FLAGS REG(0x40021008)
enum { detector = 1u << 19, failure = 1u << 7 };

static int monitored(void)
{
    uint32_t flags = CLOCK_FLAGS;
    return (SOURCE & ~0xff00u) ==
        (0x83 | external_on | external_ready | pll_on | pll_ready | detector)
        && !(flags & failure);
}

int arm_clock_monitor(void)
{
    if (!locked() || CONFIG != (profile | 10) || (CLOCK_FLAGS & failure))
        return 0;
    SOURCE |= detector;
    __asm__ volatile("dsb; isb" ::: "memory");
    return monitored();
}
#else
#define monitored locked
#endif

static int ready_inputs(void)
{
    return CONFIG == (profile | 10) && post_pll_misc3_ok()
        && APB2 == gpio_clocks && quiet() && inputs();
}

int sampler_clock_ready(void)
{
    return monitored() && ready_inputs();
}

#ifdef MW_SELECT_REPLAY
// The select fixture checks the two output mode words separately.
int selection_clock_ready(void)
{
    return monitored() && CONFIG == (profile | 10) && post_pll_misc3_ok()
        && APB2 == gpio_clocks && quiet()
        && REG(0x40010804) == 0x88844444u && REG(0x40010c00) == 0x44484444;
}
#endif

static int wait_source(uint32_t ready)
{
    for (unsigned int i = 0; i < polls; i++)
        if (SOURCE & ready)
            return 1;
    return 0;
}

int start_sampler_clock(uint32_t history)
{
    uint32_t source = SOURCE;
    if ((history != 0x0c000000 && history != 0x1c000000)
        || (source & ~0xff00u) != 0x83 || CONFIG || MISC3 != misc3_reset
        || DEBUG || APB2 || !quiet())
        return 0;

    SOURCE = source | external_on;
    if (!wait_source(external_ready))
        return 0;

    // Match the stock settling interval at reset clock. Reject loss of HEXT.
    source |= external_on | external_ready;
    for (unsigned int i = 0; i < settle_ticks; i++)
        if (SOURCE != source)
            return 0;

    CONFIG = profile;
    if (CONFIG != profile || SOURCE != source)
        return 0;
    SOURCE = source | pll_on;
    if (!wait_source(pll_ready) || !locked() || !quiet() || APB2)
        return 0;

    // AT32F403A RM 2.06 section 4.1.5. No polling before the 20 NOPs.
    MISC3 = misc3_reset | auto_step;
    if (MISC3 != (misc3_reset | auto_step) || CONFIG != profile || !locked())
        return 0;
    CONFIG = profile | 2;
    __asm__ volatile(".rept 20\n nop\n .endr" ::: "memory");
    for (unsigned int i = 0; i < polls; i++) {
        if (CONFIG != (profile | 10))
            continue;
        MISC3 = misc3_reset;
        if (!post_pll_misc3_ok() || !locked() || APB2 || !quiet() || HISTORY != history)
            return 0;
        APB2 = gpio_clocks;
        __asm__ volatile("dsb; isb" ::: "memory");
#ifdef MW_CLOCK_LOSS_REPLAY
        if (!locked() || !ready_inputs())
            return 0;
        return (PORT_A & 0x1a) == 0x1a && (PORT_B & 0x2c0) == 0x2c0;
#else
        return sampler_clock_ready() && (PORT_A & 0x1a) == 0x1a && (PORT_B & 0x2c0) == 0x2c0;
#endif
    }
    return 0;
}
