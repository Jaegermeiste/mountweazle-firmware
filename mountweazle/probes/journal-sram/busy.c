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

// The emulator asserts BSY at the launch marker. The caller must already
// own an idle controller. Never adopt an operation left by another owner.
__attribute__((section(".journal_window"), __noinline__))
unsigned int mw_busy_trial(uint32_t ticks, uint32_t polls, uint32_t grant)
{
    uint32_t flags;
    uint32_t result = rejected;
    uint32_t status;
    uint32_t last;
    uint32_t vectors;

    if (!ticks || !polls)
        return rejected;

    IRQ_global_save(flags);
    if ((grant != (quiet | settings) && grant != (quiet | journal))
        || claimed || (rcc->csr & WATCHDOG_FLAGS)
        || (rcc->ahbenr & (RCC_AHBENR_DMA1EN | RCC_AHBENR_DMA2EN))
        || (rcc->apb1enr & RCC_APB1ENR_USBEN)
        || iwdg->sr || iwdg->pr || iwdg->rlr != max_count) {
        IRQ_global_restore(flags);
        return rejected;
    }

    claimed   = grant;
    vectors   = scb->vtor;
    scb->vtor = (uint32_t)journal_vectors;
    cpu_sync();

    // Emulator MMIO only. Use reset divider and reload. No refresh here
    // or in the wait, even if SysTick and the flash controller both stall.
    iwdg->kr = start_wdt;
    cpu_sync();
    status = flash->sr;
    if (status & FLASH_SR_BSY) {
        while (flash->sr & FLASH_SR_BSY)
            cpu_relax();
    } else if (!(status & (FLASH_SR_PGERR | FLASH_SR_WRPRTERR | FLASH_SR_EOP))) {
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
    }

    scb->vtor = vectors;
    cpu_sync();
    IRQ_global_restore(flags);
    return result;
}
