// SPDX-License-Identifier: MIT
#include "../../quality/check.h"
#include "compact_memory.c"

enum {
    MAX_LENGTH   = 129,
    MAX_OFFSET   =  16,
    BUFFER_BYTES = MAX_LENGTH + MAX_OFFSET + 1
};

int main(void)
{
    _Alignas(8) unsigned char expected[BUFFER_BYTES], actual[BUFFER_BYTES];
    _Alignas(8) unsigned char source[BUFFER_BYTES];
    size_t                    i, dst, src, n;

    for (i = 0; i < BUFFER_BYTES; i++)
        source[i] = (unsigned char)(i * 37 + 11);
    for (n = 0; n <= MAX_LENGTH; n++) {
        for (dst = 0; dst <= MAX_OFFSET; dst++) {
            memset(actual,   0xa5, sizeof actual);
            memset(expected, 0xa5, sizeof expected);
            __aeabi_memset(actual + dst,   n,    0x1ff);
            memset        (expected + dst, 0xff, n);
            MW_CHECK(!memcmp(actual, expected, sizeof actual));
            __aeabi_memclr(actual + dst, n);
            memset(expected + dst, 0, n);
            MW_CHECK(!memcmp(actual, expected, sizeof actual));
            for (src = 0; src <= MAX_OFFSET; src++) {
                memset(actual,   0xa5, sizeof actual);
                memset(expected, 0xa5, sizeof expected);
                __aeabi_memcpy(actual + dst,   source + src, n);
                memcpy        (expected + dst, source + src, n);
                MW_CHECK(!memcmp(actual, expected, sizeof actual));
                memcpy(actual,   source, sizeof actual);
                memcpy(expected, source, sizeof expected);
                __aeabi_memmove(actual + dst,   actual + src,   n);
                memmove        (expected + dst, expected + src, n);
                MW_CHECK(!memcmp(actual, expected, sizeof actual));
            }
        }
    }
    return 0;
}
