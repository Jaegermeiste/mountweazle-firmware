// SPDX-License-Identifier: MIT
// Detached maintenance. Only the separate board replay link uses bank 1.
// The ordinary emulator must never map the physical controller.
extern const unsigned long journal_vectors[];

// Private maintenance boot only. These are independent facts supplied by
// the owner, never inferred from silence on the bus or a closed USB port.
enum grant {
    detached     =  1,
    dma_drained  =  2,
    flux_stopped =  4,
    settings     =  8,
    journal      = 16,
    initial      = 32,
    recovery     = 64,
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

// RM 2.06 §3.7, §4.3.3. The isolated boot owner must supply an already
// settled monitor. Highest threshold for simulation only. Never enable
// monitoring and assume a good sample in the same admission call.
enum { pvm_enabled_high = 0xf0, pvm_low = 1u << 2, clock_failed = 1u << 7 };

// DS 2.04 tables 13 and 15: PVM cannot protect the 3.1 V floor at
// 216 MHz. Accept only the V4.1 crystal profile from the detached owner.
// RM 2.06 §4.3.2: 8 MHz HEXT x 18, no AHB division, both APBs /2.
enum {
    maintenance_mhz = 144,
    ready_sources   = RCC_CR_HSEON | RCC_CR_HSERDY | RCC_CR_PLLON | RCC_CR_PLLRDY,
    clock_profile   = RCC_CFGR_PLLRANGE_GT72MHZ | (1u << 29) | (1u << 18)
                    | RCC_CFGR_PLLSRC_PREDIV1 | RCC_CFGR_SW_PLL | RCC_CFGR_SWS_PLL
                    | RCC_CFGR_USBPSC_3 | RCC_CFGR_ADCPRE_DIV8
                    | RCC_CFGR_APB2PSC_2 | RCC_CFGR_APB1PSC_2,
    warning_line    = 1u << 16,
};

// RM §§3.4 and 8.3. The private owner arms both edges before admission.
// Never acknowledge an edge here. A recovered level cannot erase history.
static WINDOW unsigned int maintenance_ready(void)
{
    uint32_t clocks = rcc->apb1enr;

    return SYSCLK_MHZ == maintenance_mhz
        && (rcc->cr & (ready_sources | RCC_CR_HSEBYP)) == ready_sources
        && rcc->cfgr == clock_profile
        && !(*RCC_MISC2 & RCC_MISC2_AUTOSTEP_EN)
        && !(rcc->ahbenr & (RCC_AHBENR_DMA1EN | RCC_AHBENR_DMA2EN))
        && (clocks & (RCC_APB1ENR_USBEN | RCC_APB1ENR_PWREN)) == RCC_APB1ENR_PWREN
        && !(rcc->cir & clock_failed)
        && (pwr->cr & pvm_enabled_high) == pvm_enabled_high
        && (exti->imr & exti->rtsr & exti->ftsr & warning_line)
        && !(pwr->csr & pvm_low)
        && !(exti->pr & warning_line);
}

// Both callers enter masked. Only the single-operation control restores
// the interrupt state. A detached transaction must terminate in reset.
static WINDOW unsigned int claim(uint32_t grant)
{
    if ((grant != (quiet | settings) && grant != (quiet | journal))
        || claimed || (rcc->csr & WATCHDOG_FLAGS)
        || !maintenance_ready()
        || iwdg->sr || iwdg->pr || iwdg->rlr != max_count) {
        return rejected;
    }

    claimed   = grant;
    scb->vtor = (uint32_t)journal_vectors;
    cpu_sync();

    // Use reset divider and reload. No refresh here
    // or in the wait, even if SysTick and the flash controller both stall.
    iwdg->kr = start_wdt;
    cpu_sync();
    return 0;
}

static WINDOW unsigned int finish_operation(volatile struct flash *bank,
                                             uint32_t ticks, uint32_t polls, uint32_t last)
{
    uint32_t status, result = 0;
    do {
        uint32_t now, elapsed;

        status  = bank->sr;
        now     = stk_now();
        elapsed = stk_diff(last, now);
        last    = now;

        // Remember even a single bad poll, but remain in SRAM until idle.
        if (pwr->csr & pvm_low)
            result |= faulted;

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

static WINDOW unsigned int wait_idle(uint32_t ticks, uint32_t polls)
{
    uint32_t last, status;

    status = flash->sr;
    if (status & FLASH_SR_BSY) {
        while (flash->sr & FLASH_SR_BSY)
            cpu_relax();
        return rejected;
    }
    if (status & (FLASH_SR_PGERR | FLASH_SR_WRPRTERR | FLASH_SR_EOP))
        return rejected;

    last   = stk_now();
    asm volatile (".global mw_busy_launch\nmw_busy_launch: nop" ::: "memory");

    return finish_operation(flash, ticks, polls, last);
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

// Both replay links use emulated register behavior.
// A missed software deadline or failed reset must never resume USB.
static WINDOW __attribute__((noreturn)) void await_watchdog(void)
{
    for (;;)
        cpu_relax();
}

// Rust exclusively owns an SRAM snapshot in the board link. Its pointers
// are never treated as bank addresses, even when page selection succeeds.
#if defined(MW_SRAM_ONLY) || defined(MW_CAUGHT_REPLAY)
#define MW_TASK_ADDRESS 0x20009000
#else
#define MW_TASK_ADDRESS 0x20008000
#endif

#ifdef MW_MODEL_BANK
#define MW_REGISTER_BASE 0x60020000
#else
#define MW_REGISTER_BASE FLASH_BASE
#endif

enum geometry {
    page_bytes    = 2048,
#ifdef MW_BOARD_REPLAY
    // Keep the mailbox and consumed request below the 96 KiB boundary.
    mailbox       = MW_TASK_ADDRESS,
    nor_base      = mailbox + 3 * page_bytes,
    register_base = MW_REGISTER_BASE,
#else
    nor_base      = 0x60000000,
    register_base = 0x60020000,
#endif
    pair_bytes    =   2,
    settings_end  =   2,
    journal_first =   8,
    routine_first =  12,
    journal_end   =  53,
    store_pages   =  55,
    density_kib   = 256,
    store_address = 0x08000000 + density_kib * 1024 - store_pages * page_bytes,
};

#define BANK     ((volatile struct flash *)register_base)
#define TERMINAL (FLASH_SR_EOP | FLASH_SR_PGERR | FLASH_SR_WRPRTERR)

// DS 2.04 table 16: 500 ms sector erase, 200 us programming maxima.
// Allow 550 ms and 250 us. Sample the 24-bit downcounter on every poll.
enum timing {
    erase_us   = 550000,
    program_us =    250,
    unlock_wdt = 0x5555,
    divide_16  =       2,
    sync_limit = 1000000,
};

// Synthetic boot observations outside the relocated register block.
// These model evidence from a trusted startup, never a USB request.
// A physical adapter must acquire these facts before any busy interval.
struct boot_evidence {
    uint32_t revision_byte;
    uint32_t eopb0;
    uint32_t debug;
    uint32_t watchdog_owned;
};

#ifdef MW_BOARD_REPLAY
static volatile struct boot_evidence observed;
static volatile uint32_t             board_ready;
#define BOOT (&observed)
#else
#define BOOT ((volatile const struct boot_evidence *)(register_base + 0x100))
#endif

enum admission {
    usd_mask     = 7, // nWDT_ATO_EN, FAP and USDERR
    manual_wdt   = 4,
    upper_writes = 1u << 31,
    pause_wdt    = 1u << 8,
    reset_mask   = 0xfc000000,
};

#ifdef MW_CAUGHT_REPLAY
#if defined(MW_SRAM_ONLY) + defined(MW_MODEL_BANK) + defined(MW_PHYSICAL_BANK) != 1
#error "Reset catch requires one explicit deployment policy"
#endif
static volatile uint32_t caught_history;
#endif

static WINDOW unsigned int safe_boot(void)
{
    uint32_t     revision = (BOOT->revision_byte >> 4) & 7;
    unsigned int valid_reset;

#ifdef MW_BOARD_REPLAY
    // HICK stays running for bank operations. No APB clients except PWC.
    if (!board_ready || (rcc->cr & (RCC_CR_HSION | RCC_CR_HSIRDY)) != (RCC_CR_HSION | RCC_CR_HSIRDY)
        || rcc->apb1enr != RCC_APB1ENR_PWREN || rcc->apb2enr
        || (*(volatile uint32_t *)0xe0042004 & pause_wdt))
        return 0;
#endif

#ifdef MW_CAUGHT_REPLAY
    // The caught entry checked the exact pin history before clock setup.
    // Keep checking it through the final verification. Never clear flags.
    valid_reset = (rcc->csr & reset_mask) == caught_history && caught_history;
#else
    // Only a clean software reset into the private fixture is eligible.
    // Reject mixed causes including NRSTF. Never clear sticky history.
    valid_reset = (rcc->csr & reset_mask) == RCC_CSR_SFTRSTF;
#endif

    return valid_reset
        && (BANK->obr & usd_mask) == manual_wdt
        && (BANK->wrpr & upper_writes)
        && (revision == 1 || revision == 2)
        && BOOT->eopb0 == 0x01fe
        && !(BOOT->debug & pause_wdt)
        && BOOT->watchdog_owned == 0;
}

// The synthetic startup owner provides an immutable, non-retained handoff.
// Keep the numeric bank selector separate from the emulated NOR pointer.
// Only the copied plan is shared with split_store.rs.
struct boot_plan {
    uint32_t page, generation, boot_id, expected, length;
    uint8_t  data[page_bytes];
};
struct startup_offer {
    uint32_t         command, boot_id, owners, selector;
    struct boot_plan plan;
};

#ifdef MW_BOARD_REPLAY
static volatile struct startup_offer private_offer;
#define OFFER (&private_offer)
#else
#define OFFER ((volatile const struct startup_offer *)(register_base + 0x1000))
#endif

_Static_assert(sizeof(struct startup_offer) == 36 + page_bytes, "startup ABI");
_Static_assert(store_address == 0x08024800,                     "first storage sector");

struct boot_plan         mw_boot_plan;
static uint32_t          bound_selector;
static uint32_t          pending_page;
static volatile uint32_t attempted;
static uint32_t          pending_command;
static uint32_t          startup_clock;
static uint32_t          startup_last;
static uint32_t          startup_left;

enum { startup_us = 100000, provision = 5, recover_first = 6 };

// Range check before multiplication. EPPS covers application and guard
// sectors too, so an unprotected group never identifies the intended page.
static WINDOW unsigned int bound_page(uint32_t page)
{
    return page < store_pages && page == mw_boot_plan.page
        && bound_selector == store_address + page * page_bytes
        && bound_selector == OFFER->selector && OFFER->owners == quiet
        && safe_boot() && at32f4_series == AT32F403A
        && flash_kb == density_kib && FLASH_PAGE_SIZE == page_bytes;
}

static WINDOW unsigned int ready_to_plan(void)
{
    return !claimed && bound_page(pending_page)
        && (stk->ctrl & (STK_CTRL_CLKSOURCE | STK_CTRL_ENABLE)) == STK_CTRL_ENABLE
        && stk->load == STK_MASK && BANK->cr == FLASH_CR_LOCK && !BANK->sr
        && maintenance_ready()
        && !iwdg->sr && !iwdg->pr && iwdg->rlr == max_count;
}

static WINDOW unsigned int permitted(uint32_t grant, uint32_t command, uint32_t page)
{
#ifdef MW_OBSERVE
    return command == 10 && grant == quiet && page == 0;
#elif defined(MW_BATCH)
    return grant == (quiet | journal)
        && ((command == 7 && page == journal_first + 1)
            || (command == 8 && page == routine_first + 1)
            || (command == 9 && page == journal_first + 2));
#else
    return (command == 2 && grant == (quiet | settings) && page < settings_end)
        || (command == recover_first && grant == (quiet | settings | recovery)
             && page == 1)
        || (command == provision && grant == (quiet | settings | initial)
             && page == 0)
        || (command == 3 && grant == (quiet | journal)
             && page >= journal_first && page < routine_first)
        || (command == 4 && grant == (quiet | journal)
             && page >= routine_first && page < journal_end);
#endif
}

// Consume both opportunities before any fallible step. An invalid startup
// cannot be repaired by rewriting the retained token within the same boot.
WINDOW unsigned int mw_maintenance_take(volatile uint32_t *token, uint32_t command)
{
    uint32_t flags, grant, prior, index, length;
    IRQ_global_save(flags);
    prior     = attempted;
    attempted = 1;
    grant     = *token;
    *token    = 0;
    cpu_sync();

    if (prior) {
        pending_command = 0;
        IRQ_global_restore(flags);
        return 0;
    }

    pending_page   = OFFER->plan.page;
    bound_selector = OFFER->selector;
    length         = OFFER->plan.length;
    if (OFFER->command != command || !OFFER->boot_id
        || OFFER->plan.boot_id != OFFER->boot_id || length > page_bytes
        || !permitted(grant, command, pending_page)) {
        grant = 0;
    } else {
        mw_boot_plan.page       = pending_page;
        mw_boot_plan.generation = OFFER->plan.generation;
        mw_boot_plan.boot_id    = OFFER->boot_id;
        mw_boot_plan.expected   = OFFER->plan.expected;
        mw_boot_plan.length     = length;
        for (index = 0; index < length; index++)
            mw_boot_plan.data[index] = OFFER->plan.data[index];
        if (!ready_to_plan())
            grant = 0;
    }
    pending_command = grant ? command : 0;
    if (grant) {
        startup_clock = SYSCLK_MHZ;
        startup_left  = stk_us(startup_us);
        startup_last  = stk_now();
    }
    IRQ_global_restore(flags);
    return grant;
}

// Account for wrap at each page boundary. An unchanged counter also
// invalidates the attempt. No busy wait and no WDT refresh during planning.
WINDOW unsigned int mw_maintenance_progress(void)
{
    uint32_t now = stk_now();
    uint32_t elapsed = stk_diff(startup_last, now);

    if (!pending_command || !elapsed || elapsed >= startup_left
        || SYSCLK_MHZ != startup_clock || !ready_to_plan()) {
        pending_command = 0;
        return rejected;
    }
    startup_last  = now;
    startup_left -= elapsed;
    return 0;
}

static uint32_t admitted_page;
static uint32_t selected;
static uint32_t next_offset;

WINDOW unsigned int mw_maintenance_begin(uint32_t grant, uint32_t command,
                                          uint32_t destination)
{
    uint32_t flags, attempts = sync_limit;
    IRQ_global_save(flags);
    if (!permitted(grant, command, destination)) {
        pending_command = 0;
        IRQ_global_restore(flags);
        return rejected;
    }
    // Only after binding command and slot may installation or recovery
    // share the ordinary settings controller and readback checks.
    if (command != pending_command || destination != pending_page
        || mw_maintenance_progress()
        || claim(grant & ~(uint32_t)(initial | recovery))) {
        pending_command = 0;
        IRQ_global_restore(flags);
        return rejected;
    }
    pending_command = 0;
    admitted_page   = destination;
    // Start under the reset watchdog first. Never wait indefinitely for
    // prescaler synchronization with the controller unlocked.
    iwdg->kr = unlock_wdt;
    iwdg->pr = divide_16;
    while (iwdg->sr && --attempts)
        cpu_relax();
    if (!attempts || iwdg->pr != divide_16 || iwdg->rlr != max_count)
        await_watchdog();
    if (!bound_page(admitted_page) || !maintenance_ready())
        await_watchdog();
    iwdg->kr = feed_wdt;
    cpu_sync();
    return 0;
}

#ifdef MW_PHYSICAL_BANK
// Cleared with BSS on entry. The final operation number is published
// only after controller relock and full-store reconciliation.
volatile struct bank_report {
    uint32_t selector;
    uint32_t erase_ticks;
    uint32_t programs;
    uint32_t max_program_ticks;
    uint32_t completed;
} mw_bank_report;
#endif

// One erase and strictly increasing aligned writes to the selected page.
// The Rust owner selects the inactive record and checks its entire body.
WINDOW void mw_maintenance_issue(volatile uint8_t *bytes,
                                 uint32_t length, uint32_t value)
{
    uint32_t relative = (uint32_t)bytes - nor_base;
    uint32_t page = relative / page_bytes;
    uint32_t offset = relative % page_bytes;
    uint32_t erase = length == page_bytes;
    uint32_t index;
#ifndef MW_SRAM_ONLY
    uint32_t           ticks, last, outcome, status;
#ifdef MW_PHYSICAL_BANK
    uint32_t           elapsed;
#endif
#endif
    volatile uint16_t *pair = (volatile uint16_t *)bytes;
    volatile uint8_t  *physical = bytes;

    if (page != admitted_page || !bound_page(page)
        || (claimed != (quiet | settings) && claimed != (quiet | journal))
        || (claimed == (quiet | settings)
                     ? page >= settings_end
                     : page < journal_first || page >= journal_end)
        || BANK->cr != FLASH_CR_LOCK || BANK->sr)
        await_watchdog();

#if defined(MW_BOARD_REPLAY) && !defined(MW_SRAM_ONLY)
    // Compute the controller address only after validating the shadow page.
    physical = (volatile uint8_t *)(bound_selector + offset);
    pair     = (volatile uint16_t *)physical;
#endif

    if (erase) {
        if (selected || offset)
            await_watchdog();
        selected = page + 1;
    } else {
        if (length != pair_bytes || selected != page + 1
            || offset < next_offset || offset % pair_bytes
            || value >= 0xffff || *pair != 0xffff)
            await_watchdog();
        next_offset = offset + pair_bytes;
    }

#ifdef MW_SRAM_ONLY
    // Never issue a key, mode change or physical store in this link.
    // Only the admitted page of the synthetic SRAM image is mutable.
    if (!maintenance_ready())
        await_watchdog();
    if (erase) {
        for (index = 0; index < page_bytes; index++)
            bytes[index] = 0xff;
    } else {
        *pair = (uint16_t)value;
    }
#else
    ticks      = stk_us(erase ? erase_us : program_us);
    // A grant cannot guarantee that the gates stayed off between pulses.
    if (!maintenance_ready())
        await_watchdog();

    BANK->keyr = FLASH_UNLOCK_KEY1;
    BANK->keyr = FLASH_UNLOCK_KEY2;
    if (BANK->cr != 0 || BANK->sr || !bound_page(page) || !maintenance_ready()) {
        BANK->cr = FLASH_CR_LOCK;
        cpu_sync();
        await_watchdog();
    }

    last = stk_now();
    if (erase) {
#ifdef MW_BOARD_REPLAY
        // Match the vendor library and stock fpec_page_erase mode ordering.
        BANK->cr = FLASH_CR_PER;
#endif
        BANK->ar = bound_selector;
        BANK->cr = FLASH_CR_PER | FLASH_CR_STRT;
    } else {
        BANK->cr = FLASH_CR_PG;
        *pair    = (uint16_t)value;
    }
    cpu_sync();

    // One poll per core cycle is a deliberately conservative fallback.
    // Stay in SRAM even after timeout until idle or independent reset.
    outcome  = finish_operation(BANK, ticks, ticks * 8, last);
#ifdef MW_BOARD_REPLAY
    BANK->cr = 0;
#endif
    BANK->cr = FLASH_CR_LOCK;
    cpu_sync();
    status   = BANK->sr;
    BANK->sr = status & TERMINAL;
    if (outcome || status != FLASH_SR_EOP || BANK->cr != FLASH_CR_LOCK || BANK->sr)
        await_watchdog();

#ifdef MW_PHYSICAL_BANK
    // Include mode setup, polling and relock. Units are HCLK/8 ticks.
    elapsed = stk_timesince(last);
    if (erase) {
        mw_bank_report.selector    = bound_selector;
        mw_bank_report.erase_ticks = elapsed;
    } else {
        mw_bank_report.programs++;
        if (elapsed > mw_bank_report.max_program_ticks)
            mw_bank_report.max_program_ticks = elapsed;
    }
#endif
#endif
    if (erase) {
        for (index = 0; index < page_bytes; index++)
            if (physical[index] != 0xff)
                await_watchdog();
    } else if (*pair != value) {
        await_watchdog();
    }
#if defined(MW_BOARD_REPLAY) && !defined(MW_SRAM_ONLY)
    // Publish only verified bytes to the exclusively borrowed Rust slice.
    for (index = 0; index < length; index++)
        bytes[index] = physical[index];
#endif
    if (!bound_page(admitted_page) || !maintenance_ready())
        await_watchdog();
    iwdg->kr = feed_wdt;
}

WINDOW __attribute__((noreturn)) void mw_maintenance_exit(uint32_t verified)
{
    if (verified && claimed && bound_page(admitted_page) && next_offset == page_bytes
        && BANK->cr == FLASH_CR_LOCK && !BANK->sr && maintenance_ready()) {
#if defined(MW_BOARD_REPLAY) && !defined(MW_SRAM_ONLY)
        // Reconcile all pages, including untouched siblings, before success.
        const volatile uint32_t *snapshot = (const volatile uint32_t *)nor_base;
        const volatile uint32_t *storage  = (const volatile uint32_t *)store_address;
        for (uint32_t i = 0; i < store_pages * page_bytes / sizeof(uint32_t); i++)
            if (snapshot[i] != storage[i])
                await_watchdog();
        if (!bound_page(admitted_page) || !maintenance_ready())
            await_watchdog();
#endif
#ifdef MW_PHYSICAL_BANK
        mw_bank_report.completed = OFFER->boot_id;
#endif
        cpu_sync();
        scb->aircr = SCB_AIRCR_VECTKEY | SCB_AIRCR_SYSRESETREQ;
        cpu_sync();
    }
    await_watchdog();
}
