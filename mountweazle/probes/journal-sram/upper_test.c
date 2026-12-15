/* SPDX-License-Identifier: MIT */
#include <assert.h>
#include "upper.h"

int main(void)
{
    struct upper_gate gate = {0};
    unsigned int i;
    for (i = 0; i < 16; i++) {
        unsigned int clocks = i & 3, channels = (i >> 2) & 1;
        int idle = i >> 3;
        int expected = idle && clocks == 1 && !channels;
        assert(upper_claim(&gate, 7, 224, 0x20008000, 0x20008000, 131072,
                           clocks, channels, idle) == expected);
        assert(gate.held == (unsigned int)expected);
        if (expected) {
            assert(!upper_claim(&gate, 7, 224, 0x20008000, 0x20008000, 131072,
                                1, 0, 1));
            upper_release(&gate);
        }
    }
    assert(!upper_claim(&gate, 5, 224, 0x20008000, 0x20008000, 131072, 1, 0, 1));
    assert(!upper_claim(&gate, 7, 96, 0x20008000, 0x20008000, 131072, 1, 0, 1));
    assert(!upper_claim(&gate, 7, 224, 0x20008004, 0x20008004, 131072, 1, 0, 1));
    assert(!upper_claim(&gate, 7, 224, 0x20008000, 0x20008004, 131072, 1, 0, 1));
    assert(!upper_claim(&gate, 7, 224, 0x20008000, 0x20008000, 65536, 1, 0, 1));
    assert(upper_claim(&gate, 7, 224, 0x20008000, 0x20008000, 131072, 1, 0, 1));
    return 0;
}
