// SPDX-License-Identifier: MIT
// Build-only AT32F403A USBD endpoint-zero register path. Noncontrol endpoints
// must be quiescent. A physical integration must serialize its IRQ handlers.
#include "adapter.h"
#define WINDOW __attribute__((section(".journal_window")))
enum {
    RESET       = 0x0400,
    CTR_RX      = 0x8000,
    CTR_TX      = 0x0080,
    SETUP       = 0x0800,
    TX_BANK     =  64,
    RX_BANK     = 128,
    RX_CAPACITY = 0x8400,
    CONTROL     = 0x0200,
    NAK         = 2,
    VALID       = 3,
    STALL       = 1
};

WINDOW bool mw_ep0_poll_registers(const struct ep0_registers *registers, struct journal_clock *clock,
                                  struct ep0_control *control, uint32_t ticks, bool busy)
{
    // USBD uses 32-bit bus accesses with a 16-bit register payload.
    uint16_t           istr  = (uint16_t)*registers->istr;
    uint16_t           old   = (uint16_t)*registers->endpoint;
    bool               reset = !!(istr & RESET);
    struct ep0_event   event = { .bus_reset = reset };
    struct ep0_reply   reply;
    volatile uint32_t *pma  = registers->pma;
    uint16_t           ack   = 0;
    unsigned int       tx    = NAK, rx = VALID;
    uint16_t           toggle;
    if (reset) {
        *registers->istr  = (uint16_t)~RESET; // write zero only to the reset latch
        *registers->table = 0;
        pma[0]            = TX_BANK;
        pma[2]            = RX_BANK;
        ack               = CTR_RX | CTR_TX;
    } else {
        // CTR_TX may be set together with CTR_RX. A SETUP supersedes both.
        ack               =   old & (CTR_RX | CTR_TX);
        event.in_complete = !!(ack & CTR_TX);
        if (ack & CTR_RX) {
            event.length = pma[3] & 0x03ff;
            if (old & SETUP) {
                event.setup = true;
                if (event.length == 8) {
                    event.kind_request = (uint16_t)pma[RX_BANK/2];
                    event.value        = (uint16_t)pma[RX_BANK/2+1];
                    event.index        = (uint16_t)pma[RX_BANK/2+2];
                    event.length       = (uint16_t)pma[RX_BANK/2+3];
                }
                // A malformed setup retains the unsupported request 0.
            } else {
                event.status_out = true;
            }
        }
    }
    mw_window_step(clock, control, &event, &reply, ticks, busy);
    if (!reset && !ack)
        return busy; // leave a previously armed packet alone
    if (reply.address >= 0)
        *registers->address = 0x80 | (uint16_t)reply.address;
    pma[1] = 0;
    if (reset || (ack & CTR_RX))
        pma[3] = RX_CAPACITY;
    if (reply.length == -2) {
        tx = rx = STALL;
    } else if (reply.length >= 0) {
        tx = VALID;
        for (int i = 0; i < reply.length; i += 2) {
            uint16_t value = reply.packet[i];
            if (i+1 < reply.length)
                value |= (uint16_t)reply.packet[i+1] << 8;
            pma[(TX_BANK+i)/2] = value;
        }
        pma[1] = (uint16_t)reply.length;
    }
    // STAT and DTOG toggle on one, CTR clears on zero. Preserve unsampled
    // completion latches and preserve data toggles except on bus reset.
    toggle = (old ^ ((rx << 12) | (tx << 4))) & 0x3030;
    if (!reset && !(ack & CTR_RX) && rx != STALL)
        toggle &= (uint16_t)~0x3000u; // leave concurrently received OUT status untouched
    if (reset)
        toggle |= old & 0x4040;
    *registers->endpoint = CONTROL | toggle | ((CTR_RX | CTR_TX) & ~ack);
    return busy;
}
