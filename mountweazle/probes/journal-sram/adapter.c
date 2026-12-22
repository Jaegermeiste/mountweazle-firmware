// SPDX-License-Identifier: MIT
#include "adapter.h"

extern void mw_ep0_reset(struct ep0_control *);
extern void mw_ep0_setup(struct ep0_control *, uint16_t, uint16_t, uint16_t, uint16_t);
extern int16_t mw_ep0_tx_len(const struct ep0_control *);
extern int16_t mw_ep0_tx_byte(const struct ep0_control *, uint8_t);
extern int16_t mw_ep0_in_complete(struct ep0_control *);
extern bool mw_ep0_status_out(struct ep0_control *, uint16_t);

// Probe-only. All arguments point to disjoint, live SRAM. Returned length
// controls packet visibility; a reset or a new SETUP invalidates old bytes.
__attribute__((section(".journal_window")))
bool mw_window_step(struct journal_clock *clock, struct ep0_control *control,
                    const struct ep0_event *event, struct ep0_reply *reply,
                    uint32_t down_tick, bool physically_busy)
{
    uint32_t elapsed = (clock->last_tick - down_tick) & 0xffffff;
    clock->last_tick = down_tick;
    if (elapsed >= clock->remaining_ticks) {
        clock->remaining_ticks = 0;
        clock->expired         = true;
    } else {
        clock->remaining_ticks -= elapsed;
    }
    reply->address = -1;
    if (event->bus_reset) {
        mw_ep0_reset(control);
        reply->address = 0;
    } else if (event->setup) {
        mw_ep0_setup(control, event->kind_request, event->value,
                     event->index, event->length);
    } else {
        // Both flags can be pending when a polled IN data packet is followed
        // immediately by the host's OUT status stage.
        if (event->in_complete)
            reply->address = mw_ep0_in_complete(control);
        if (event->status_out)
            mw_ep0_status_out(control, event->length);
    }
    reply->length = mw_ep0_tx_len(control);
    if (reply->length > (int16_t)sizeof(reply->packet))
        reply->length = -2;
    for (int16_t i = 0; i < reply->length; ++i)
        reply->packet[i] = (uint8_t)mw_ep0_tx_byte(control, (uint8_t)i);
    return physically_busy;
}
