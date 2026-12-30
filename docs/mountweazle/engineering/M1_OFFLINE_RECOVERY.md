# Offline recovery, SRAM ownership and synthetic USB checks

2026-12-15 · Development base `f4d1e26` · M1 remains open. These are local
simulations and disposable target links. The [stock bench](STOCK_BENCH.md)
records the earlier information-only board tests. No board was accessed here.

## Update and recovery (#45, MW-REL-02)

Run from the repository root with Ubuntu Greaseweazle 1.23+dfsg installed.
Supply the original two archives from the [flash assessment](FLASH_UPDATE_ENVELOPE.md).

```sh
/usr/bin/python3 -B mountweazle/probes/wsl/test_reconnect.py
/usr/bin/python3 -B mountweazle/probes/wsl/offline_update.py "$STOCK_ZIP" "$RECOVERY_ZIP"
```

The fixture checks both archive and selected application SHA-256 values.
It runs the installed updater's file selection and version policy with simulated
serial, forwarding, board state and flash. The reopen adapter exercises the
bounded WSL transition code with the expected version for each mode. The
fixture requires the pinned updater's positive completion text before normal
return to the application. An exit code alone can hide a CRC failure.
The stock information-only CLI still expects 1.6. There is no live update mode.

Four reconnect tests passed. Normal 1.6 to 1.8 and explicit 1.8 to 1.6
transfers succeeded in simulation. A downgrade without override was skipped.
Each direction passed 19 failure and restore scenarios, covering eight
page-erase boundaries, seven halfword cuts including the final write before
acknowledgement, CRC rejection, lost acknowledgement, changed identity and
wrong application version. The fixture checks for a single transfer, preservation
outside the rounded application erase span, CRC cleanup and rejection of an
unexpected return identity or version. A separate simulated session starts
with independently confirmed loader access and restores the original image
through the updater. It checks application bytes and preservation of the
bootloader, guard and persistent region. Recovery is never an automatic retry.

**An interrupted application may be selected for execution.** In both
`c839984` and `e6396e9`, `src/fw_update.c` checks for a non-erased initial
stack word before jumping when loader entry was neither requested nor
strapped. Six incomplete programmed images per direction passed this check.
The final programmed halfword case had complete bytes but no acknowledgement.
Never infer safe restart from the vector or assume power cycling restores
loader access. Physical jumper recovery, actual loader binary equivalence,
USB timing, brownouts and real flash contents remain unverified. Before any
live trial require separate authorization, a known forced-entry route and
verified backup or the approved explicitly confirmed reset fallback.

## Synchronous SRAM experiment (#27, MW-ENG-03/06, ADR-003/015)

The [link probe](../../../mountweazle/probes/journal-sram/probe_window.py)
adds a foreground guard only to disposable AT32 application sources at
`e6396e9`. The linker reserves 64 KiB NOLOAD at [0x20028000, 0x20038000).
The C owner checks series 7, 224 KiB, aligned lower end, exact 128 KiB
ring placement, inactive floppy state, DMA1 clock on, DMA2 clock off and
all seven DMA1 channels disabled. A short interrupt-masked claim excludes
nested callers. The guarded floppy dispatch cannot start DMA during the
lease. Rust initializes the span outside the interrupt mask and borrows
storage only until synchronous return. This is a destructive initialization
of disposable RAM, unsuitable for repeated use over live journal data.

The host gate covered 16 state combinations, nested acquisition, release,
wrong series, density, placement and ring length. The ARM links retained
the C entry and Rust initializer. A link cannot prove safe lifetime across
asynchronous callbacks, actual clocks, bus access, latency or stack peaks.
Re-audit every DMA start path before extending this owner to runtime.

## Diagnostic access and receipts (#25–28)

MW-USB-03, MW-DIAG-02/03/05, MW-CFG-01/02 and ADR-004/011/012/018.
Schema 1 accepts optional boolean `enabled` and
`auto_assign_drive_letter` under `[diagnostics]`. [Schema 2](M1_SCHEMA_2.md)
accepts only `visibility` there. Both default to letterless. A disabled LUN requires an independent CDC path.
Without one, the synthetic layout keeps letterless recovery available.
The experimental CDC line `RECOVER` (LF or CRLF) requests a single
letterless attachment at the next safe topology boundary. It cannot
disconnect a host, change stored settings or grant drive ownership.
Tests cover fragmentation, invalid input, restored settings and GPT flags.

The STATUS path borrows one staged FAT snapshot for COMMAND.INI and
SUBMIT.BIN. Receipt preparation requires a durable input snapshot. Check
readback before and after committing the marker. All 64 incomplete prefixes
were rejected as complete receipts and committed replay was rejected.
Physical persistence, safe detach and Windows assignment remain open.

## Synthetic capacity probe (#24, #29, MW-SCSI-01, MW-USB-01)

USB-IF UFI 1.0 §4.10 tables 29–33, [cached reference](../REFERENCES.md).
A distinct single-LUN 12-byte read planner exercises READ FORMAT CAPACITIES,
READ CAPACITY and READ(10) on 720 KiB and 1.44 MiB RAM fixtures. It reports
the current formatted descriptor only. Tests compare block counts with the
last LBA and FAT12 boot sector, reject invalid lengths, fields, writes and
other media, and check truncation, IN halt clearance and residue for oversized
allocations. Transparent SCSI remains separate. Full UFI, Windows driver
binding, drive letters, multi-LUN UFI and physical media remain unqualified.
No native VID/PID has been assigned.

## Reproduction and measurements

Rust 1.100.1 and ARM GCC 14.2.1. From the repository root run

```sh
export RUSTUP_TOOLCHAIN=stable
(cd mountweazle/crates/core && cargo fmt -- --check &&
 cargo clippy --frozen --all-targets -- -D warnings &&
 cargo test --frozen && cargo test --frozen --release &&
 cargo build --frozen --target thumbv7em-none-eabi &&
 cargo build --frozen --target thumbv7em-none-eabi --release)
PATH="$PWD/.venv/bin:$PATH" python3 -B mountweazle/probes/journal-sram/probe_window.py
```

68 tests passed per profile, along with formatting, Clippy, both ARM
library builds, endpoint-zero checks, the mixed harness and linker guards.

| Optimized retained services | Flash / 49,152 B | Delta from f4d1e26 | Lower SRAM / 32,768 B | Upper storage / 65,536 B |
|---|---:|---:|---:|---:|
| Production | 39,872 | +1,816 | 18,768 | 8,192 |
| Debug | 41,480 | +1,808 | 18,896 | 8,192 |

Lower static use grew by 16 B each. The 128 KiB stream ring is separate.
56 KiB of the reserved upper span remains unassigned. Ordinary release
dependencies failed the guard at 56,660 and 58,272 B respectively. These
are retained-service measurements, with 9,280 and 7,672 B optimized flash
headroom. They exclude a complete running native adapter and runtime margins.
