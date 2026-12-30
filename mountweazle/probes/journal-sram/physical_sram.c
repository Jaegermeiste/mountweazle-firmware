// SPDX-License-Identifier: MIT
// Private V4.1 maintenance link. Only an explicitly sealed one-page
// request can reach bank 1. There is no USB or stock boot entry.
#define MW_PHYSICAL_BANK 1
#define MW_CAUGHT_REPLAY 1
#include "maintenance_sram.c"

_Static_assert(register_base == 0x40022000,  "bank 1 controller");
_Static_assert(store_address == 0x08024800,  "CCT7 store");
_Static_assert(sizeof(mw_bank_report) == 20, "host report ABI");
