// SPDX-License-Identifier: MIT
#include "bulk_copy.h"

enum {
    LOGICAL_BYTES_PER_WORD =  2,
    TABLE_BYTES            = 64,
    EP0_BYTES              = 2 * 64,
    NOTIFY_BYTES           = 16,
    PACKET_BYTES           = 64,
    CDC_OUT_BANK           = TABLE_BYTES + EP0_BYTES + NOTIFY_BYTES,
    CDC_IN_BANK            = CDC_OUT_BANK + PACKET_BYTES,
    IN_BANK                = CDC_IN_BANK + PACKET_BYTES,
    OUT_BANK               = IN_BANK + PACKET_BYTES,
    TABLE_WORDS_PER_EP     = 4,
    CDC_TX_ADDR            = 3 * TABLE_WORDS_PER_EP,
    CDC_RX_ADDR            = 2 * TABLE_WORDS_PER_EP + 2,
    IN_ADDR                = 4 * TABLE_WORDS_PER_EP,
    OUT_ADDR               = 5 * TABLE_WORDS_PER_EP + 2,
    RX_SIZE_BITS           = 0x8400,
    RX_LENGTH_MASK         = 0x03ff,
    DEFAULT_PMA_BYTES      = 512
};

_Static_assert(OUT_BANK + PACKET_BYTES <= DEFAULT_PMA_BYTES,       "configuration C exceeds PMA");
_Static_assert((IN_BANK | OUT_BANK) % LOGICAL_BYTES_PER_WORD == 0, "unaligned bank");

static inline bool stage_in(unsigned descriptor, unsigned bank,
                            volatile uint32_t *pma, const uint8_t *data, unsigned length)
{
    unsigned i;
    if (!pma || length > PACKET_BYTES || (length && !data)
        || (uint16_t)pma[descriptor] != bank)
        return false;
    for (i = 0; i < length; i += LOGICAL_BYTES_PER_WORD) {
        uint16_t pair = data[i];
        if (i + 1 < length)
            pair |= (uint16_t)data[i + 1] << 8;
        pma[(bank + i) / LOGICAL_BYTES_PER_WORD] = pair;
    }
    pma[descriptor + 1] = length;
    return true;
}

static inline bool read_out(unsigned descriptor, unsigned bank,
                            const volatile uint32_t *pma, uint8_t *data,
                      unsigned capacity, unsigned *length)
{
    unsigned i, bytes;
    uint16_t count;
    if (!pma || !length || (uint16_t)pma[descriptor] != bank)
        return false;
    // The PMA exposes one logical halfword per 32-bit bus access.
    count = (uint16_t)pma[descriptor + 1];
    bytes = count & RX_LENGTH_MASK;
    if ((count & ~RX_LENGTH_MASK) != RX_SIZE_BITS || bytes > PACKET_BYTES
        || bytes > capacity || (bytes && !data))
        return false;
    for (i = 0; i < bytes; i += LOGICAL_BYTES_PER_WORD) {
        uint16_t pair = (uint16_t)pma[(bank + i) / LOGICAL_BYTES_PER_WORD];
        data[i] = (uint8_t)pair;
        if (i + 1 < bytes)
            data[i + 1] = (uint8_t)(pair >> 8);
    }
    *length = bytes;
    return true;
}

enum {
    BOT_IN        =   0x84,
    BOT_OUT       =   0x05,
    ADDRESS       =   0x0f,
    CTR_FLAGS     = 0x8080,
    SETUP_FLAG    = 0x0800,
    TYPE_AND_KIND = 0x0700,
    TX_SHIFT      =  4,
    RX_SHIFT      = 12,
    STATUS_MASK   =  3,
    DATA_TOGGLE   =  4,
    STALL         =  1,
    NAK           =  2,
    VALID         =  3
};

// AT32 USBD single-bank bulk, matching src/usb/hw_usbd.h. CTR is rc_w0,
// STAT and DTOG toggle on one. Never clear a completion as a side effect.
static inline uint16_t plan_change(uint16_t snapshot, uint8_t endpoint,
                                   bool transmit, enum mw_bulk_change change)
{
    unsigned shift    = transmit ? TX_SHIFT : RX_SHIFT;
    unsigned opposite = transmit ? RX_SHIFT : TX_SHIFT;
    unsigned current  = (snapshot >> shift) & STATUS_MASK;
    unsigned toggle   = 0, target;

    if ((snapshot & ADDRESS) != (endpoint & ADDRESS)
        || (snapshot & (CTR_FLAGS | SETUP_FLAG | TYPE_AND_KIND))
        || ((snapshot >> opposite) & STATUS_MASK)
        || (current != NAK && current != STALL))
        return 0;
    switch (change) {
    case MW_HALT:
        target = STALL;
        break;
    case MW_CLEAR_DATA0:
        toggle = (snapshot >> shift) & DATA_TOGGLE;
        target = NAK;
        break;
    case MW_ARM:
        if (current != NAK)
            return 0;
        target = VALID;
        break;
    default:
        return 0;
    }
    // Three toggle bits at shift 4 or 12 fit in the endpoint register.
    return (uint16_t)(CTR_FLAGS | (snapshot & ADDRESS) | (((current ^ target) | toggle) << shift));
}

bool mw_bulk_stage_in(volatile uint32_t *pma, const uint8_t *data, unsigned length)
{
    return stage_in(IN_ADDR, IN_BANK, pma, data, length);
}

bool mw_bulk_read_out(const volatile uint32_t *pma, uint8_t *data,
                      unsigned capacity, unsigned *length)
{
    return read_out(OUT_ADDR, OUT_BANK, pma, data, capacity, length);
}

bool mw_cdc_stage_in(volatile uint32_t *pma, const uint8_t *data, unsigned length)
{
    return stage_in(CDC_TX_ADDR, CDC_IN_BANK, pma, data, length);
}

bool mw_cdc_read_out(const volatile uint32_t *pma, uint8_t *data,
                      unsigned capacity, unsigned *length)
{
    return read_out(CDC_RX_ADDR, CDC_OUT_BANK, pma, data, capacity, length);
}

uint16_t mw_bulk_plan(uint16_t snapshot, uint8_t endpoint, enum mw_bulk_change change)
{
    if (endpoint != BOT_IN && endpoint != BOT_OUT)
        return 0;
    return plan_change(snapshot, endpoint, endpoint == BOT_IN, change);
}

// Configuration C never uses CDC to change a BOT HALT or toggle.
uint16_t mw_cdc_plan(const volatile uint32_t *pma, uint16_t snapshot, uint8_t endpoint)
{
    enum {
        CDC_IN  = 0x83,
        CDC_OUT = 0x02
    };
    if (!pma)
        return 0;
    if (endpoint == CDC_IN && (uint16_t)pma[CDC_TX_ADDR] == CDC_IN_BANK)
        return plan_change(snapshot, endpoint, true, MW_ARM);
    if (endpoint == CDC_OUT && (uint16_t)pma[CDC_RX_ADDR] == CDC_OUT_BANK) {
        uint16_t count = (uint16_t)pma[CDC_RX_ADDR + 1];
        if (count >= RX_SIZE_BITS && count <= RX_SIZE_BITS + PACKET_BYTES)
            return plan_change(snapshot, endpoint, false, MW_ARM);
    }
    return 0;
}
