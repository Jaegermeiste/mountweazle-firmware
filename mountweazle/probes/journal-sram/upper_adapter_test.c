/* SPDX-License-Identifier: MIT */
/* Compile the exact disposable adapter against register doubles. Linker
 * symbols model addresses only. Never dereference target addresses here. */
#include "../../quality/check.h"
#include <stdint.h>
/* Independent register values for the host model. */
#define AT32F403A         0x07
#define DMA_CR_EN         1
#define RCC_AHBENR_DMA1EN 1
#define RCC_AHBENR_DMA2EN 2
#include "upper.h"

static struct upper_gate upper_gate;
static struct {
    uint32_t ahbenr;
} clocks = {1}, *rcc = &clocks;
static struct {
    uint32_t sr;
} controller, *flash = &controller;
struct channel {
    uint32_t cr;
};

static struct {
    struct channel ch1, ch2, ch3, ch4, ch5, ch6, ch7;
} dma, *dma1 = &dma;
static unsigned int masked, exception, initializations, floppy_state;
#define IRQ_global_save(f)                                                                     \
    do {                                                                                       \
        (f) = masked;                                                                          \
        masked = 1;                                                                            \
    } while (0)
#define IRQ_global_restore(f)                                                                  \
    do {                                                                                       \
        masked = (f);                                                                          \
    } while (0)
#define cpu_sync() MW_CHECK(masked)
#define in_exception() exception
#define FLASH_SR_BSY  1
#define ST_inactive   0
#define _ebss         ((unsigned char *)0x20008000)
#define u_buf         _ebss
#define U_BUF_SZ      131072
#define at32f4_series      7
#define sram_kb          224
#include "upper.c"

unsigned int mw_upper_init(unsigned char *base, unsigned int end, unsigned int bytes)
{
    MW_CHECK(!masked && upper_gate.held);
    MW_CHECK( base == mw_upper_start && end == 0x20008000 && bytes == 131072);
    initializations++;
    return 1;
}

int main(void)
{
    struct channel *channels[] = {&dma.ch1, &dma.ch2, &dma.ch3, &dma.ch4,
                                  &dma.ch5, &dma.ch6, &dma.ch7};
    unsigned int i, old, next;
    MW_CHECK(!mw_upper_begin());
    exception = 1;
    MW_CHECK(!mw_upper_probe());
    exception = 0;
    MW_CHECK(mw_upper_probe() && !mw_upper_probe());
    old = mw_upper_begin();
    MW_CHECK(old && !mw_upper_begin() && !masked);
    MW_CHECK(mw_upper_event(old, UPPER_NOTIFY, 1) == UPPER_WAIT);
    for (i = 0; i < 7; i++) {
        channels[i]->cr = 1;
        MW_CHECK(mw_upper_event(old, UPPER_POLL, 1) == UPPER_WAIT);
        channels[i]->cr = 0;
    }
    controller.sr = 1;
    MW_CHECK(mw_upper_event(old, UPPER_CANCEL, 1) == UPPER_WAIT);
    MW_CHECK(mw_upper_event(old, UPPER_POLL, 1) == UPPER_WAIT);
    controller.sr = 0;
    clocks.ahbenr = 3;
    MW_CHECK(mw_upper_event(old, UPPER_POLL, 1) == UPPER_WAIT);
    clocks.ahbenr = 1;
    floppy_state  = 1;
    MW_CHECK(mw_upper_event(old, UPPER_POLL, 1) == UPPER_WAIT);
    floppy_state = 0;
    MW_CHECK( mw_upper_event(old, UPPER_POLL, 0) == UPPER_WAIT);
    MW_CHECK(!mw_upper_begin());
    MW_CHECK( mw_upper_event(old, UPPER_POLL, 1) == UPPER_DISCARD);
    next = mw_upper_begin();
    MW_CHECK( next && next != old && !masked);
    MW_CHECK( mw_upper_event(old, UPPER_NOTIFY, 1) == UPPER_WAIT);
    MW_CHECK( mw_upper_event(next, UPPER_POLL, 1) == UPPER_WAIT);
    MW_CHECK( mw_upper_event(next, UPPER_NOTIFY, 0) == UPPER_WAIT);
    MW_CHECK( mw_upper_event(next, UPPER_POLL, 1) == UPPER_COMPLETE);
    MW_CHECK(!masked && !upper_gate.held && initializations == 1);
    return 0;
}
