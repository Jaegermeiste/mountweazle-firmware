/* SPDX-License-Identifier: MIT */
#include "probe.h"

void __real_stm32_init(void);

/** GNU ld redirects the application's existing call here in the proof ELF.
 * Check the C-to-Rust result before starting the original MCU initialization.
 */
void __wrap_stm32_init(void) {
  if (mw_m0_crc8_byte(0, 1) != 0x07)
    __builtin_trap();
  __real_stm32_init();
}
