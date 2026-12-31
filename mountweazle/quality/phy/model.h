// SPDX-License-Identifier: MIT
#ifndef MW_SIM_PHY_MODEL_H
#define MW_SIM_PHY_MODEL_H
#include <stdint.h>

/* Synthetic inputs, active low. Other values mean unknown. */
struct mw_pins {
    uint8_t track_zero_n, protected_n, enable_n;
};

/* Bit 0 = connector 0, bit 1 = connector 1. At most one selection.
 * STEP is 0 (none), 1 (toward zero), 2 (away). Transfer is idle, read or write (0/1/2).
 * Foreground, by value, same turn only. No retained state or buffers.
 * Return the accepted job or all outputs off on veto. No GPIO access. */
struct mw_job {
    uint8_t motors, select, step, transfer, track_zero_n;
};

struct mw_job mw_sim_apply(struct mw_job job, struct mw_pins first, struct mw_pins second);

#endif
