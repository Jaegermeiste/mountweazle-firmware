#include "../../quality/check.h"
#include <stdio.h>
#include "layout.h"

/* Reserve EP0 as one register with one TX and one equal-sized RX bank. */
static unsigned layout(unsigned cap, unsigned notification, unsigned cdc_banks,
                       unsigned msc_banks, unsigned msc_size)
{
    struct pma_cursor p = {64, cap, 0};
    struct pma_slot   s;
    MW_CHECK(pma_reserve(&p, 0, 1, 64, 2, &s));
    MW_CHECK(s.start == 64 && s.rx_count == 0x8400 && p.end == 192);
    if (notification && !pma_reserve(&p, 1, 0, notification, 1, &s))
        return 0;
    if (cdc_banks && (!pma_reserve(&p, 2, 1, 64, cdc_banks, &s)
                      || !pma_reserve(&p, 3, 0, 64, cdc_banks, &s)))
        return 0;
    if (msc_banks && (!pma_reserve(&p, 4, 0, msc_size, msc_banks, &s)
                      || !pma_reserve(&p, 5, 1, msc_size, msc_banks, &s)))
        return 0;
    return p.end;
}

/* Mount split BOT uses the last two registers for diagnostics. */
static void split_layout(unsigned capacity)
{
    enum { primary_end = 464, packet = 64, diagnostic_end = primary_end + 2 * packet };
    struct pma_cursor cursor = {layout(capacity, 16, 1, 1, packet), capacity, 0x3f};
    struct pma_slot   slot   = {0};
    MW_CHECK(cursor.end == primary_end);
    if (capacity < primary_end + packet) {
        MW_CHECK(!pma_reserve(&cursor, 6, 0, packet, 1, &slot));
        MW_CHECK( cursor.end == primary_end && cursor.endpoints == 0x3f);
        return;
    }
    MW_CHECK(pma_reserve(&cursor, 6, 0, packet, 1, &slot));
    MW_CHECK(slot.start == primary_end);
    if (capacity < diagnostic_end) {
        MW_CHECK(!pma_reserve(&cursor, 7, 1, packet, 1, &slot));
        MW_CHECK( cursor.end == primary_end + packet && cursor.endpoints == 0x7f);
        MW_CHECK( slot.start == primary_end);
        return;
    }
    MW_CHECK(pma_reserve(&cursor, 7, 1, packet, 1, &slot));
    MW_CHECK(slot.start == primary_end + packet && slot.rx_count == 0x8400);
    MW_CHECK(cursor.end == diagnostic_end && cursor.endpoints == 0xff);
}

int main(void)
{
    unsigned          cap, n;
    struct pma_cursor p = {64, 128, 0};
    struct pma_slot   s = {0};
    for (n = 1; n <= 64; n++) {
        p = (struct pma_cursor){64, 128, 0};
        MW_CHECK( pma_reserve(&p, 7, 1, n, 1, &s));
        MW_CHECK( s.stride >= n && s.start == 64 && !(s.stride & 1));
        MW_CHECK( s.rx_count == (n > 62 ? 0x8400u : ((n+1)/2 << 10)));
        MW_CHECK(!pma_reserve(&p, 7, 0, 2, 1, &s));
    }
    MW_CHECK(!pma_reserve(&p, 6, 1, 1, 1, &s) && p.end == 128 && s.start == 64);
    p = (struct pma_cursor){65, 1280, 0};
    MW_CHECK(!pma_reserve(&p, 0, 0, 64, 1, &s));
    p.end = 62;
    MW_CHECK(!pma_reserve(&p, 0, 0, 64, 1, &s));
    p.end = 64;
    MW_CHECK(!pma_reserve(&p, 8, 0, 64, 1, &s));
    MW_CHECK(!pma_reserve(&p, 0, 0, 65, 1, &s));
    MW_CHECK(!pma_reserve(&p, 0, 0, 0, 1, &s));
    MW_CHECK(!pma_reserve(&p, 0, 0, 64, 3, &s));
    split_layout(591);
    split_layout(592);
    for (cap = 512; cap <= 1280; cap += 256) {
        split_layout(cap);
        MW_CHECK(layout(cap, 0, 2, 0, 0) == 448);
        MW_CHECK(layout(cap, 0, 0, 1, 64) == 320);
        MW_CHECK(layout(cap, 16, 1, 1, 64) == 464);
        MW_CHECK(layout(cap, 16, 2, 1, 64) == (cap == 512 ? 0u : 592u));
        MW_CHECK(layout(cap, 16, 2, 2, 64) == (cap == 512 ? 0u : 720u));
        MW_CHECK(layout(cap, 16, 2, 1, 16) == 496);
        MW_CHECK(layout(cap, 0, 2, 1, 64) == (cap == 512 ? 0u : 576u));
    }
    puts("PASS: capacities, endpoint ownership, bounds, RX encoding, layouts A-G");
}
