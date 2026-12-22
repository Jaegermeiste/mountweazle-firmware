/* SPDX-License-Identifier: MIT */
#include "../../quality/check.h"
/* Independent register values for the host model. */
#define AT32F403A         0x07
#define DMA_CR_EN         1
#define RCC_AHBENR_DMA1EN 1
#define RCC_AHBENR_DMA2EN 2
#include "upper.h"

int main(void)
{
    struct upper_gate gate = {0};
    unsigned int      i;
    for (i = 0; i < 16; i++) {
        unsigned int clocks   = i & 3, channels = (i >> 2) & 1;
        int          idle     = (i >> 3) != 0;
        int          expected = idle && clocks == 1 && !channels;
        MW_CHECK(upper_claim(&gate, AT32F403A, MW_EXTENDED_SRAM_KIB, MW_STATIC_LIMIT,
                           MW_STATIC_LIMIT, MW_STREAM_BYTES, clocks, channels,
                           idle) == expected);
        MW_CHECK(gate.held == (unsigned int)expected);
        if (expected) {
            MW_CHECK(!upper_claim(&gate, AT32F403A, MW_EXTENDED_SRAM_KIB, MW_STATIC_LIMIT,
                                MW_STATIC_LIMIT, MW_STREAM_BYTES, 1, 0, 1));
            MW_CHECK(upper_event_step(&gate, gate.serial, UPPER_NOTIFY, 1, 1) == UPPER_WAIT);
            MW_CHECK(upper_event_step(&gate, gate.serial, UPPER_POLL, 1, 1) == UPPER_COMPLETE);
        }
    }
    MW_CHECK(!upper_claim(&gate, 5, MW_EXTENDED_SRAM_KIB, MW_STATIC_LIMIT, MW_STATIC_LIMIT,
                        MW_STREAM_BYTES, 1, 0, 1));
    MW_CHECK(
        !upper_claim(&gate, 7, 96, MW_STATIC_LIMIT, MW_STATIC_LIMIT, MW_STREAM_BYTES, 1, 0, 1));
    MW_CHECK(!upper_claim(&gate, AT32F403A, MW_EXTENDED_SRAM_KIB, MW_STATIC_LIMIT + 4,
                        MW_STATIC_LIMIT + 4, MW_STREAM_BYTES, 1, 0, 1));
    MW_CHECK(!upper_claim(&gate, AT32F403A, MW_EXTENDED_SRAM_KIB, MW_STATIC_LIMIT,
                        MW_STATIC_LIMIT + 4, MW_STREAM_BYTES, 1, 0, 1));
    MW_CHECK(!upper_claim(&gate, AT32F403A, MW_EXTENDED_SRAM_KIB, MW_STATIC_LIMIT,
                        MW_STATIC_LIMIT, 65536, 1, 0, 1));
    MW_CHECK(upper_claim(&gate, AT32F403A, MW_EXTENDED_SRAM_KIB, MW_STATIC_LIMIT, MW_STATIC_LIMIT,
                       MW_STREAM_BYTES, 1, 0, 1));
    /* Exhaust all length-eight traces of notify, reset, partial and
     * full drains. A stale ticket cannot affect a replacement lease. */
    for (i = 0; i < 65536; i++) {
        unsigned int      j, notified = 0, cancelled = 0;
        struct upper_gate g = gate;
        for (j = 0; j < 8; j++) {
            unsigned int      op = (i >> (2 * j)) & 3;
            enum upper_event  e  = op == 0 ? UPPER_NOTIFY : op == 1 ? UPPER_CANCEL : UPPER_POLL;
            enum upper_result r;
            notified  |= op == 0;
            cancelled |= op == 1;
            MW_CHECK(upper_event_step(&g, g.serial - 1, e, 1, 1) == UPPER_WAIT);
            MW_CHECK(upper_event_step(&g, g.serial, UPPER_POLL, 0, 1) == UPPER_WAIT);
            r = upper_event_step(&g, g.serial, e, 1, op == 3);
            if (op == 3 && (notified || cancelled)) {
                unsigned int old = g.serial;
                MW_CHECK(r == (cancelled ? UPPER_DISCARD : UPPER_COMPLETE));
                MW_CHECK(upper_claim(&g, AT32F403A, MW_EXTENDED_SRAM_KIB, MW_STATIC_LIMIT,
                                   MW_STATIC_LIMIT, MW_STREAM_BYTES, 1, 0, 1));
                MW_CHECK(upper_event_step(&g, old, UPPER_NOTIFY, 1, 1) == UPPER_WAIT);
                MW_CHECK(upper_event_step(&g, old, UPPER_CANCEL, 1, 1) == UPPER_WAIT);
                MW_CHECK(upper_event_step(&g, g.serial, UPPER_POLL, 1, 1) == UPPER_WAIT);
                MW_CHECK(g.held && !g.cancelled && !g.notified);
                break;
            }
            MW_CHECK(r == UPPER_WAIT && g.held);
        }
    }
    gate.held   = 0;
    gate.serial = ~0u;
    MW_CHECK(!upper_claim(&gate, AT32F403A, MW_EXTENDED_SRAM_KIB, MW_STATIC_LIMIT,
                        MW_STATIC_LIMIT, MW_STREAM_BYTES, 1, 0, 1));
    return 0;
}
