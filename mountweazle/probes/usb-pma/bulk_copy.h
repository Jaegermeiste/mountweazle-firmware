// SPDX-License-Identifier: MIT
#ifndef MW_BULK_COPY_H
#define MW_BULK_COPY_H
#include <stdbool.h>
#include <stdint.h>

// AT32F403A USBD, USB_PMA.md configuration C, table at logical offset zero.
// Caller owns the stopped bank, excludes reset/IRQ and checks the live ticket.
// Only copy bytes. No endpoint activation, ACK, HALT change or OUT rearm.
bool mw_bulk_stage_in(volatile uint32_t *pma, const uint8_t *data, unsigned length);
bool mw_bulk_read_out(const volatile uint32_t *pma, uint8_t *data,
                      unsigned capacity, unsigned *length);
#endif
