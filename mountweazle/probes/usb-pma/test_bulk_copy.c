// SPDX-License-Identifier: MIT
#include <assert.h>
#include <string.h>
#include "bulk_copy.h"

// Independent table and bank offsets from configuration C, USB_PMA.md.
int main(void)
{
    uint32_t pma[256], expected[256];
    uint8_t packet[64], output[66], reference[66];
    unsigned i, n, length;
    for (i = 0; i < sizeof packet; i++)
        packet[i] = (uint8_t)(0xef - i);
    for (n = 0; n <= sizeof packet; n++) {
        memset(pma, 0xa5, sizeof pma);
        pma[16] = 336;
        pma[22] = 400;
        pma[23] = 0x8400 | n;
        for (i = 0; i < 32; i++)
            pma[200+i] = 0xfeed0000u | packet[2*i] | (packet[2*i+1] << 8);
        memcpy(expected, pma, sizeof pma);
        expected[17] = n;
        for (i = 0; i < n; i++) {
            if (!(i & 1))
                expected[168+i/2] = packet[i];
            else
                expected[168+i/2] |= packet[i] << 8;
        }
        assert(mw_bulk_stage_in(pma, packet, n));
        assert(!memcmp(expected, pma, sizeof pma));
        memset(output, 0x99, sizeof output);
        memset(reference, 0x99, sizeof reference);
        length = 999;
        if (n) {
            assert(!mw_bulk_read_out(pma, output+1, n-1, &length));
            assert(length == 999 && !memcmp(reference, output, sizeof output));
        }
        assert(mw_bulk_read_out(pma, output+1, n, &length));
        memcpy(reference+1, packet, n);
        assert(length == n && !memcmp(reference, output, sizeof output));
        assert(!memcmp(expected, pma, sizeof pma));
    }
    assert(!mw_bulk_stage_in(pma, packet, 65));
    assert(!mw_bulk_stage_in(pma, 0, 1));
    assert(!memcmp(expected, pma, sizeof pma));
    length = 999;
    memset(output, 0x77, sizeof output);
    memset(reference, 0x77, sizeof reference);
    for (i = 0; i <= UINT16_MAX; i++) {
        if (i >= 0x8400 && i <= 0x8440)
            continue;
        pma[23] = i;
        assert(!mw_bulk_read_out(pma, output, sizeof output, &length));
        assert(length == 999 && !memcmp(reference, output, sizeof output));
    }
    pma[23] = 0x8401;
    pma[16] = 400;
    pma[22] = 336;
    memcpy(expected, pma, sizeof pma);
    assert(!mw_bulk_stage_in(pma, packet, 1));
    assert(!mw_bulk_read_out(pma, output, sizeof output, &length));
    assert(length == 999 && !memcmp(reference, output, sizeof output));
    assert(!memcmp(expected, pma, sizeof pma));
    return 0;
}
