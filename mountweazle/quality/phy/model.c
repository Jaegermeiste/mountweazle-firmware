// SPDX-License-Identifier: MIT
#include "model.h"
#include <stddef.h>

_Static_assert(sizeof(struct mw_job) == 5 && _Alignof(struct mw_job) == 1 &&
                   offsetof(struct mw_job, select) == 1 && offsetof(struct mw_job, step) == 2 &&
                   offsetof(struct mw_job, transfer) == 3 && offsetof(struct mw_job, track_zero_n) == 4,
               "Rust job layout");
_Static_assert(sizeof(struct mw_pins) == 3 && _Alignof(struct mw_pins) == 1 &&
                   offsetof(struct mw_pins, protected_n) == 1 && offsetof(struct mw_pins, enable_n) == 2,
               "Rust sample layout");

struct mw_job mw_sim_apply(struct mw_job job, struct mw_pins first, struct mw_pins second)
{
    const struct mw_job off = {0};
    if (job.motors > 3 || job.select > 2 || job.step > 2 || job.transfer > 2)
        return off;
    if (!job.step && !job.transfer)
        return job;
    if (!job.select || (job.transfer && (job.step || !(job.select & job.motors))))
        return off;

    /* Recheck the selected connector at dispatch, after Rust admission. */
    const struct mw_pins pins = job.select == 1 ? first : second;
    if (pins.track_zero_n > 1 || (job.step == 1 && !pins.track_zero_n))
        return off;
    if (job.transfer && pins.track_zero_n != job.track_zero_n)
        return off;
    if (job.transfer == 2 && (pins.protected_n != 1 || pins.enable_n != 0))
        return off;
    return job;
}
