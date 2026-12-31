// SPDX-License-Identifier: MIT
// Private AT32F403ACCT7 board binding. Used by the ARM bank replay and
// pinned SRAM-only fixtures. No change to stock reset vectors or boot.
#define MW_BOARD_REPLAY 1
#include "busy.c"

enum {
    part_id      = 0x70050242,
    identity     = 0xe0042000,
    density      = 0x1ffff7e0,
    unique_id    = 0x1ffff7e8,
    extended     = 0x1ffff810,
    irq_enabled  = 0xe000e100,
    irq_pending  = 0xe000e200,
    irq_banks    =      3,
    ready_limit  = 100000,
    settle_ticks =  16384,
    task_bytes   = 5 * sizeof(uint32_t) + page_bytes,
    request      = mailbox + task_bytes,
};

_Static_assert(FLASH_BASE == 0x40022000, "bank one register layout");
_Static_assert(request + task_bytes <= nor_base && nor_base <= 0x20018000, "base SRAM");
_Static_assert(nor_base + store_pages * page_bytes <= 0x20028000, "detached stream scratch");

// Deny by construction. Only the trusted supervisor supplies the fixture
// before sealing the read-only image. Neither retained RAM nor USB can populate it.
struct board_permit {
    uint32_t             uid[3];
    struct startup_offer offer;
};
const struct board_permit mw_board_permit = { 0 };

extern unsigned char mw_split_buffers[], mw_log_storage[];
extern void journal_copy_window(void);
extern uint32_t mw_store_maintain(void *, void *, void *, void *);

static unsigned int wait_bits(volatile uint32_t *reg, uint32_t mask, uint32_t expected)
{
    for (unsigned int poll = 0; poll < ready_limit; poll++)
        if ((*reg & mask) == expected)
            return 1;
    return 0;
}

static unsigned int detached_reset(void)
{
    const volatile uint32_t *enabled = (const volatile uint32_t *)irq_enabled;
    const volatile uint32_t *pending = (const volatile uint32_t *)irq_pending;

#ifdef MW_CAUGHT_REPLAY
    const uint32_t expected_reset = caught_history;
#else
    const uint32_t expected_reset = RCC_CSR_SFTRSTF;
#endif
    if ((rcc->csr & reset_mask) != expected_reset || BANK->sr
        || BANK->cr != FLASH_CR_LOCK || rcc->apb1enr || rcc->apb2enr
        || (rcc->ahbenr & (RCC_AHBENR_DMA1EN | RCC_AHBENR_DMA2EN))
        || (stk->ctrl & (STK_CTRL_ENABLE | STK_CTRL_TICKINT))
        || iwdg->sr || iwdg->pr || iwdg->rlr != max_count
        || rcc->cfgr || (*RCC_MISC2 & RCC_MISC2_AUTOSTEP_EN)
        || (rcc->cr & (ready_sources | RCC_CR_HSEBYP | RCC_CR_HSION | RCC_CR_HSIRDY))
           != (RCC_CR_HSION | RCC_CR_HSIRDY))
        return 0;

    for (unsigned int i = 0; i < irq_banks; i++)
        if (enabled[i] || pending[i])
            return 0;

    return 1;
}

// Never inherit the stock 216 MHz configuration or discard a warning.
static unsigned int start_clock(void)
{
    rcc->apb1enr = RCC_APB1ENR_PWREN;
    cpu_sync();
    if (pwr->cr || ((exti->imr | exti->rtsr | exti->ftsr | exti->pr) & warning_line))
        return 0;

    pwr->cr    =  pvm_enabled_high;
    exti->rtsr |= warning_line;
    exti->ftsr |= warning_line;
    exti->imr  |= warning_line;
    rcc->cr    |= RCC_CR_HSEON;
    if (!wait_bits(&rcc->cr, RCC_CR_HSERDY, RCC_CR_HSERDY))
        return 0;

    // At least 2 ms at reset HICK. Sample throughout the settling interval.
    for (unsigned int i = 0; i < settle_ticks; i++)
        if ((pwr->csr & pvm_low) || (exti->pr & warning_line))
            return 0;

    rcc->cfgr =  clock_profile & ~(RCC_CFGR_SW_PLL | RCC_CFGR_SWS_MASK);
    rcc->cr   |= RCC_CR_PLLON;
    if (!wait_bits(&rcc->cr, RCC_CR_PLLRDY, RCC_CR_PLLRDY))
        return 0;

    *RCC_MISC2 |= RCC_MISC2_AUTOSTEP_EN;
    rcc->cfgr  |= RCC_CFGR_SW_PLL;
    if (!wait_bits(&rcc->cfgr, RCC_CFGR_SWS_MASK, RCC_CFGR_SWS_PLL))
        return 0;

    *RCC_MISC2 &= ~RCC_MISC2_AUTOSTEP_EN;
    SYSCLK_MHZ =  maintenance_mhz;
    stk->load  =  STK_MASK;
    stk->val   =  0;
    stk->ctrl  =  STK_CTRL_ENABLE;
    cpu_sync();
    return maintenance_ready();
}

// Dedicated reset entry with an initialized thread stack, before any stock
// peripheral startup. Only the replay harness calls this entry. A refusal
// returns to the harness masked and must never fall through to USB.
// The bank replay and supervised shadow have distinct ABIs. R0-R3 come
// from its independent reset observer, never from the retained mailbox.
// The inert SRAM control has no physical issuer or new launch authority.
#ifdef MW_CAUGHT_REPLAY
#define STARTUP_ARGS uint32_t operation, uint32_t inverse, uint32_t history, uint32_t owners
#elif defined(MW_SRAM_ONLY)
#define STARTUP_ARGS void
#else
#define STARTUP_ARGS uint32_t previous, uint32_t history, uint32_t current, uint32_t owners
#endif

uint32_t mw_board_start(STARTUP_ARGS);
uint32_t mw_board_start(STARTUP_ARGS)
{
    const volatile uint32_t            *uid = (const volatile uint32_t *)unique_id;
    const volatile struct board_permit *permit = &mw_board_permit;
#if !defined(MW_SRAM_ONLY) || defined(MW_OBSERVE)
    const volatile uint32_t            *src = (const volatile uint32_t *)store_address;
#endif
    uint32_t                           *shadow = (uint32_t *)nor_base;
#ifdef MW_CAUGHT_REPLAY
    const uint32_t pin_power = RCC_CSR_PINRSTF | RCC_CSR_PORRSTF;
#endif

    asm volatile ("cpsid i" ::: "memory");
    // Take the retained token before any refusal. A second boot must not
    // inherit an intact grant even when the first clock transition failed.
    *(volatile uint32_t *)request = *(volatile uint32_t *)mailbox;
    *(volatile uint32_t *)mailbox = 0;
    cpu_sync();
#if !defined(MW_SRAM_ONLY) && !defined(MW_CAUGHT_REPLAY)
    // Consume the token even if the prior boot was interrupted. Require
    // two distinct consecutive observations and forbid counter wrap.
    if (!previous || !current || current != previous + 1
        || (history & reset_mask) != RCC_CSR_SFTRSTF || owners != quiet
        || current != permit->offer.boot_id || current != permit->offer.plan.boot_id
        || current != *(volatile uint32_t *)(mailbox + 2 * sizeof(uint32_t)))
        return rejected;

    memcpy(_sdat, _ldat, _edat - _sdat);
#endif
    memset(_sbss, 0, _ebss - _sbss);
#ifdef MW_CAUGHT_REPLAY
    // An operation number from the halted supervisor, never a boot count.
    // Its complement detects accidental register corruption only.
    if (!operation || inverse != ~operation || owners != quiet
        || operation != permit->offer.boot_id || operation != permit->offer.plan.boot_id
        || operation != *(volatile uint32_t *)(mailbox + 2 * sizeof(uint32_t))
        || history != rcc->csr
        || (history & reset_mask & ~RCC_CSR_SFTRSTF) != pin_power)
        return rejected;

    caught_history = history & reset_mask;
#endif
#if !defined(MW_SRAM_ONLY) && !defined(MW_CAUGHT_REPLAY)
    journal_copy_window();
#endif

    if (!*(volatile uint32_t *)request || !detached_reset()
        || *(volatile uint32_t *)identity != part_id
        || *(volatile uint16_t *)density != density_kib
        || *(volatile uint8_t *)(unique_id + 11) != AT32F403A
        || !permit->offer.boot_id || !permit->offer.command
        || permit->offer.owners != quiet)
        return rejected;

    for (unsigned int i = 0; i < 3; i++)
        if (uid[i] != permit->uid[i])
            return rejected;

    memcpy((void *)(request + sizeof(uint32_t)), (const void *)(mailbox + sizeof(uint32_t)),
           task_bytes - sizeof(uint32_t));
    observed.revision_byte  = *(volatile uint8_t *)(unique_id + 9);
    observed.eopb0          = *(volatile uint16_t *)extended;
    observed.debug          = *(volatile uint32_t *)(identity + 4);
    observed.watchdog_owned =  iwdg->sr | iwdg->pr;
    at32f4_series           =  AT32F403A;
    FLASH_PAGE_SIZE         =  page_bytes;
    flash_kb                =  density_kib;
    private_offer           =  permit->offer;
    board_ready             = 1;
    if (observed.eopb0 != 0x01fe || !start_clock() || !safe_boot()
        || BANK->sr || BANK->cr != FLASH_CR_LOCK)
        return rejected;

#if !defined(MW_SRAM_ONLY) || defined(MW_OBSERVE)
    for (unsigned int i = 0; i < store_pages * page_bytes / sizeof(uint32_t); i++)
        shadow[i] = src[i];
#endif

    return mw_store_maintain(shadow, mw_split_buffers, mw_log_storage, (void *)request);
}
