// SPDX-License-Identifier: MIT
#include "check.h"
#include "layout.h"
#include <stddef.h>
int LLVMFuzzerTestOneInput(const uint8_t *, size_t);
int LLVMFuzzerTestOneInput(const uint8_t *data, size_t input_bytes) {
  enum { table_bytes = 64, endpoint_count = 8, max_packet = 64 };
  const unsigned caps[] = {512, 768, 1024, 1280};
  if (input_bytes < 2)
    return 0;
  struct pma_cursor cursor = {
      table_bytes, caps[data[0] % (sizeof caps / sizeof caps[0])], 0};
  for (size_t i = 1; i + 3 < input_bytes; i += 4) {
    unsigned endpoint = data[i], receive = data[i + 1] & 1,
             packet_bytes = data[i + 2], banks = data[i + 3];
    struct pma_cursor old = cursor;
    const struct pma_slot sentinel = {100, 200, 300};
    struct pma_slot slot = sentinel;
    unsigned stride = packet_bytes + (packet_bytes % 2);
    int expected = endpoint < endpoint_count &&
                   !(old.endpoints & (1u << endpoint)) && packet_bytes >= 1 &&
                   packet_bytes <= max_packet && (banks == 1 || banks == 2) &&
                   old.end + banks * stride <= old.capacity;
    int ok =
        pma_reserve(&cursor, endpoint, receive, packet_bytes, banks, &slot);
    MW_CHECK(ok == expected && cursor.capacity == old.capacity);
    if (ok) {
      MW_CHECK(slot.start == old.end && slot.stride == stride &&
               cursor.end == old.end + banks * stride);
      MW_CHECK(cursor.end <= cursor.capacity && !(cursor.end & 1) &&
               cursor.endpoints == (old.endpoints | (1u << endpoint)));
      unsigned rx_count = slot.rx_count;
      unsigned decoded = (rx_count & 0x8000)
                             ? 32 * (1 + ((rx_count >> 10) & 31))
                             : 2 * (rx_count >> 10);
      MW_CHECK(decoded == (receive ? stride : 0));
    } else {
      MW_CHECK(cursor.end == old.end && cursor.endpoints == old.endpoints);
      MW_CHECK(slot.start == sentinel.start && slot.stride == sentinel.stride &&
               slot.rx_count == sentinel.rx_count);
    }
  }
  return 0;
}
