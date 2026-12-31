// SPDX-License-Identifier: MIT
// Standalone SRAM reset fixture. No stock startup, flash copy or USB.
#if !defined(MW_MODEL_BANK) && !defined(MW_PHYSICAL_BANK)
#define MW_SRAM_ONLY 1
#endif
#include "board_store.c"

unsigned int flash_kb, sysclk_mhz, FLASH_PAGE_SIZE, at32f4_series;

enum { vector_count = 128 };

_Static_assert(nor_base + store_pages * page_bytes == 0x20026000, "shadow end");
_Static_assert(sizeof(struct board_permit) == page_bytes + 48,    "permit ABI");

// Distinguish a rejected request from an unexpected exception. Neither
// can resume a previous application or fall through to another vector.
static __attribute__((__noinline__, __noreturn__)) void unexpected_exception(void)
{
    for (;;)
        asm volatile ("bkpt #1");
}

static __attribute__((__noinline__, __noreturn__)) void request_denied(void)
{
    for (;;)
        asm volatile ("bkpt #2");
}

void maintenance_reset(STARTUP_ARGS);
void maintenance_reset(STARTUP_ARGS)
{
    asm volatile ("cpsid i" ::: "memory");
    scb->vtor = (uint32_t)journal_vectors;
    cpu_sync();
#ifdef MW_CAUGHT_REPLAY
    mw_board_start(operation, inverse, history, owners);
#else
    mw_board_start();
#endif
    request_denied();
}

__attribute__((section(".journal_vectors")))
const unsigned long journal_vectors[vector_count] = {
    [0]                     = (unsigned long)_thread_stacktop,
    [1]                     = (unsigned long)maintenance_reset,
    [2 ... vector_count-1] = (unsigned long)unexpected_exception,
};
