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

// Return a write plan only. Zero means reject and must never be written.
// Serialize snapshot, ticket checks and application against reset and IRQ.
// Class reset by itself must not change either HALT or the data toggle.
enum mw_bulk_change { MW_HALT = 1, MW_CLEAR_DATA0, MW_ARM };
uint16_t mw_bulk_plan(uint16_t snapshot, uint8_t endpoint, enum mw_bulk_change change);
// Configuration C only. Same ownership rules as BOT. A zero plan means
// stop. The caller retains the original ticket through physical completion.
uint16_t mw_cdc_plan(const volatile uint32_t *pma, uint16_t snapshot, uint8_t endpoint);
bool     mw_cdc_stage_in(volatile uint32_t *pma, const uint8_t *data, unsigned length);
bool mw_cdc_read_out(const volatile uint32_t *pma, uint8_t *data,
                     unsigned capacity, unsigned *length);

// Split fixture only. Pass verified logical PMA capacity, never CPU aperture
// size. Require an active split attachment, serialized ownership and a live
// ticket. On rejection discard all pending plans and drain before reuse.
bool mw_split_layout(const volatile uint32_t *pma, unsigned logical_bytes);
bool mw_split_stage_in(volatile uint32_t *pma, unsigned logical_bytes, uint8_t endpoint,
                       const uint8_t *data, unsigned length);
bool mw_split_read_out(const volatile uint32_t *pma, unsigned logical_bytes, uint8_t endpoint,
                       uint8_t *data, unsigned capacity, unsigned *length);
uint16_t mw_split_plan(const volatile uint32_t *pma, unsigned logical_bytes,
                       uint16_t snapshot, uint8_t endpoint, unsigned action);
// Serialized split IRQ only. Pass the base and original ISTR. Zero invalidates
// the whole batch. Recheck reset before applying any foreground plans.
uint32_t mw_split_capture(volatile uint32_t *usbd, uint32_t status);
#endif
