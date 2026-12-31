// SPDX-License-Identifier: MIT
// Separate reset image. The issuer is compiled for SRAM only and never
// claimed. Copy the physical bank solely as input for foreground recovery.
#define MW_OBSERVE        1
#define MW_CAUGHT_REPLAY  1
#define mw_store_maintain mw_observe
#include "maintenance_sram.c"

volatile uint32_t mw_observation[5];

void mw_observed(uint32_t generation, uint32_t checksum, uint32_t subclass,
                 uint32_t archive);
void mw_observed(uint32_t generation, uint32_t checksum, uint32_t subclass,
                 uint32_t archive)
{
    if (mw_maintenance_progress() || claimed || BANK->cr != FLASH_CR_LOCK || BANK->sr)
        request_denied();
    mw_observation[0] = generation;
    mw_observation[1] = checksum;
    mw_observation[2] = subclass;
    mw_observation[3] = archive;
    mw_observation[4] = OFFER->boot_id;
    cpu_sync();
    scb->aircr = SCB_AIRCR_VECTKEY | SCB_AIRCR_SYSRESETREQ;
    cpu_sync();
    request_denied();
}
