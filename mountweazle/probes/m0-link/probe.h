/* SPDX-License-Identifier: MIT */
#ifndef MW_M0_PROBE_H
#define MW_M0_PROBE_H
#include <stdint.h>

/** Advance a caller-owned CRC-8/SMBUS state by one byte. All values are valid.
 * Pure, bounded and reentrant. Takes no buffer, DMA ownership or IRQ locks.
 */
uint8_t mw_m0_crc8_byte(uint8_t remainder, uint8_t byte);

#endif
