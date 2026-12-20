// SPDX-License-Identifier: MIT
#ifndef MW_HOST_CHECK_H
#define MW_HOST_CHECK_H

#include <stdio.h>
#include <stdlib.h>

// Host fixtures must exercise the same operation exactly once under NDEBUG.
#define MW_STR_INNER(n) #n
#define MW_STR(n) MW_STR_INNER(n)
#define MW_CHECK(condition)                                                    \
  do {                                                                         \
    if (!(condition)) {                                                        \
      fputs(__FILE__ ":" MW_STR(__LINE__) ": check failed: " #condition "\n",  \
            stderr);                                                           \
      abort();                                                                 \
    }                                                                          \
  } while (0)
#endif
