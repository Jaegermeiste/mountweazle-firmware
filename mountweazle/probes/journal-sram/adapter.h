// SPDX-License-Identifier: MIT
#include <stdint.h>
#include <stdbool.h>

struct ep0_control {
    uint8_t phase, address, pending_address, offset, limit;
};

// A bounded snapshot taken by the future PMA adapter. Reset supersedes all
// old flags; a fresh setup supersedes any completion from the previous setup.
struct ep0_event {
    bool bus_reset, setup, in_complete, status_out;
    uint16_t kind_request, value, index, length;
};

struct ep0_reply {
    int16_t address, length;
    uint8_t packet[64];
};

struct journal_clock {
    uint32_t last_tick, remaining_ticks;
    bool expired;
};

bool mw_window_step(struct journal_clock *, struct ep0_control *,
                    const struct ep0_event *, struct ep0_reply *,
                    uint32_t down_tick, bool physically_busy);
