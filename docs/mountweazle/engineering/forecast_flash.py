# SPDX-License-Identifier: MIT
"""Offline flash sensitivity, never construct or write an expanded update."""
import struct

from check_flash_envelope import (
    APP, FLASH_END, PAGE, PERSIST, RAW_APP_LIMIT, erase_end, packaged_erase_end,
)

# scripts/mk_update.py mk_cat_entry, src/fw_update.c update_prep
FOOTER = struct.calcsize("<2s2BHH")
ALIGN = 4
ENTRY_MAX = (1 << 16) - 1
RAW_FORMAT_MAX = (ENTRY_MAX - FOOTER) // ALIGN * ALIGN
# a73253b retained compact services including PMA. These are not release sizes.
PROFILES = {"production": 40748, "debug": 42356}


def main():
    if not __debug__:
        raise SystemExit("Assertions required")
    for raw in range(ALIGN, RAW_FORMAT_MAX + ALIGN * 2, ALIGN):
        size = raw + FOOTER
        try:
            struct.pack("<2H", size, 4)
        except struct.error:
            assert raw > RAW_FORMAT_MAX
        else:
            assert raw <= RAW_FORMAT_MAX
        try:
            end = packaged_erase_end(b"GW", size)
        except ValueError:
            assert raw > RAW_APP_LIMIT
        else:
            assert raw <= RAW_APP_LIMIT and end <= PERSIST
    for limit in (RAW_APP_LIMIT, RAW_FORMAT_MAX):
        end = erase_end(b"GW", limit + FOOTER, FLASH_END)
        print("raw", limit, "erase end", hex(end), "overlap pages",
              max(0, end - PERSIST) // PAGE)
        for profile, used in PROFILES.items():
            print(profile, "margin", limit - used)
    # Sensitivity only. Larger slots require a different update path.
    for kib in (96, 128, 160):
        boundary = APP + kib * 1024 + PAGE
        print("hypothetical slot KiB", kib, "after guard KiB",
              (FLASH_END - boundary) // 1024)
    for growth_kib in (4, 8, 16, 24, 32, 64):
        print("net growth KiB", growth_kib, "stock / format remaining bytes")
        for profile, used in PROFILES.items():
            projected = used + growth_kib * 1024
            print(profile, RAW_APP_LIMIT - projected, RAW_FORMAT_MAX - projected)


if __name__ == "__main__":
    main()
