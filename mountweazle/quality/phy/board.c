// SPDX-License-Identifier: MIT
// Private AT32F403A emulator link. The monitor supplies the profile,
// empty synthetic disks and jobs. No flash or drive output operations.
#include <stdint.h>

#ifndef MW_RESET_REPLAY
#error "Emulator only"
#endif

#define REG(a) (*(volatile uint32_t *)(a))
#define CRM(n) REG(0x40021000u + (n))
#define ACC(n) REG(0x40015800u + (n))
#define USBD    ((volatile uint32_t *)0x40005c00u)
// AT32F403A CRM_MISC1.USBBUFS. EP6 and EP7 extend past the default
// 512-byte bank. Keep CAN clocks off and verify the expanded map first.
#define PMA     ((volatile uint32_t *)0x40007800u)
#define USB_MAP ((1u << 25) | (1u << 24))
#define CNTR    USBD[16]
#define ISTR    USBD[17]
#define DADDR   USBD[19]
#define BTABLE  USBD[20]
#define VTOR    REG(0xe000ed08u)
#define ISER    REG(0xe000e100u)
#define ISPR    REG(0xe000e200u)
#define ICER    REG(0xe000e180u)
#define IPR20   (*(volatile uint8_t *)0xe000e414u)
#define VECTORS ((uint32_t)(uintptr_t)_vectors)

extern const uint32_t    _vectors[];
extern volatile uint32_t _control[8];

enum {
    usb_irq  = 1u << 20,
    sources  = 0xc400,
    reset    =  0x400,
    core_on  =   0x80,
    idle     =  0x900, // Suspend and lost SOF with the cable out.
    frames   = 0x1b00, // Also wakeup and SOF during bus reset.
    usb_gate = 1u << 23,
    acc_gate = 1u << 22,
    marker   = 0x4d325553u,
};

extern int start_sampler_clock(uint32_t history);
extern uint32_t matrix_entry(uint32_t ufi);
#ifdef MW_PRIVATE_SRAM
#if !defined(MW_TIMED_SRAM) || MW_PRIVATE_SRAM != 0x12090001u
#error "private identity requires the timed SRAM replay and exact test pair"
#endif
#define FACTORY_UID ((volatile const uint32_t *)0x1ffff7e8u)
extern uint32_t mw_private_bind(uint32_t fixture, uint32_t uid0, uint32_t uid1, uint32_t uid2);
#endif
extern uint32_t mw_split_attach(uint32_t fixture);
extern uint32_t mw_split_bus_reset(uint32_t fixture, uint32_t log,
                                   volatile uint32_t *words, volatile uint32_t *usb);
extern uint32_t _scheduled_arena_peak, _scheduled_irq_token;
extern uint32_t _thread_guard[], _irq_stacktop[];

static void barrier(void)
{
    __asm__ volatile("dsb; isb" ::: "memory");
}

#ifdef MW_TIMED_SRAM
#include "board_time.h"
#endif

// Follow the pinned 216 MHz stock HICK USB and SOF calibration setup.
// A valid PLL alone does not establish a 48 MHz USB clock.
static int clocks_ok(void)
{
    return (CRM(0) & ~0xff00u) == 0x03030083 && CRM(4) == 0xa869e40au
        && CRM(0x30) == USB_MAP && (CRM(0x54) & ~0x40u) == 0x10d
        && CRM(0x18) == (acc_gate | 12) && CRM(0x1c) == usb_gate
        && CRM(0x5c) == 0 && ACC(4) == 3
        && ACC(12) == 7990 && ACC(16) == 8000 && ACC(20) == 8010;
}

static void settle(void)
{
    // At least 10 us of NOPs at 216 MHz after each power/reset change.
    for (unsigned i = 0; i < 2160; ++i)
        __asm__ volatile("nop");
}

// RM 2.06 §24.5.3. Acknowledge only sampled flags while disarmed.
// Preserve late events. A second RESET must still fail the bank checks.
static int prepare_status(int startup)
{
    if (ISER || CNTR || DADDR != (startup ? 0 : core_on))
        return 0;
    uint32_t status = ISTR;
    uint32_t allowed = startup ? idle : frames;
    if ((status & ~(allowed | reset)) || (!startup && !(status & reset)))
        return 0;
    if (status)
        ISTR = (uint16_t)~status;
    return !(ISTR & ~idle);
}

#ifdef MW_TIMED_SRAM
// First host reset only. Capture the actual comparison before any logging.
// A delayed sample is diagnostic only. Never repeat a toggle write.
extern volatile uint32_t _ep0_trace[8];

static int start_ep0(uint32_t expected)
{
    uint32_t before = ISTR;
    if (before & ~idle)
        return 0;
    USBD[0] = expected;
    uint32_t first  = USBD[0];
    uint32_t after  = ISTR;
    uint32_t second = USBD[0];
    if (first != expected || second != expected)
        settle();
    uint32_t last   = USBD[0];
    uint32_t status = ISTR;

    _ep0_trace[1] = before;
    _ep0_trace[2] = expected;
    _ep0_trace[3] = first;
    _ep0_trace[4] = after;
    _ep0_trace[5] = second;
    _ep0_trace[6] = last;
    _ep0_trace[7] = status;
    _ep0_trace[0] = 0x45503031u;
    return first == expected && second == expected && last == expected
        && !((after | status) & ~idle);
}
#endif

static int banks(int startup)
{
    static const uint16_t table[32] = {
        [0] = 64, [2] = 128, [3] = 0x8400, [4] = 192,
        [10] = 208, [11] = 0x8400, [12] = 272, [16] = 336,
        [22] = 400, [23] = 0x8400, [24] = 464, [30] = 528, [31] = 0x8400,
    };
    static const uint16_t endpoints[8] = {
        0x3220, 0x621, 0x2002, 0x23, 0x24, 0x2005, 0x26, 0x2007,
    };
    if (CNTR || DADDR != (startup ? 0 : core_on) || (ISTR & ~idle))
        return 0;
    BTABLE = 0;
    for (unsigned i = 0; i < 32; ++i)
        PMA[i] = table[i];
    for (unsigned i = 0; i < 32; ++i)
        if ((uint16_t)PMA[i] != table[i])
            return 0;
    for (unsigned i = 0; i < 8; ++i) {
        // Only from peripheral reset. STAT and DTOG toggle on a one.
        if (USBD[i])
            return 0;
        // Prepare PMA at boot, but never toggle an endpoint before host reset.
        if (startup)
            continue;
#ifdef MW_TIMED_SRAM
        if (!i && !_ep0_trace[0]) {
            if (!start_ep0(endpoints[0]))
                return 0;
            continue;
        }
#endif
        USBD[i] = endpoints[i];
        if (USBD[i] != endpoints[i])
            return 0;
    }
    return !BTABLE && !(ISTR & ~idle);
}

uint32_t board_start(void)
{
    uint32_t profile = _control[6];
    if (_control[7] != marker || profile > 1 || CRM(0x5c)
        || !start_sampler_clock(CRM(0x24)))
        return 0;
    VTOR = VECTORS;
    // Match stock USB priority 6 on the four implemented priority bits.
    IPR20 = 6u << 4;
    barrier();
    if (VTOR != VECTORS || IPR20 != 0x60)
        return 0;

    for (uintptr_t p = (uintptr_t)_thread_guard; p < (uintptr_t)_irq_stacktop; p += 4)
        REG(p) = 0xa55ac33cu;
    _scheduled_irq_token  = 0;
    _scheduled_arena_peak = 0;
    uint32_t fixture = matrix_entry(profile);
    if (!fixture)
        return 0;
#ifdef MW_PRIVATE_SRAM
    if (!mw_private_bind(fixture, FACTORY_UID[0], FACTORY_UID[1], FACTORY_UID[2]))
        return 0;
#endif
    if (!mw_split_attach(fixture))
        return 0;

    CRM(0x30) =  USB_MAP;
    CRM(0x54) =  0x10d;
    CRM(0x18) |= acc_gate;
    if (CRM(0x18) != (acc_gate | 12))
        return 0;
    ACC(12)   = 7990;
    ACC(16)   = 8000;
    ACC(20)   = 8010;
    ACC(4)    =    3;
    CRM(0x1c) = usb_gate;
    if (!clocks_ok() || CNTR != 3)
        return 0;
    CNTR = 1;
    settle();
    if (CNTR != 1)
        return 0;
    CNTR = 0;
    settle();
#ifdef MW_TIMED_SRAM
    _ep0_trace[0] = 0;
#ifdef MW_PRIVATE_SRAM
    extern volatile uint32_t _bot_trace[32];
    for (unsigned i = 0; i < 32; ++i)
        _bot_trace[i] = 0;
#endif
    if (!timer_start())
        return 0;
#endif
    if (!prepare_status(1) || !banks(1))
        return 0;

    // RM 2.06 §§24.3.1–2. Enable address zero before interrupt delivery.
    DADDR = core_on;
    if (DADDR == core_on)
        return fixture;
    DADDR = 0;
    return 0;
}

int board_enable(void)
{
    if (!clocks_ok() || VTOR != VECTORS || IPR20 != 0x60 || ISER || ISPR
        || _scheduled_irq_token || CNTR || (ISTR & ~idle) || DADDR != core_on || BTABLE)
        goto stop;
    CNTR = sources;
    if (CNTR == sources) {
        ISER = usb_irq;
        barrier();
        if (ISER == usb_irq && !ISPR && !(ISTR & ~idle) && DADDR == core_on)
            return 1;
    }
    ICER = usb_irq;
stop:
    CNTR  = 0;
    DADDR = 0;
    barrier();
    return 0;
}

// The foreground has already withdrawn the job and gated the interrupt.
// Only a clean USB bus reset permits re-entry. Leave other faults latched.
int board_drain(uint32_t fixture, uint32_t log)
{
    if (!ISER && !CNTR && clocks_ok() && (ISTR & reset)) {
        DADDR = core_on;
        if (prepare_status(0)) {
            REG(0xe000e280u) = usb_irq;
            barrier();
            if (banks(0) && mw_split_bus_reset(fixture, log, PMA, USBD))
                return 1;
        }
    }
    DADDR = 0;
    barrier();
    return 0;
}
