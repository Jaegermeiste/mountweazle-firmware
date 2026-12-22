/* SPDX-License-Identifier: MIT */
/* Included only in the disposable AT32 application translation unit so that
 * private floppy state and the actual ring length are checked together. */
extern unsigned int mw_upper_init(unsigned char *, unsigned int, unsigned int);
extern unsigned char mw_upper_start[], mw_upper_end[];

/* The adapter must stop new submissions and drain pending peripheral
 * events and all buffer users before passing drained. Foreground only. */
static int upper_idle(uint32_t *active)
{
    uint32_t channels;
    if ((rcc->ahbenr & MW_DMA_CLOCKS) != RCC_AHBENR_DMA1EN)
        return 0;
    channels = dma1->ch1.cr | dma1->ch2.cr | dma1->ch3.cr | dma1->ch4.cr | dma1->ch5.cr |
               dma1->ch6.cr | dma1->ch7.cr;
    *active  = channels;
    return !(channels & DMA_CR_EN) && !(flash->sr & FLASH_SR_BSY) &&
           floppy_state == ST_inactive;
}

enum upper_result mw_upper_event(unsigned int ticket, enum upper_event event, int drained)
{
    uint32_t          flags, channels;
    enum upper_result result;
    if (in_exception())
        return UPPER_WAIT;
    IRQ_global_save(flags);
    cpu_sync();
    result = upper_event_step(&upper_gate, ticket, event,
                              event == UPPER_POLL && upper_idle(&channels), drained);
    cpu_sync();
    IRQ_global_restore(flags);
    return result;
}

static int upper_ready;

static unsigned int upper_begin(void)
{
    uint32_t     flags, channels, ticket = 0;
    unsigned int end = (unsigned long)_ebss;
    if (in_exception() || mw_upper_start != (unsigned char *)MW_UPPER_BASE ||
        mw_upper_end != (unsigned char *)MW_SRAM_END)
        return 0;
    IRQ_global_save(flags);
    cpu_sync();
    if (upper_idle(&channels) &&
        upper_claim(&upper_gate, at32f4_series, sram_kb, end, (unsigned long)u_buf, U_BUF_SZ,
                    rcc->ahbenr, channels, floppy_state == ST_inactive))
        ticket = upper_gate.serial;
    IRQ_global_restore(flags);
    return ticket;
}

unsigned int mw_upper_begin(void) { return upper_ready ? upper_begin() : 0; }

/* One-time disposable setup only. Subsequent asynchronous owners call
 * begin/event without reinitializing any retained storage. */
unsigned int mw_upper_probe(void)
{
    unsigned int ticket, result;
    if (upper_ready)
        return 0;
    ticket = upper_begin();
    if (!ticket)
        return 0;
    result = mw_upper_init(mw_upper_start, (unsigned long)_ebss, U_BUF_SZ);
    mw_upper_event(ticket, UPPER_NOTIFY, 0);
    upper_ready = mw_upper_event(ticket, UPPER_POLL, 1) == UPPER_COMPLETE && result;
    return (unsigned int)upper_ready; // Boolean result of the completion check.
}
