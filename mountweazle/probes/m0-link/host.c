/* SPDX-License-Identifier: MIT */
#include "probe.h"
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void __wrap_stm32_init(void);
uint8_t __real_mw_m0_crc8_byte(uint8_t state, uint8_t byte);
static bool inject_fault;
static unsigned init_calls;

/* GNU ld substitutes this only in the host fixture. */
uint8_t __wrap_mw_m0_crc8_byte(uint8_t state, uint8_t byte) {
  uint8_t result = __real_mw_m0_crc8_byte(state, byte);
  return inject_fault ? (uint8_t)(result ^ 1u) : result;
}

/* The independent fault test expects a trap before this point. */
void __real_stm32_init(void) {
  if (inject_fault)
    exit(2);
  ++init_calls;
}

/* Polynomial long division provides an independent oracle for all input pairs.
 */
static uint8_t remainder_by_division(uint8_t state, uint8_t byte) {
  unsigned dividend = (unsigned)(state ^ byte) << 8;
  for (int bit = 15; bit >= 8; --bit) {
    if (dividend & (1u << bit))
      dividend ^= 0x107u << (bit - 8);
  }
  return (uint8_t)dividend;
}

int main(int argc, char **argv) {
  inject_fault = argc == 2 && strcmp(argv[1], "--fault") == 0;
  __wrap_stm32_init();
  if (inject_fault || init_calls != 1)
    return 1;
  for (unsigned state = 0; state <= UINT8_MAX; ++state) {
    for (unsigned byte = 0; byte <= UINT8_MAX; ++byte) {
      if (mw_m0_crc8_byte(state, byte) != remainder_by_division(state, byte)) {
        fputs("CRC mismatch in the exhaustive ABI check\n", stderr);
        return 1;
      }
    }
  }
  puts("PASS: 65536 C-to-Rust state/byte pairs");
  return 0;
}
