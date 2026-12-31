// SPDX-License-Identifier: MIT
// Dedicated, separately pinned bank image. No settings or single-event grants.
#define MW_BATCH          1
#define MW_CAUGHT_REPLAY  1
#define MW_PHYSICAL_BANK  1
#define mw_store_maintain mw_batch
#include "maintenance_sram.c"

// Reconcile the whole store before allowing even a synthetic report to
// retire. The common exit gate repeats the comparison after retirement.
unsigned int mw_archive_readback(void);
unsigned int mw_archive_readback(void)
{
    const volatile uint32_t *snapshot = (const volatile uint32_t *)nor_base;
    const volatile uint32_t *storage  = (const volatile uint32_t *)store_address;
    if (!claimed || !bound_page(admitted_page) || next_offset != page_bytes
        || !maintenance_ready() || BANK->cr != FLASH_CR_LOCK || BANK->sr)
        return 0;
    for (unsigned int i = 0; i < store_pages * page_bytes / sizeof(uint32_t); i++)
        if (snapshot[i] != storage[i])
            return 0;
    return 1;
}
