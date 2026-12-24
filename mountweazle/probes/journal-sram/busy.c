// SPDX-License-Identifier: MIT
// Detached, exclusive-owner emulation only. Never issue a flash command.
extern const unsigned long journal_vectors[];

// Private maintenance boot only. These are independent facts supplied by
// the owner, never inferred from silence on the bus or a closed USB port.
enum grant {
    detached     =  1,
    dma_drained  =  2,
    flux_stopped =  4,
    settings     =  8,
    journal      = 16,
    quiet        = detached | dma_drained | flux_stopped,
};

enum watchdog {
    start_wdt = 0xcccc,
    feed_wdt  = 0xaaaa,
    max_count =  0xfff,
};

// Consumed once under PRIMASK. No path from this probe back to a running
// USB session. Even successful maintenance requires a separate reset.
static volatile uint32_t claimed;

#define WATCHDOG_FLAGS (RCC_CSR_IWDGRSTF | RCC_CSR_WWDGRSTF)

uint32_t mw_watchdog_reset(void)
{
    return rcc->csr & WATCHDOG_FLAGS;
}

enum outcome {
    rejected = 1,
    expired  = 2,
    faulted  = 4,
    missing  = 8,
};

#define WINDOW __attribute__((section(".journal_window"), __noinline__))

// Both callers enter masked. Only the single-operation control restores
// the interrupt state. A detached transaction must terminate in reset.
static WINDOW unsigned int claim(uint32_t grant)
{
    if ((grant != (quiet | settings) && grant != (quiet | journal))
        || claimed || (rcc->csr & WATCHDOG_FLAGS)
        || (rcc->ahbenr & (RCC_AHBENR_DMA1EN | RCC_AHBENR_DMA2EN))
        || (rcc->apb1enr & RCC_APB1ENR_USBEN)
        || iwdg->sr || iwdg->pr || iwdg->rlr != max_count) {
        return rejected;
    }

    claimed   = grant;
    scb->vtor = (uint32_t)journal_vectors;
    cpu_sync();

    // Emulator MMIO only. Use reset divider and reload. No refresh here
    // or in the wait, even if SysTick and the flash controller both stall.
    iwdg->kr = start_wdt;
    cpu_sync();
    return 0;
}

static WINDOW unsigned int wait_idle(uint32_t ticks, uint32_t polls)
{
    uint32_t result, last, status;

    status = flash->sr;
    if (status & FLASH_SR_BSY) {
        while (flash->sr & FLASH_SR_BSY)
            cpu_relax();
        return rejected;
    }
    if (status & (FLASH_SR_PGERR | FLASH_SR_WRPRTERR | FLASH_SR_EOP))
        return rejected;

    result = 0;
    last   = stk_now();
    asm volatile (".global mw_busy_launch\nmw_busy_launch: nop" ::: "memory");

    do {
        uint32_t now, elapsed;

        status  = flash->sr;
        now     = stk_now();
        elapsed = stk_diff(last, now);
        last    = now;

        if (status & (FLASH_SR_PGERR | FLASH_SR_WRPRTERR))
            result |= faulted;

        // A missed deadline invalidates success, never the SRAM fence.
        // A separate poll limit catches a stopped SysTick.
        if (!(result & expired)) {
            if (elapsed >= ticks || !--polls)
                result |= expired;
            else
                ticks -= elapsed;
        }
    } while (status & FLASH_SR_BSY);

    if (!(status & FLASH_SR_EOP))
        result |= missing;
    return result;
}

WINDOW unsigned int mw_busy_trial(uint32_t ticks, uint32_t polls, uint32_t grant)
{
    uint32_t flags, vectors, result;

    if (!ticks || !polls)
        return rejected;

    IRQ_global_save(flags);
    vectors = scb->vtor;
    result  = claim(grant);
    if (!result) {
        result    = wait_idle(ticks, polls);
        scb->vtor = vectors;
        cpu_sync();
    }
    IRQ_global_restore(flags);
    return result;
}

// All hardware registers below are supplied by the isolated emulator.
// A missed software deadline or failed reset must never resume USB.
static WINDOW __attribute__((noreturn)) void await_watchdog(void)
{
    for (;;)
        cpu_relax();
}

WINDOW unsigned int mw_maintenance_begin(uint32_t grant)
{
    uint32_t flags;
    IRQ_global_save(flags);
    if (claim(grant)) {
        IRQ_global_restore(flags);
        return rejected;
    }
    if (flash->sr & (FLASH_SR_BSY | FLASH_SR_PGERR | FLASH_SR_WRPRTERR | FLASH_SR_EOP))
        await_watchdog();
    return 0;
}

// Synthetic operation budgets, not physical erase/program specifications.
// The Rust medium supplies either a whole blank page or one programmed
// halfword. Check the actual bytes after idle before funding more work.
WINDOW void mw_maintenance_check(const volatile uint8_t *bytes,
                                 uint32_t length, uint32_t value)
{
    enum { ticks = 10, polls = 8, page_bytes = 2048, halfword = 2 };
    uint32_t index;

    if (!claimed || wait_idle(ticks, polls))
        await_watchdog();
    if (length == page_bytes) {
        for (index = 0; index < page_bytes; index++)
            if (bytes[index] != 0xff)
                await_watchdog();
    } else if (length != halfword || bytes[0] != (uint8_t)value
               || bytes[1] != (uint8_t)(value >> 8)) {
        await_watchdog();
    }
    iwdg->kr = feed_wdt;
}

WINDOW __attribute__((noreturn)) void mw_maintenance_exit(uint32_t verified)
{
    if (verified && claimed && !(flash->sr & (FLASH_SR_BSY | FLASH_SR_PGERR | FLASH_SR_WRPRTERR))) {
        cpu_sync();
        scb->aircr = SCB_AIRCR_VECTKEY | SCB_AIRCR_SYSRESETREQ;
        cpu_sync();
    }
    await_watchdog();
}
