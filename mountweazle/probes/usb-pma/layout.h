/* MountWeazle MIT. Logical PMA bytes; CPU address = base + 2 * offset. */
#ifndef MW_PMA_LAYOUT_H
#define MW_PMA_LAYOUT_H
#include <stdint.h>

struct pma_cursor {
    unsigned end, capacity, endpoints;
};

struct pma_slot {
    unsigned start, stride, rx_count;
};

/* One endpoint register per direction, except EP0 handled as a pair.
 * A failed reservation leaves the cursor and output unchanged. */
static inline int pma_reserve(struct pma_cursor *p, unsigned ep,
                              unsigned rx, unsigned mps, unsigned banks,
                              struct pma_slot *slot)
{
    unsigned stride, count = 0;
    if (ep >= 8 || (p->end & 1) || p->end < 64 || p->end > p->capacity
        || (p->endpoints & (1u << ep)) || !mps || mps > 64
        || (banks != 1 && banks != 2))
        return 0;
    stride = (mps + 1) & ~1u;
    if (rx && mps > 62) {
        stride = (mps + 31) & ~31u;
        count = 0x8000 | ((stride / 32 - 1) << 10);
    } else if (rx) {
        count = (stride / 2) << 10;
    }
    if (stride * banks > p->capacity - p->end)
        return 0;
    *slot = (struct pma_slot){p->end, stride, count};
    p->end += stride * banks;
    p->endpoints |= 1u << ep;
    return 1;
}
#endif
