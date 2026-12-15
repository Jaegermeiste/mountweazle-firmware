/* SPDX-License-Identifier: MIT */
/* Included only in the disposable AT32 application translation unit so that
 * private floppy state and the actual ring length are checked together. */
extern unsigned int mw_upper_init(unsigned char *, unsigned int, unsigned int);
extern unsigned char mw_upper_start[], mw_upper_end[];

unsigned int mw_upper_probe(void)
{
    uint32_t flags, channels, result;
    unsigned int end = (unsigned long)_ebss;

    if (in_exception() || mw_upper_start != (unsigned char *)0x20028000 ||
        mw_upper_end != (unsigned char *)0x20038000)
        return 0;
    IRQ_global_save(flags);
    cpu_sync();
    if ((rcc->ahbenr & (RCC_AHBENR_DMA1EN | RCC_AHBENR_DMA2EN)) != RCC_AHBENR_DMA1EN) {
        IRQ_global_restore(flags);
        return 0;
    }
    channels = dma1->ch1.cr | dma1->ch2.cr | dma1->ch3.cr | dma1->ch4.cr |
               dma1->ch5.cr | dma1->ch6.cr | dma1->ch7.cr;
    if (!upper_claim(&upper_gate, at32f4_series, sram_kb, end,
                     (unsigned long)u_buf, U_BUF_SZ, rcc->ahbenr, channels,
                     floppy_state == ST_inactive)) {
        IRQ_global_restore(flags);
        return 0;
    }
    IRQ_global_restore(flags);

    /* The only DMA starts in the pinned build run through floppy_process,
     * excluded by the lease. Do bulk initialization outside the IRQ mask. */
    result = mw_upper_init(mw_upper_start, end, U_BUF_SZ);
    cpu_sync();
    upper_release(&upper_gate);
    return result;
}
