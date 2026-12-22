/* SPDX-License-Identifier: MIT */
/* One foreground owner per boot. Serialize transitions with IRQs masked.
 * The stock AT32 application enables DMA1 only. Reject any unexpected clock configuration or
 * active channel. */
#define MW_KIB               1024u
#define MW_SRAM_BASE         0x20000000u
#define MW_EXTENDED_SRAM_KIB 224u
#define MW_MIN_STATIC_END    (MW_SRAM_BASE + 8u + 512u + 1024u) /* flags and stacks */
#define MW_STATIC_LIMIT      (MW_SRAM_BASE + 32u * MW_KIB)
#define MW_STREAM_BYTES      (128u * MW_KIB)
#define MW_UPPER_BASE        (MW_STATIC_LIMIT + MW_STREAM_BYTES)
#define MW_SRAM_END          (MW_SRAM_BASE + MW_EXTENDED_SRAM_KIB * MW_KIB)
#define MW_DMA_CLOCKS        (RCC_AHBENR_DMA1EN | RCC_AHBENR_DMA2EN)

struct upper_gate {
    volatile unsigned int held;
    unsigned int          serial;
    unsigned int          cancelled;
    unsigned int          notified;
};

static int upper_claim(struct upper_gate *gate, unsigned int series, unsigned int kib,
                       unsigned int end, unsigned int ring, unsigned int bytes,
                       unsigned int clocks, unsigned int channels, int inactive)
{
    if (gate->held || gate->serial == ~0u || !inactive || series != AT32F403A ||
        kib != MW_EXTENDED_SRAM_KIB || end < MW_MIN_STATIC_END || end > MW_STATIC_LIMIT ||
        (end & 3) || ring != end || bytes != MW_STREAM_BYTES ||
        (clocks & MW_DMA_CLOCKS) != RCC_AHBENR_DMA1EN || (channels & DMA_CR_EN))
        return 0;
    gate->serial++;
    gate->cancelled = gate->notified = 0;
    gate->held      = 1;
    return 1;
}

/* Copy the ticket into the submission, never look it up from the current
 * owner in a delayed callback. A notification conveys no access to SRAM. */
enum upper_event { UPPER_NOTIFY, UPPER_CANCEL, UPPER_POLL };
enum upper_result { UPPER_WAIT, UPPER_COMPLETE, UPPER_DISCARD };

enum upper_result mw_upper_event(unsigned int ticket, enum upper_event event, int drained);
unsigned int      mw_upper_begin(void);
unsigned int      mw_upper_probe(void);

static enum upper_result upper_event_step(struct upper_gate *gate, unsigned int ticket,
                                          enum upper_event event, int idle, int drained)
{
    if (!gate->held || ticket != gate->serial)
        return UPPER_WAIT;
    if (event == UPPER_CANCEL)
        gate->cancelled = 1;
    if (event == UPPER_NOTIFY && !gate->cancelled)
        gate->notified = 1;
    if (event != UPPER_POLL || !idle || !drained || !(gate->notified || gate->cancelled))
        return UPPER_WAIT;
    gate->held = 0;
    return gate->cancelled ? UPPER_DISCARD : UPPER_COMPLETE;
}
