// SPDX-License-Identifier: MIT
// Detached, exclusive-owner emulation only. Never issue a flash command.
extern const unsigned long journal_vectors[];

enum outcome {
    rejected = 1,
    expired  = 2,
    faulted  = 4,
    missing  = 8,
};

// The emulator asserts BSY at the launch marker. The caller must already
// own an idle controller. Never adopt an operation left by another owner.
__attribute__((section(".journal_window"), __noinline__))
unsigned int mw_busy_trial(uint32_t ticks, uint32_t polls)
{
    uint32_t flags;
    uint32_t result = rejected;
    uint32_t status;
    uint32_t last;
    uint32_t vectors;

    if (!ticks || !polls)
        return rejected;

    IRQ_global_save(flags);
    vectors   = scb->vtor;
    scb->vtor = (uint32_t)journal_vectors;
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
