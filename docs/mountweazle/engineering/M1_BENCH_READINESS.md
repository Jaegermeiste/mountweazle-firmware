# M1 bench readiness and remaining evidence

2026-12-20 · local changes to development base `67436f6f94fe144ba897999955704bb81d75b38b`.
[Parent #3](https://github.com/Jaegermeiste/mountweazle-firmware/issues/3) ·
[verification #11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11) ·
[roadmap](../ROADMAP.md) · [test plan](../TEST_PLAN.md) ·
[stock evidence](STOCK_BENCH.md). ADR-002/004/011/012/015/018/019.
This is a test record and proposed sequence. No change to acceptance criteria or hardware authority.

## What the local tests establish

| Work | Evidence | Still open |
|---|---|---|
| #24 MW-USB-01, MW-SCSI-01 and #25 MW-USB-03/05 | Three simulated LUNs. Keep a CDC status reply outstanding across each BOT data phase and status, including failed persistence, HALT clearing and sense. | Device traces, reset and composite throughput under real interrupts. |
| #26 MW-DIAG-01–05 | Read a frozen STATS.TXT while live queue drops change. The prior active view stays unchanged. | Target snapshot refresh, Windows caching, hidden/letterless access and live commands. |
| #27 MW-LOG-01/02 | Critical and routine per-boot counters in one sector. Nine test arrivals, seven admitted, two dropped. Pending until marker readback. Quarantine takes precedence over idle. CDC status requires no flash reads. | Capture workload and latency, then size pools. Physical erase, faults, endurance and power loss remain open. |
| #28 MW-CFG-01/02 | All 24 orderings of FAT, root, CONFIG and profile sectors, each complete and one byte short of final persistence. Only complete requested revisions yield the candidate. Separate two-profile, stale, alias, limit and torn-state checks. | Real save boundaries, activation and recovery on target. No historical production schema available to test migration. |
| #29 MW-USB-02 | Offline comparison of schema-1 Windows observations, including UTF-16, missing bindings, conflicting tokens, malformed captures and redaction. | [Same-build Windows pairs](M1_DIRECT_IDENTITY.md), binding, letters and reconnect. Reference drive optional under T-USB-02 amendment 1. |
| #52 guide | Reviewed [wiki](https://github.com/Jaegermeiste/mountweazle-firmware/wiki) at `bad6d1cb54ab87137fdfea3f6ec16ee50ce7c0b7`. No supported user settings or new board operation introduced. | Before publication show where to find diagnostics, how to distinguish saved from active values, read failures, undo and restore. Walk through on Windows. |

The caller freezes one committed staging generation and supplies the required profile list.
The probe accepts short INI stems up to eight ASCII identifier bytes. Reject reserved names,
duplicates and overflow. Never truncate longer names. A consistent directory can still
contain an older valid file. Require explicit apply intent, matching active generation
and replacement validation separately. Never auto-activate on a sector write or boot.
Reserve exclusive idle workspace during validation. A live FAT instance cannot share it.

MW-SEC-01 preventive review by Codex, local scope. For `usb-packet-capacity`
and `usb-lifetime` the integrated simulation uses bounded transfers and completion
tickets. For `journal-capacity` counters expose drops and incomplete saves do not
advance the requested revision. For `media-authority` these paths grant no drive
operations. No dependency change. Hosted analysis of this diff remains pending.

## Resource comparison

Same-build compact PMA sizing probes, bytes. The 49,152-byte guard still applies.

| Retained services | Production | Debug |
|---|---:|---:|
| With recovery | 44,792 | 46,400 |
| Also retain candidate validation and frozen stats | 46,780 | 48,388 |
| Flash remaining | 2,372 | 764 |
| Lower static SRAM with stats | 20,416 | 20,544 |
| Upper reservation | 8,192 | 8,192 |

The extra roots cost 1,988 flash bytes and 512 lower SRAM bytes in each link.
They reuse two idle 2 KiB bank scratch pages. The prior recovery link in
[STATUS](../STATUS.md) was 160 bytes smaller per profile. Untuned dependencies
still fail the guard at 68,772 and 70,380 bytes. Noncompact debug z without
the new roots has eight bytes spare. No new PMA allocation. These links exclude
a live scheduler, target glue and simultaneous scratch use. Measure stack,
upper SRAM and ring separation before deployment. Do not flash sizing binaries.
The separate Thumb emulator exercised 9,636 memory and 218 PMA calls per
profile before the extra link. It does not emulate controller timing.

## Reproduce offline

Use the [quality setup](QUALITY_RELEASE.md#host-quality-checks), pinned
[emulator](../../../mountweazle/probes/journal-sram/) environment and repository
venv. Local logs live under ignored `docs/mountweazle/.session/m1-resume/`.

```sh
export MW_OUT="$(mktemp -d)" RUSTUP_TOOLCHAIN=stable
bash mountweazle/quality/rust.sh check
bash mountweazle/quality/rust.sh coverage
PATH="$PWD/.venv/bin:$PATH" "$EMULATOR_PYTHON" -Bu mountweazle/probes/journal-sram/probe_window.py --emulate
engineering=docs/mountweazle/engineering
.venv/bin/python -B -m unittest discover -s "$engineering"
/usr/bin/python3 -B mountweazle/probes/wsl/test_reconnect.py
/usr/bin/python3 -B -m unittest discover -s mountweazle/tools/updater
```

Rust debug and release passed (123 each), plus three capture tests, Clippy,
formatting, ASan and Valgrind. Core line coverage 97.38%, region coverage
95.21%. Engineering suite 37 passed, reconnect mocks four and updater mocks
seven. The updater needs the system Python with Greaseweazle on this host.
The venv import failed before tests. Workflow syntax passed actionlint.

For existing private files only, outside source control, use the following
commands from the same shell. Never upload full captures, dumps or device IDs.

```sh
python3 -B "$engineering/compare_identity.py" "$REFERENCE_JSON" "$CANDIDATE_JSON"
.venv/bin/python -B "$engineering/check_stock_backups.py" "$RECOVERY_ZIP" "$FIRST_BIN" "$SECOND_BIN"
```

The [Windows collector](../../../mountweazle/probes/windows/inspect_identity.ps1)
comparison emits only summary fields. Null means missing evidence. Exit zero
means it compared the files. Review build, node status, tokens and leaf bindings
individually. Neither identical tokens nor a drive letter prove compatibility.

The [official archive](https://github.com/keirf/greaseweazle-firmware/releases/download/v1.6/greaseweazle-firmware-1.6.zip)
matched the pinned digest in [stock evidence](STOCK_BENCH.md). Two synthetic
256 KiB files expanded from its combined HEX passed. The checker requires two
distinct files identical over main flash, then compares the addressed 9,504
bootloader and 16,216 application bytes against the verified model 4 UPD
payloads. Footers and padding outside those ranges are compared between reads
only. No installed bytes were observed. Establish independence of acquisition
and board identity separately. Options and protection are outside this image.
Any mismatch requires investigation, never an automatic rewrite.

## Proposed permission sequence

1. **Unconnected probe.** Confirm the Treedix model, both sides of the connector,
   cable orientation and actual V4.1 markings from photos and manufacturer data.
   Establish whether each power pin supplies voltage or senses target voltage.
   The listing alone is insufficient. Qualify a CMSIS-DAP server and host
   access with the probe alone after permission. Never assume a cable pin order.
2. **Isolated board, separate grant.** Review [V4.1 power](https://github.com/keirf/greaseweazle/wiki/V4.1-Setup).
   With power removed isolate drive ribbon and power, remove write enable, keep
   drives empty. Verify a single target power source, ground, logic levels,
   SWDIO and SWCLK. No probe power injection. Start with approved identification
   and read-only inspection. Stop on protection, unexpected silicon, connection
   reset or a request to unlock. Check options before startup since stock
   initialization can change SRAM options. Acquire two private main-flash
   reads independently and verify them offline.
3. **Independent recovery rehearsal.** Separately authorize forced entry and
   exit without programming using the [upstream updater guidance](https://github.com/keirf/greaseweazle/wiki/Firmware-Update).
   This USB rehearsal needs no SWD. Prior software-requested round trips do
   not prove forced recovery. Distinguish [ROM programming](https://github.com/keirf/greaseweazle/wiki/Firmware-Programming).
4. **Volatile experiment.** Separately review a RAM-only image, vector table,
   stack, interrupts, address limits, safe output state and return to stock.
   SWD is required for this proposed load and halt route. Check SRAM and
   timing first. Exclude flash and option programming, bootloader paths and
   drive control. Keep native USB disconnected until identity authorization
   and review. Then test RAM-backed diagnostics before synthetic floppy LUNs.
   Proceed without the retired reference drive.
5. **Flash only when required.** After recovery, verified backups, stable power
   and a reviewed application-only forward and rollback pair, seek a specific
   controlled stock update and rollback grant. Verify identity, full transcript,
   acknowledgement, reconnect, version and readback at each step. The stock CLI
   can return zero on failure. Stop on ambiguity without replay. Exclude mass
   erase, bootloader and options. Journal programming and deliberate interruptions
   need their own bounded plan and permission.
6. **Keep disks out throughout M1.** M2 begins with simulated then approved
   empty mechanisms. After safe ownership, write inhibition and fault handling,
   seek M3 permission for expendable write-protected reads. Reserve writes
   and formatting for separate M4 disposable-media approval.
