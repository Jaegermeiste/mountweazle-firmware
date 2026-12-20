// SPDX-License-Identifier: MIT
#include "../../quality/check.h"
#include <string.h>
#include "bulk_copy.h"

// Independent table and bank offsets from configuration C, USB_PMA.md.
// Exhaust all register snapshots against independent register bit masks.
static void test_plan(void)
{
    unsigned old, direction, action;
    for (direction = 0; direction < 2; direction++) {
        uint8_t ep = direction ? 0x05 : 0x84;
        unsigned status = direction ? 0x3000 : 0x0030;
        unsigned toggle = direction ? 0x4000 : 0x0040;
        unsigned stall = direction ? 0x1000 : 0x0010;
        unsigned nak = direction ? 0x2000 : 0x0020;
        for (old = 0; old <= UINT16_MAX; old++) {
            unsigned fixed = old & ~(status | 0x4040u);
            for (action = MW_HALT; action <= MW_ARM; action++) {
                unsigned plan = mw_bulk_plan((uint16_t)old, ep, (enum mw_bulk_change)action);
                unsigned expected = action == MW_ARM ? status : action == MW_HALT ? stall : nak;
                unsigned after;
                if (fixed != (ep & 15u) || ((old & status) != nak &&
                    ((old & status) != stall || action == MW_ARM))) {
                    MW_CHECK(!plan);
                    continue;
                }
                MW_CHECK((plan & 0x8f8f) == (0x8080 | (ep & 15u)));
                after = old ^ (plan & 0x7070);
                MW_CHECK((after & status) == expected);
                MW_CHECK((after & toggle) == (action == MW_CLEAR_DATA0 ? 0 : (old & toggle)));
                MW_CHECK(((after ^ old) & ~(status | toggle)) == 0);
            }
        }
    }
    MW_CHECK(!mw_bulk_plan(0x24, 4, MW_ARM));
    MW_CHECK(!mw_bulk_plan(0x24, 0x84, 0));
}

int main(void)
{
    uint32_t pma[256], expected[256];
    uint8_t packet[64], output[66], reference[66];
    unsigned i, n, length;
    test_plan();
    for (i = 0; i < sizeof packet; i++)
        packet[i] = (uint8_t)(0xef - i);
    for (n = 0; n <= sizeof packet; n++) {
        memset(pma, 0xa5, sizeof pma);
        pma[16] = 336;
        pma[22] = 400;
        pma[23] = 0x8400 | n;
        for (i = 0; i < 32; i++)
            pma[200+i] = 0xfeed0000u | packet[2*i] | ((uint32_t)packet[2*i+1] << 8);
        memcpy(expected, pma, sizeof pma);
        expected[17] = n;
        for (i = 0; i < n; i++) {
            if (!(i & 1))
                expected[168+i/2] = packet[i];
            else
                expected[168+i/2] |= (uint32_t)packet[i] << 8;
        }
        MW_CHECK(mw_bulk_stage_in(pma, packet, n));
        MW_CHECK(!memcmp(expected, pma, sizeof pma));
        memset(output, 0x99, sizeof output);
        memset(reference, 0x99, sizeof reference);
        length = 999;
        if (n) {
            MW_CHECK(!mw_bulk_read_out(pma, output+1, n-1, &length));
            MW_CHECK(length == 999 && !memcmp(reference, output, sizeof output));
        }
        MW_CHECK(mw_bulk_read_out(pma, output+1, n, &length));
        memcpy(reference+1, packet, n);
        MW_CHECK(length == n && !memcmp(reference, output, sizeof output));
        MW_CHECK(!memcmp(expected, pma, sizeof pma));
    }
    MW_CHECK(!mw_bulk_stage_in(pma, packet, 65));
    MW_CHECK(!mw_bulk_stage_in(pma, 0, 1));
    MW_CHECK(!memcmp(expected, pma, sizeof pma));
    length = 999;
    memset(output, 0x77, sizeof output);
    memset(reference, 0x77, sizeof reference);
    for (i = 0; i <= UINT16_MAX; i++) {
        if (i >= 0x8400 && i <= 0x8440)
            continue;
        pma[23] = i;
        MW_CHECK(!mw_bulk_read_out(pma, output, sizeof output, &length));
        MW_CHECK(length == 999 && !memcmp(reference, output, sizeof output));
    }
    pma[23] = 0x8401;
    pma[16] = 400;
    pma[22] = 336;
    memcpy(expected, pma, sizeof pma);
    MW_CHECK(!mw_bulk_stage_in(pma, packet, 1));
    MW_CHECK(!mw_bulk_read_out(pma, output, sizeof output, &length));
    MW_CHECK(length == 999 && !memcmp(reference, output, sizeof output));
    MW_CHECK(!memcmp(expected, pma, sizeof pma));
    return 0;
}
