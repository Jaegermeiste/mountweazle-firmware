// SPDX-License-Identifier: MIT
// Disposable sizing link only. Arm RTABI32 memory helpers, soft-float ABI.
// Compile freestanding without builtin/loop substitution to prevent recursion.
#include <stdint.h>
#include <stddef.h>
#include <string.h>

// ARM runtime ABI entry points implemented by this translation unit.
void __aeabi_memcpy(void *, const void *, size_t);
void __aeabi_memmove(void *, const void *, size_t);
void __aeabi_memset(void *, size_t, int);
void __aeabi_memclr(void *, size_t);

void __aeabi_memcpy(void *dst, const void *src, size_t bytes)
{
    // RTABI caller supplies valid byte spans. No Annex K runtime on this target.
    // NOLINTNEXTLINE(clang-analyzer-security.insecureAPI.DeprecatedOrUnsafeBufferHandling)
    memcpy(dst, src, bytes);
}

void __aeabi_memmove(void *dst, const void *src, size_t bytes)
{
    unsigned       char *out = dst;
    const unsigned char *in  = src;
    size_t               i;

    // Flat AT32 address space. Never send overlapping spans to memcpy.
    if ((uintptr_t)out < (uintptr_t)in) {
        for (i = 0; i < bytes; i++)
            out[i] = in[i];
    } else {
        while (bytes) {
            bytes--;
            out[bytes] = in[bytes];
        }
    }
}

void __aeabi_memset(void *dst, size_t bytes, int value)
{
    // Arm reverses the last two arguments relative to ISO C.
    // RTABI caller supplies valid byte spans. No Annex K runtime on this target.
    // NOLINTNEXTLINE(clang-analyzer-security.insecureAPI.DeprecatedOrUnsafeBufferHandling)
    memset(dst, value, bytes);
}

void __aeabi_memclr(void *dst, size_t bytes)
{
    // RTABI caller supplies valid byte spans. No Annex K runtime on this target.
    // NOLINTNEXTLINE(clang-analyzer-security.insecureAPI.DeprecatedOrUnsafeBufferHandling)
    memset(dst, 0, bytes);
}

// Even an aligned variant must accept lengths with a partial final word.
#define ALIGNED_ALIASES(fn) \
    extern __typeof__(fn) fn##4 __attribute__((alias(#fn))); \
    extern __typeof__(fn) fn##8 __attribute__((alias(#fn)))

ALIGNED_ALIASES(__aeabi_memcpy);
ALIGNED_ALIASES(__aeabi_memmove);
ALIGNED_ALIASES(__aeabi_memset);
ALIGNED_ALIASES(__aeabi_memclr);
