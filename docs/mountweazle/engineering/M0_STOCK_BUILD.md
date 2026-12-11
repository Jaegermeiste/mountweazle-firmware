# M0 stock firmware build evidence

Validated 2026-12-11 in the local Codex session. Firmware version 1.8, project HEAD `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`, branch `mountweazle-dev`. The clean archived tree matched the locally recorded `upstream/master`. Tag `v1.6` (`c839984`) is an ancestor. Validation used independent fresh source copies without changing the stock rules.

## Toolchain and commands

- Ubuntu 26.04.1 LTS, x86_64 WSL2. ARM GNU GCC 14.2.1 (Ubuntu package `15:14.2.rel1-1`), GNU ld 2.45.50.20251209, GNU Make 4.4.1 and SRecord 1.64.D001.
- Make resolved `python3` to the repository virtual environment (Python 3.14.4). `crcmod` 1.7 generated UPD files and `intelhex` 2.3.0 converted HEX to DFU. CI and release workflows declare both packages. The owner authorized installing `intelhex` from PyPI into this environment.
- `make VERBOSE=1 prod-at32f4` and `make VERBOSE=1 debug-at32f4` each exited 0 with zero compiler or linker warnings. Both targets use Cortex-M4 soft float. Commit `7251d36` adds `.thumb_func` before `memcpy_fast` and `memset_fast`.

## Results

| Target | Image | ELF text (B) | ELF data (B) | ELF BSS (B) | DFU (B) |
|---|---|---:|---:|---:|---:|
| prod-at32f4 | Bootloader | 9,444 | 44 | 4,504 | 9,797 |
| prod-at32f4 | Application | 16,056 | 52 | 6,220 | 25,913 |
| debug-at32f4 | Bootloader | 11,112 | 44 | 4,632 | 11,465 |
| debug-at32f4 | Application | 17,672 | 52 | 6,348 | 29,197 |

All 20 ELF, BIN, HEX, UPD and DFU artifacts passed validation. UPD payload and checksums passed. DFU payload, device ID `2e3c:df11` and CRC passed. The earlier stock attempts exited 2 during DFU conversion because `intelhex` was absent. Compared with the earlier partial builds, BIN, HEX, UPD and ELF load images matched byte for byte. Whole ELF hashes differ, with section size differences confined to debug metadata.

Evidence bundle retained locally in Codex outputs as `mountweazle-e6396e9-m0-stock.zip`. Bundle SHA-256 `ca2222fc55d84a2d95855086273b48f825383d526f58eba5de2dce526648db2e`. Its logs, exit codes, artifact sizes, ELF sections and verification report accompany the binaries. The [artifact SHA-256 manifest](M0_STOCK_SHA256SUMS.txt) uses paths relative to the bundle root.

## Acceptance scope

Partial evidence for MW-HW-01 / T-HW-01, MW-ENG-04 / T-ENG-04, MW-ENG-06 / T-ENG-06, MW-TST-01 / T-TST-01 and MW-DIST-04 / T-DIST-04. This build provides static baseline sizes. Mixed C/Rust linkage, runtime resource limits, legacy timing, hardware recovery and physical-media tests remain pending. See [status](../STATUS.md).
