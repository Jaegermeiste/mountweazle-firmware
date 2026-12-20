// SPDX-License-Identifier: MIT
#include "check.h"
#include "layout.h"
#include <stddef.h>
int LLVMFuzzerTestOneInput(const uint8_t *, size_t);
int LLVMFuzzerTestOneInput(const uint8_t *data, size_t n) {
  enum { table_bytes = 64, endpoint_count = 8, max_packet = 64 };
  const unsigned caps[] = {512, 768, 1024, 1280};
  if (n < 2)
    return 0;
  struct pma_cursor p = {table_bytes,
                         caps[data[0] % (sizeof caps / sizeof caps[0])], 0};
  for (size_t i = 1; i + 3 < n; i += 4) {
    unsigned ep = data[i], rx = data[i + 1] & 1, m = data[i + 2],
             b = data[i + 3];
    struct pma_cursor old = p;
    const struct pma_slot sentinel = {100, 200, 300};
    struct pma_slot slot = sentinel;
    unsigned stride = m + (m % 2);
    int expected = ep < endpoint_count && !(old.endpoints & (1u << ep)) &&
                   m >= 1 && m <= max_packet && (b == 1 || b == 2) &&
                   old.end + b * stride <= old.capacity;
    int ok = pma_reserve(&p, ep, rx, m, b, &slot);
    MW_CHECK(ok == expected && p.capacity == old.capacity);
    if (ok) {
      MW_CHECK(slot.start == old.end && slot.stride == stride &&
               p.end == old.end + b * stride);
      MW_CHECK(p.end <= p.capacity && !(p.end & 1) &&
               p.endpoints == (old.endpoints | (1u << ep)));
      unsigned c = slot.rx_count;
      unsigned decoded =
          (c & 0x8000) ? 32 * (1 + ((c >> 10) & 31)) : 2 * (c >> 10);
      MW_CHECK(decoded == (rx ? stride : 0));
    } else {
      MW_CHECK(p.end == old.end && p.endpoints == old.endpoints);
      MW_CHECK(slot.start == sentinel.start && slot.stride == sentinel.stride &&
               slot.rx_count == sentinel.rx_count);
    }
  }
  return 0;
}
