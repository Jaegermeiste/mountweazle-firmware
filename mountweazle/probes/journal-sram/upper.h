/* SPDX-License-Identifier: MIT */
/* Synchronous, foreground-only lease. The stock AT32 application enables
 * DMA1 only. Reject any unexpected clock configuration or active channel. */
struct upper_gate {
    volatile unsigned int held;
};

static int upper_claim(struct upper_gate *gate, unsigned int series,
                       unsigned int kib, unsigned int end, unsigned int ring,
                       unsigned int bytes, unsigned int clocks,
                       unsigned int channels, int inactive)
{
    if (gate->held || !inactive || series != 7 || kib != 224 ||
        end < 0x20000608 || end > 0x20008000 || (end & 3) ||
        ring != end || bytes != 131072 || (clocks & 3) != 1 || (channels & 1))
        return 0;
    gate->held = 1;
    return 1;
}

static void upper_release(struct upper_gate *gate)
{
    gate->held = 0;
}
