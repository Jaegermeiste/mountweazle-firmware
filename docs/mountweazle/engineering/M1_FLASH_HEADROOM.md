# M1 application flash and foreground BOT copies

2026-12-15 · Local work on `e83d9c3`, issues #11, #24, #25, #27.
MW-ENG-03/06, MW-USB-01/03, MW-SEC-01, MW-LOG-02, MW-REL-02.
T-ENG-03/06, T-USB-01, T-SEC-01. ADR-003/004/015/018.
M1 remains open. These are disposable sizing links and synthetic tests.

## Reproduce

From the repository root with the existing virtual environment and installed
stable Rust 1.100.1 and Arm GCC 14.2.1, run

```sh
export PATH="$PWD/.venv/bin:$PATH" RUSTUP_TOOLCHAIN=stable
python3 -B mountweazle/probes/journal-sram/probe_window.py
python3 -B mountweazle/probes/journal-sram/probe_window.py --compare-size
```

The [probe](../../../mountweazle/probes/journal-sram/probe_window.py)
archives stock `e6396e9` and retains the [published service roots](M1_WINDOWS_AND_BULK.md)
from `bf27f8a`. The upstream change [749c4c6](https://github.com/keirf/greaseweazle-firmware/commit/749c4c67a437973f5d26ad0fd2f42d8efa34a808)
only documents legacy framing and reserves third-party codes and indexes
0xF0–0xFF. It assigns no USB identity. Neither the pinned baseline nor the
48 KiB update limit changes. The fork's [weekly check](../../../.github/workflows/upstream-watch.yml)
found one missing commit on each branch before integration and
[passed afterwards](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49616450941).

## Measured flash in bytes

The core dependency stays at z, one codegen unit, panic abort. Only final
Rust optimization changes under fat LTO. Each variant forces a fresh link.
The final two rows additionally retain both foreground PMA copies.

| Final optimization and helpers | Prod | Free | Debug | Free |
|---|---:|---:|---:|---:|
| z, existing | 43,248 | 5,904 | 44,856 | 4,296 |
| s, existing | 41,920 | 7,232 | 43,528 | 5,624 |
| z, compact | 40,184 | 8,968 | 41,792 | 7,360 |
| s, compact | 38,856 | 10,296 | 40,464 | 8,688 |
| s, existing plus PMA | 42,088 | 7,064 | 43,696 | 5,456 |
| s, compact plus PMA | 39,024 | 10,128 | 40,632 | 8,520 |

All rows retained nine service roots, the EP0 and upper storage probes,
19,168/19,296 B lower static SRAM, 128 KiB legacy ring allowance and 8 KiB
of the upper 64 KiB. No new IRQ, DMA, flash page or stack reservation.
The ordinary dependency failed the guard at 62,160/63,768 B as expected.
The isolated window is 2,076 B. Forbidden foreground calls and constant
references still failed the link. Stack peaks, latency, wear and runtime
fit remain unmeasured. Temporary ELFs are discarded.

## Interpretation and limits

Prefer final s for subsequent sizing. It saves 1,328 B without changing
runtime providers. Explicit LLVM machine outlining, function merging and
IR outlining individually gave no savings at z. Disabling machine outlining
cost 88 B in both profiles on this compiler.

The [compact helpers](../../../mountweazle/probes/journal-sram/compact_memory.c)
save another 3,064 B by replacing duplicate Rust memory routines in the
comparison only. Follow [Arm RTABI32 memory helpers](https://github.com/ARM-software/abi-aa/blob/main/rtabi32/rtabi32.rst)
for argument order, aliases and arbitrary lengths. The object imports only
stock memcpy and memset. Overlap uses directional byte loops. Check the
final aliases, imports, window isolation and absence of duplicate Rust
helpers on every toolchain change. The [host differential](../../../mountweazle/probes/journal-sram/compact_memory_test.c)
covers lengths 0–129, offsets 0–16, both overlap directions, equal pointers,
fill truncation and guards against libc. Host execution uses host libc.
Before adoption, execute the actual Thumb helpers and stock assembly against
independent vectors, check register preservation and measure worst-case
interrupt and streaming cost. Keep the existing providers available.

[Configuration C](USB_PMA.md) uses single banks at logical bytes 336–399
for IN 0x84 and 400–463 for OUT 0x05. The [copy probe](../../../mountweazle/probes/usb-pma/bulk_copy.c)
costs 168 B. It assumes exclusive foreground ownership and a stopped bank.
The [test](../../../mountweazle/probes/usb-pma/test_bulk_copy.c) checks 0–64 B,
odd tails, exact counts, short destinations, swapped addresses, adjacent
banks and all 65,471 invalid RX count encodings. No descriptor-derived
pointer is followed. The next integration must serialize ticket validation
with reset, HALT, DATA0, actual ACK and rearm. Keep these copies outside
the flash-busy window. No live endpoint or physical device was used.

Both host C suites passed with address and undefined-behavior sanitizers
(`-Os -fsanitize=address,undefined -no-pie`). Layouts A–G passed. Core format,
Clippy with warnings denied, 80 tests per debug/release profile and both
Thumb builds passed. The mixed harness and three EP0 tests passed. Windows
binding, recovery and device timing remain open. PID request
[1457](https://github.com/pidcodes/pidcodes.github.com/pull/1457) is pending.
