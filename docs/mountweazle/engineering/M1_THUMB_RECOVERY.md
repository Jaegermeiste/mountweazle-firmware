# M1 Thumb execution and BOT recovery

2026-12-15 · Development base [a3c600b](https://github.com/Jaegermeiste/mountweazle-firmware/commit/a3c600bf0b492667510d60d4e1ca9ec2c9abe522).
Issues #11, #24, #25 and #27. MW-USB-01/03, MW-SEC-01, MW-ENG-03/06,
MW-LOG-02. T-USB-01, T-SEC-01, T-ENG-03/06. ADR-003/004/015/018.
Host and instruction-level evidence only. M1 stays open.

## Reproduction

Use the checkout root, Linux x86-64, the existing stock build environment,
Arm GCC 14.2.1 and Rust 1.100.1. The optional emulator is isolated from
the firmware environment. The wheel pin covers the tested platform only.

```sh
probe=mountweazle/probes/journal-sram
emu=docs/mountweazle/.session/arm-emu
python3 -m venv "$emu"
"$emu/bin/python" -m pip --isolated install --index-url https://pypi.org/simple \
  --only-binary=:all: --require-hashes -r "$probe/requirements-emulator.txt"
"$emu/bin/python" -m pip check
export RUSTUP_TOOLCHAIN=stable PATH="$PWD/.venv/bin:$PATH"
python3 -B "$probe/probe_window.py"
"$emu/bin/python" -B "$probe/probe_window.py" --emulate
python3 docs/mountweazle/engineering/reference_cache.py bot.pdf usb2.zip arm.pdf rm.pdf
```

[Unicorn 2.1.4 harness](../../../mountweazle/probes/journal-sram/emulate_services.py)
loads the compact s link from the [disposable probe](../../../mountweazle/probes/journal-sram/probe_window.py)
with read/execute flash and non-executable RAM. It enters named Thumb
functions directly with a bounded instruction count. It never executes
reset or maps real peripherals. Review the [prior comparison](M1_FLASH_HEADROOM.md)
for retained roots and the pinned e6396e9 stock inputs.

## Results and limits

Both profiles executed 9,636 memory calls each. Snapshot-based byte
comparisons covered generic, 4- and 8-aligned Arm helpers, partial words,
overlap in both directions, equal addresses, fill truncation and lengths
through 2,048 B. Hooks confirmed execution of both upstream fast paths.
Each return reached the sentinel with SP and r4–r11 intact. The published
helper set passed before the recovery changes and again afterwards.

The final images each passed 218 PMA calls including odd and zero lengths,
invalid counts, insufficient capacity and register transitions. These use
ordinary simulated RAM. The host C test exercised 393,216 combinations
of endpoint direction, action and 16-bit snapshot under ASan and UBSan.
[Register plans](../../../mountweazle/probes/usb-pma/bulk_copy.c) reject
active, disabled, double-buffered, mismatched or completion-pending banks.
Never write the zero rejection sentinel. Preserve both completion latches.
Serialize read, ticket validation and application against reset and IRQ.
Use the AT32F403A USBD endpoint register description in RM 2.06 and
the masks in [hw_usbd.h](../../../src/usb/hw_usbd.h). No register was written
on a device.

Under USB 2.0 §9.4.1 and BOT 1.0 §§3.1 and 5.3.4, class reset alone
preserves HALT and data toggles. The [observer](../../../mountweazle/crates/core/src/bulk_io.rs)
tracks only expected BOT clear requests. The general USB dispatcher must
handle other standard requests separately. A superseding SETUP must retire
the previous observation. Only the matching status ACK and stopped DATA0
can advance recovery. Complete IN then OUT after class reset. A normal
short transfer clears only the affected pipe before status. Recheck OUT
eligibility after the handler accounts for progress and before arming.

The [mixed host test](../../../mountweazle/probes/usb-pma/recovery.rs)
passed invalid wrapper, dual HALT, delayed drain, repeated reset, stale
control ACK, DATA0, rearm and new command. The Rust tests covered 4,080
single-byte SETUP mutations, bus reset, early ACK, excess data and residue.
All 83 core tests passed separately in debug and release, including 16
synthetic SCSI cases. Formatting, strict Clippy, frozen Thumb builds, three
EP0 tests, the mixed adapter, twelve sizing links and isolation negative
controls passed. The stock dependency exceeded 49,152 B at 62,664/64,272 B
and was rejected as expected.

| Retained link | Production B | Debug B | Production free B | Debug free B |
|---|---:|---:|---:|---:|
| Default z without foreground PMA | 43,632 | 45,240 | 5,520 | 3,912 |
| s with PMA and existing helpers | 42,592 | 44,200 | 6,560 | 4,952 |
| s with PMA and compact helpers | 39,528 | 41,136 | 9,624 | 8,016 |

Against the prior s links with PMA, recovery added 504 B flash and 8 B
lower static SRAM per profile. Lower SRAM totals 19,176/19,304 B of 32 KiB.
Upper state remains 8 KiB and the legacy ring allowance remains 128 KiB.
The IRQ window remains 2,076 B. No new endpoint, DMA, IRQ or flash page.
Two successive compact builds produced the following binary SHA-256 values.

- Production `4cbbee78a36e040286c6fb03f1e319ab504cf34fc837f490dfc8307653430bdb`
- Debug `851d62d391219233aa0dcc5eaaa6530062ccf75f34ee9bac5b53e386d6b22442`

Retain existing runtime providers by default until target measurements
compare worst-case byte moves, stack depth, USB interrupt latency and
legacy streaming. No cycle timing, hardware races, flash-busy execution,
Windows binding or release readiness follows from emulation. Before any
device trial, verify [forced recovery readiness](M1_OFFLINE_RECOVERY.md),
obtain separate authorization and keep the native VID/PID unassigned
pending approval. No hardware or media operation was performed.

## Continuous verification

The [read-only linkage workflow](../../../.github/workflows/m0-link.yml)
adds a separate temporary virtual environment and retains the emulator log.
YAML parsing, ShellCheck and local execution of the extracted step passed.
A fresh hash-checked installation reproduced both compact binary digests.
Hosted verification of this change awaits publication. The three successful
hosted runs at a3c600b cover only the previously published work.
