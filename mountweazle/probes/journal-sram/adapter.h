// SPDX-License-Identifier: MIT
#include <stdint.h>
#include <stdbool.h>

#define MW_SERIAL_CHARS 24
struct ep0_control {
    uint8_t phase, address, pending_address, offset, limit, descriptor;
    uint8_t serial[MW_SERIAL_CHARS]; /* uppercase hex, initialized before attach */
};

// A bounded snapshot taken by the future PMA adapter. Reset supersedes all
// old flags; a fresh setup supersedes any completion from the previous setup.
struct ep0_event {
    bool     bus_reset, setup, in_complete, status_out;
    uint16_t kind_request, value, index, length;
};

struct ep0_reply {
    int16_t address, length;
    uint8_t packet[64];
};

struct journal_clock {
    uint32_t last_tick, remaining_ticks;
    bool     expired;
};

bool mw_window_step(struct journal_clock *, struct ep0_control *,
                    const struct ep0_event *, struct ep0_reply *,
                    uint32_t down_tick, bool physically_busy);

// Register addresses are supplied by the target wrapper. PMA uses one CPU
// word per two logical bytes on the 403A USBD peripheral. EP0 owns the first
// descriptor and two fixed 64-byte banks at logical offsets 64 and 128.
struct ep0_registers {
    volatile uint32_t *istr, *endpoint, *address, *table, *pma;
};

bool mw_ep0_poll_registers(const struct ep0_registers *, struct journal_clock *,
                           struct ep0_control *, uint32_t, bool);
