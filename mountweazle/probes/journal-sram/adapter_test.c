// SPDX-License-Identifier: MIT
#include "adapter.h"
#include <assert.h>

int main(void)
{
    struct journal_clock clock = { .last_tick = 1, .remaining_ticks = 4 };
    struct ep0_control ep = {0};
    struct ep0_reply out;
    struct ep0_event event = { .setup = true, .kind_request = 0x0680,
                               .value = 0x0200, .length = 255 };
    assert(mw_window_step(&clock, &ep, &event, &out, 0, true));
    assert(out.length == 64 && out.packet[0] == 9 && out.packet[2] == 98);
    event = (struct ep0_event){ .in_complete = true };
    assert(mw_window_step(&clock, &ep, &event, &out, 0xffffff, true));
    assert(out.length == 34);
    event = (struct ep0_event){ .setup = true, .in_complete = true,
                                .kind_request = 0x0500, .value = 42 };
    assert(mw_window_step(&clock, &ep, &event, &out, 0xfffffe, true));
    assert(out.address == -1 && out.length == 0 && !clock.expired);
    event.bus_reset = true;
    assert(mw_window_step(&clock, &ep, &event, &out, 0xfffffd, true));
    assert(out.address == 0 && out.length == -1 && clock.expired);
    event = (struct ep0_event){ .in_complete = true };
    assert(!mw_window_step(&clock, &ep, &event, &out, 0xfffffc, false));
    assert(out.address == -1 && out.length == -1 && clock.expired);
    event = (struct ep0_event){ .setup = true, .kind_request = 0x0680,
                               .value = 0x0200, .length = 9 };
    mw_window_step(&clock, &ep, &event, &out, 0xfffffb, false);
    assert(out.length == 9);
    event = (struct ep0_event){ .in_complete = true, .status_out = true };
    mw_window_step(&clock, &ep, &event, &out, 0xfffffa, false);
    assert(ep.phase == 0 && out.length == -1 && clock.expired);
    return 0;
}
