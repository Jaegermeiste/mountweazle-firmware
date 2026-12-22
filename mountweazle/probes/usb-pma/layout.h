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
static inline int pma_reserve(struct pma_cursor *cursor, unsigned endpoint,
                              unsigned receive, unsigned max_packet_bytes, unsigned banks,
                              struct pma_slot *slot)
{
    unsigned stride, count = 0;
    if (endpoint >= 8 || (cursor->end & 1) || cursor->end < 64 || cursor->end > cursor->capacity
        || (cursor->endpoints & (1u << endpoint)) || !max_packet_bytes || max_packet_bytes > 64
        || (banks != 1 && banks != 2))
        return 0;
    stride = (max_packet_bytes + 1) & ~1u;
    if (receive && max_packet_bytes > 62) {
        stride = (max_packet_bytes + 31) & ~31u;
        count  = 0x8000 | ((stride / 32 - 1) << 10);
    } else if (receive) {
        count = (stride / 2) << 10;
    }
    if (stride * banks > cursor->capacity - cursor->end)
        return 0;
    *slot             =  (struct pma_slot){cursor->end, stride, count};
    cursor->end       += stride * banks;
    cursor->endpoints |= 1u << endpoint;
    return 1;
}
#endif
