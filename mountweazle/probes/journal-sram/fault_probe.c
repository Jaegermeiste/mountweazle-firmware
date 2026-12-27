// SPDX-License-Identifier: MIT
// Isolated, privileged SRAM control. No USB, DMA, motors or flash controller.
// Only a reset may hand off this image. Never return through a damaged frame.
#include <stdint.h>

#define REG(addr) (*(volatile uint32_t *)(addr))
#define MPU_TYPE REG(0xe000ed90)
#define MPU_CTRL REG(0xe000ed94)
#define MPU_RNR  REG(0xe000ed98)
#define MPU_RBAR REG(0xe000ed9c)
#define MPU_RASR REG(0xe000eda0)
#define VTOR     REG(0xe000ed08)
#define SHCSR    REG(0xe000ed24)
#define CLK      REG(0x40021000)
#define CLKINT   REG(0x40021008)
#define REPORT   REG(0x20025900)

enum {
    crystal_ready    = 1u << 17,
    detector         = 1u << 19,
    failure          = 1u << 7,
    acknowledge      = 1u << 23,
    enables          = 31u << 8,
    irq_guard        = 0x200277c0,
    thread_guard     = 0x200267c0,
    // XN, AP=0, normal non-cacheable memory, 64 bytes, enabled.
    guard_attributes = (1u << 28) | (1u << 19) | (5u << 1) | 1u,
};

static inline void sync_barriers(void)
{
    __asm__ volatile("dsb; isb" ::: "memory");
}

__attribute__((noreturn)) void stop_fault(uint32_t reason)
{
    uint32_t flags = CLKINT;

    if (flags & failure)
        CLKINT = (flags & enables) | acknowledge;

    // Commit the cause last. Do not dereference MSP, PSP or the fault address.
    REG(0x20025904) = REG(0xe000ed28);
    REG(0x20025908) = REG(0xe000ed2c);
    REG(0x2002590c) = flags;
    REG(0x20025910) = REG(0xe000ed34);
    REPORT          = reason;
    sync_barriers();
    REG(0xe000ed0c) = 0x05fa0004 | (REG(0xe000ed0c) & 0x700);
    sync_barriers();
    for (;;)
        __asm__ volatile("wfi");
}

// Use a dedicated 1 KiB emergency stack below the IRQ guard before any C.
__attribute__((naked, noreturn)) void exception_entry(void)
{
    __asm__ volatile("cpsid i\n"
                     "ldr r1, =0x200277c0\n"
                     "msr msp, r1\n"
                     "mrs r0, ipsr\n"
                     "b stop_fault");
}

extern const uintptr_t vectors[128];

static int install_guard(unsigned int region, uint32_t address)
{
    MPU_RNR  = region;
    MPU_RBAR = address;
    MPU_RASR = guard_attributes;
    return (MPU_RBAR & ~63u) == address && MPU_RASR == guard_attributes;
}

// Exclusive cold control only. Never replace active or dormant owned regions.
unsigned int protect_stacks(void)
{
    unsigned int regions = (MPU_TYPE >> 8) & 255u;
    unsigned int prior = MPU_RNR;

    if (regions < 2 || regions > 8 || MPU_CTRL || VTOR != (uintptr_t)vectors)
        return 0;

    for (unsigned int index = 0; index < regions; ++index) {
        MPU_RNR = index;
        if (MPU_RASR || (MPU_RBAR & ~31u)) {
            MPU_RNR = prior;
            return 0;
        }
    }

    if (!install_guard(0, thread_guard) || !install_guard(1, irq_guard))
        stop_fault(0x81);

    MPU_RNR  =  prior;
    SHCSR    |= 1u << 16;
    MPU_CTRL =  5;
    sync_barriers();
    return MPU_CTRL == 5 && (SHCSR & (1u << 16));
}

unsigned int arm_detector(void)
{
    if (VTOR != (uintptr_t)vectors || (CLKINT & failure)
        || (CLK & (detector | crystal_ready)) != crystal_ready)
        return 0;

    CLK |= detector;
    sync_barriers();
    return (CLK & (detector | crystal_ready)) == (detector | crystal_ready)
        && !(CLKINT & failure);
}

__attribute__((noreturn)) void fault_start(void)
{
    VTOR = (uintptr_t)vectors;
    sync_barriers();
    REPORT = 0;

    if (!protect_stacks() || !arm_detector())
        stop_fault(0x80);

    // Change stacks only in this terminal path. Nothing may return to
    // the MSP frame. The emergency stack is disjoint from both work stacks.
    __asm__ volatile("ldr r0, =0x200273c0\n"
                     "msr psp, r0\n"
                     "movs r0, #2\n"
                     "msr control, r0\n"
                     "isb" ::: "r0", "memory");
    REPORT = 0x100;
    for (;;)
        __asm__ volatile("wfi");
}

// The timing-only entry never arms the MPU or clock detector. Results end
// below the first guard. The final status is published after the last sample.
struct sample {
    uint32_t capabilities, overhead, software, peripheral, checksum;
};

extern unsigned int measure_crc(unsigned int, unsigned int, unsigned int, struct sample *);

__attribute__((noreturn)) void timing_start(void)
{
    static const uint16_t  lengths[] = {64, 65, 66, 67, 128, 512, 2042, 2048};
    volatile uint8_t      *input = (volatile uint8_t *)0x20025000;
    struct sample         *results = (struct sample *)0x20026000;
    unsigned int           count = 0;
    unsigned int           status = 0;

    _Static_assert(96 * sizeof(struct sample) <= thread_guard - 0x20026000, "sample overflow");
    __asm__ volatile("cpsid i" ::: "memory");
    VTOR = (uintptr_t)vectors;
    sync_barriers();
    REPORT          = 0;
    REG(0x20025904) = 0;

    for (unsigned int index = 0; index < 2051; ++index)
        input[index] = (uint8_t)(index * 37 + 11);

    for (unsigned int repeat = 0; repeat < 3; ++repeat) {
        for (unsigned int index = 0; index < sizeof(lengths) / sizeof(lengths[0]); ++index) {
            for (unsigned int mode = 0; mode < 4; ++mode) {
                status = measure_crc(lengths[index], mode >> 1, mode & 1, results + count);
                if (status)
                    goto finished;
                REG(0x20025904) = ++count;
            }
        }
    }

finished:
    sync_barriers();
    REPORT = 0x43524300u | status;
    for (;;)
        __asm__ volatile("wfi");
}

__attribute__((section(".vectors"), aligned(512)))
const uintptr_t vectors[128] = {
    [0] = 0x20028000,
    [1] = (uintptr_t)timing_start,
    [2 ... 127] = (uintptr_t)exception_entry,
};
