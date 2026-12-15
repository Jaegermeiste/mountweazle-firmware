// SPDX-License-Identifier: MIT
#include "bulk_copy.h"

enum {
    LOGICAL_BYTES_PER_WORD = 2,
    TABLE_BYTES = 64, EP0_BYTES = 2 * 64, NOTIFY_BYTES = 16,
    PACKET_BYTES = 64, CDC_BYTES = 2 * PACKET_BYTES,
    IN_BANK = TABLE_BYTES + EP0_BYTES + NOTIFY_BYTES + CDC_BYTES,
    OUT_BANK = IN_BANK + PACKET_BYTES,
    TABLE_WORDS_PER_EP = 4,
    IN_ADDR = 4 * TABLE_WORDS_PER_EP, IN_COUNT = IN_ADDR + 1,
    OUT_ADDR = 5 * TABLE_WORDS_PER_EP + 2, OUT_COUNT = OUT_ADDR + 1,
    RX_SIZE_BITS = 0x8400, RX_LENGTH_MASK = 0x03ff,
    DEFAULT_PMA_BYTES = 512
};
_Static_assert(OUT_BANK + PACKET_BYTES <= DEFAULT_PMA_BYTES, "configuration C exceeds PMA");
_Static_assert((IN_BANK | OUT_BANK) % LOGICAL_BYTES_PER_WORD == 0, "unaligned bank");

bool mw_bulk_stage_in(volatile uint32_t *pma, const uint8_t *data, unsigned length)
{
    unsigned i;
    if (!pma || length > PACKET_BYTES || (length && !data)
        || (uint16_t)pma[IN_ADDR] != IN_BANK)
        return false;
    for (i = 0; i < length; i += LOGICAL_BYTES_PER_WORD) {
        uint16_t pair = data[i];
        if (i + 1 < length)
            pair |= (uint16_t)data[i + 1] << 8;
        pma[(IN_BANK + i) / LOGICAL_BYTES_PER_WORD] = pair;
    }
    pma[IN_COUNT] = length;
    return true;
}

bool mw_bulk_read_out(const volatile uint32_t *pma, uint8_t *data,
                      unsigned capacity, unsigned *length)
{
    unsigned i, bytes;
    uint16_t count;
    if (!pma || !length || (uint16_t)pma[OUT_ADDR] != OUT_BANK)
        return false;
    count = pma[OUT_COUNT];
    bytes = count & RX_LENGTH_MASK;
    if ((count & ~RX_LENGTH_MASK) != RX_SIZE_BITS || bytes > PACKET_BYTES
        || bytes > capacity || (bytes && !data))
        return false;
    for (i = 0; i < bytes; i += LOGICAL_BYTES_PER_WORD) {
        uint16_t pair = pma[(OUT_BANK + i) / LOGICAL_BYTES_PER_WORD];
        data[i] = (uint8_t)pair;
        if (i + 1 < bytes)
            data[i + 1] = (uint8_t)(pair >> 8);
    }
    *length = bytes;
    return true;
}
