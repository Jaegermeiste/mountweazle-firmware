// SPDX-License-Identifier: MIT
// Unicorn only. The bank controller exists solely in the emulator map.
// No output option in probe_window exports this link.
#define MW_MODEL_BANK    1
#define MW_CAUGHT_REPLAY 1
#include "maintenance_sram.c"

_Static_assert(register_base != FLASH_BASE, "model must never unlock the device controller");
