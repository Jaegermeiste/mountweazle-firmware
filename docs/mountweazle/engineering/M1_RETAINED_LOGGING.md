# M1 first-fault recovery and event rates

2026-12-20 · [#27](https://github.com/Jaegermeiste/mountweazle-firmware/issues/27)
with #24–26, #28 and #11. MW-LOG-01/02, T-LOG-01/02, MW-DIAG-04/05,
MW-SEC-01, MW-TST-01, ADR-015/019. Prototype evidence only.
The [Rust core](../../../mountweazle/crates/core/src/) is exercised by
synthetic endpoints, host fixtures and isolated Thumb sizing roots.
Stock firmware, bootloader, USB identifiers and on-device settings are unchanged.

## Fault path

1. In the emulator build an assertion can name its function. Ordinary panics
   retain the available source basename and position. Both include the last
   boot and uptime samples when known. Panic arguments and host content are
   omitted. The terminal handler performs bounded SRAM work and stops.
   Never unwind across C or attempt a journal write from a failed context.
2. The isolated linker places a 200-byte NOLOAD slot outside initialized
   data and zeroed BSS. A single writer claims an empty marker, fills 192
   bytes including zero padding and stores a CRC32 covering the MWC1 tag
   and body before publishing the marker. Another fault cannot overwrite
   pending evidence. CRC detects accidental corruption and provides no
   authentication. A cold start needs independent reset-cause evidence
   before clearing the slot. Never clear it on a generic startup path.
3. During serialized normal startup call ControllerLog::archive before
   serving other batches. Empty needs no work. For Pending, use poll with
   the normal flash window, timeout and retry rules. After idle call
   archive again. Verified means a coherent critical ring contains an
   identical validated record. Only then retire SRAM. Busy defers the
   attempt. Preserve failed evidence on malformed input or quarantine.
4. A dedicated critical page carries the existing Events envelope and
   one 196-byte MWC1 payload. The archive consumes no queued FIFO entries.
   Use retained::archived before events::page_report for mixed pages.
   Ordinary events remain 18 bytes each. Older row-only readers reject
   the new page shape. Review compatibility before field deployment.
   A reset after commit can find the exact bytes without another write.
   Identical messages with indistinguishable boot/time samples can coalesce.
   Critical rotation can eventually reclaim that page.
5. At a quiet mount boundary copy the newest surviving report with
   crash_snapshot and bind the frozen slice with Reports::set_crash.
   CRASH.TXT remains protected while flash changes underneath it.
   Power loss before commit may destroy the only copy.

## Rust boundary review and provisional logging policy

The [dictionary](../../../mountweazle/crates/core/src/events.rs) is the
single source for 21 IDs. ControllerLog owns one runtime queue of 16
entries and independent journal pools. Default thresholds are Info in
RAM and Warning for persistence, with per-subsystem overrides. USB
configuration and controller faults are forced for persistence.
Journal events stay in RAM to prevent feedback into failed storage.

| Level | Observation boundary | Reason |
|---|---|---|
| Trace | Accepted BOT command | Confirm activity without packet or sector logging |
| Debug | Drain completion, ordinary SCSI check condition, valid submission | Diagnose transitions without persisting polling traffic |
| Info | USB configuration, diagnostic mount, confirmed archive | Record lifecycle milestones |
| Warning | Reset, invalid wrapper, aborted transfer, retry, directory rebuild, protected write, rejected settings | Explain recoverable behavior |
| Error | Transport failure, lost staging, failed write or settings store, invalid retained evidence | Distinguish failed operations from ordinary rejection |
| Critical | Controller fault, journal unavailable, separate first-panic path | Preserve first failure and prevent recursive retries |

Sample monotonic microseconds before dispatch. Per kind, admit the first
ordinary occurrence in each shared one-second runtime window and each
one-minute persistent window. Adjacent windows can admit back-to-back
events. Trace and Debug remain volatile. Critical bypasses these windows.
Repeated identical terminal journal faults are latched. Clock rollback
is rejected. A missing clock keeps suppression in the previous window.
Sequence exhaustion, suppression and full queues have separate accounting.
These rates need workload validation. They do not establish endurance.

- USB descriptors, control, BOT, bulk I/O, transport, completion, arena
  ownership and device recovery stay quiet inside IRQ, copy and polling
  paths. The composite owner records configuration, commands, reset and
  drain. The synthetic SCSI owner classifies sense once. The hardware
  controller fault producer and scheduler still need target wiring.
- Diagnostic disk, FAT and staging report mount outcomes and writes at
  the operation boundary. Settings, snapshot, identity and submission
  logic keep typed errors. Observe the complete validation result once.
  Never copy identifiers, settings, CDBs, sectors or raw error strings.
  The fixture supplies thresholds and timestamps. Live configuration,
  clock integration and individual backup/recovery workflows remain open.
- Layout, record, persistence, flash service, journal and retained logic
  keep their checks independent of logging. Observe retries, loss of
  service and verified recovery at the owning layer. A failed diagnostic
  write attempts rollback locally and reports lost staging separately
  if restore fails. SCSI still reports the write error. Recover locally
  only with an explicit safe fallback. Do not catch panics as routine
  errors or convert invariant failures into continued execution.

## Evidence and limits

From the repository root run the [host gates](QUALITY_RELEASE.md#extended-checks)
and the isolated emulator with the documented ARM environment.

```sh
python3 mountweazle/probes/journal-sram/probe_window.py --emulate
(cd mountweazle/crates/core && cargo test --frozen --test journal_pools --test telemetry --test synthetic_scsi)
```

Host tests cover cuts before and after marker completion, late completion,
restart before SRAM retirement, queue preservation, quarantine, cold
reconstruction from synthetic NOR and protected snapshot reads.
10,000 commands and 10,000 resets in one window produced two live rows
and one persistent row with Trace enabled. Subsequent window and rollback
tests passed. The emulator exercises the actual optimized panic handlers
and reconstructs startup RAM, then rejects a damaged body. It does not
execute the real reset vector or program a controller.

| Isolated sizing comparison | Production | Debug |
|---|---:|---:|
| Previous panic probe flash | 52,860 | 54,468 |
| With archive and telemetry flash | 57,524 | 59,132 |
| Remaining in 128 KiB | 73,548 | 71,940 |
| Previous SRAM | 20,624 | 20,752 |
| Current SRAM | 21,480 | 21,608 |

The additional 856 bytes include 200 retained, 192 snapshot and 464
runtime. Two exploratory debug links exceeded the stock 49,152-byte
guard at 49,428 and 49,388 bytes. The probe reports those rejections
and relinks only those experimental cases in the approved growth window.
Their stock results remain failures. Production stock sizing and compact
PMA gates still apply. No shipping linker changes.

Codex reviewed journal capacity, USB lifetimes, media authority, privacy
and error propagation. No new dependency or peripheral access. Before
deployment validate reset causes, bootloader SRAM preservation, stack
margin, watchdog and output safety, flash-busy timing, rotation, measured
event rates and wear. MW-LOG-03/04 remain M2 work. No hardware pass.

### Stack and live diagnostics

Per-instruction SP sampling from an empty 1,024-byte emulated thread
stack measured 280 bytes for an annotated assertion, 288 for ordinary
panic, 8 for cold initialization and 876 for report readback in both
profiles. Readback leaves only 148 bytes before caller frames. Reduce
copies or establish a safe stack budget before target startup integration.
These measurements exclude interrupted tasks and the full journal caller.

Under MW-USB-03 the native CDC ACM model answers STATUS on request.
It has no runtime queue consumer. Trace admits sampled command activity
and cannot produce a complete packet trace. A possible next step is
an explicit FOLLOW subscription with bounded line buffers, acknowledged
transmits, visible loss accounting and cancellation on disconnect or
reset. Keep command replies responsive and legacy binary traffic isolated.
This is a proposal, with no new command or user-visible port shipped.

## M1 follow-up on d9d4d98 · 2026-12-20

MW-LOG-01/02, MW-USB-03, MW-DIAG-01, MW-SEC-01, MW-TST-01,
T-LOG-01/02, T-USB-03, ADR-004/015/019 · #24–27, #11.
This experiment supersedes the readback measurement and proposed
subscription above. The published base includes the first archive work.
The following results apply to the later software prototype.

### Crash recovery

Retained::recover now validates directly into the caller's exclusive
192-byte unmounted snapshot buffer. Pass the same workspace through
ControllerLog::archive and release the borrow before freezing the
diagnostic files. Empty and invalid paths zero the workspace. A successful
archive still requires full journal verification before SRAM retirement.
Reads must never overwrite a mounted report.

In both optimized profiles the isolated readback peak fell from 876 to
100 bytes on a 1,024-byte thread stack. The emulator now fails if that
path reaches even one full report's size. Cold initialization remained
8 bytes, annotated assertion 280 and panic 288. The whole startup chain,
interrupts, stack margin under load and actual reset retention remain open.

### Native console contract

[Configuration C](../../../mountweazle/crates/core/src/native_usb.rs)
groups CDC control and data into **one** ACM function alongside MSC.
The legacy Greaseweazle command port belongs to a separate personality.
No concurrent second COM port, host port number or driver binding is
assumed. Never attach this parser to a GW binary channel.

Use ASCII with LF or CRLF, at most 24 bytes before LF including any CR.
Command names and levels are case-insensitive. Separate FOLLOW and its
optional argument with one space. Examples below describe the simulated
interface. There is no console on the installed stock board.

| Input | Result |
|---|---|
| HELP | List commands |
| STATUS | Journal state at packet receipt |
| FOLLOW | Follow the current runtime filter including subsystem overrides |
| follow Trace | Admit every emitted severity, including repeated events |
| FOLLOW DEBUG, INFO, WARNING, ERROR or CRITICAL | Use one named minimum level, inclusive. WARN also selects WARNING |
| STATS | Matching events observed and dropped for this subscription |
| STOP | Stop output and discard pending stream rows and counters |
| RECOVER | Existing request for diagnostics at the next safe attach, subject to reply ACK |

Each valid FOLLOW starts fresh. Invalid commands preserve the previous
selection. Output contains monotonic sample time in microseconds, severity
and an event name such as `0us TRACE CommandAccepted` or a sense triple
with its description, such as `0us DEBUG 05/21/00 LBA out of range`. No raw host
input, identity, settings or disk contents are echoed. There is no history
replay or guarantee a terminal panic will reach USB. See CRASH.TXT instead.

The foreground owner routes setup and drain through ControllerLog. Use
DiagnosticIo::received and **send_console** throughout the live session.
Copy a returned line into the endpoint bank and call sent only with the
matching completed ticket. The original send path supports the minimal
STATUS/RECOVER fixture. Bound each poll to one IN packet. Replies take
priority. A DTR falling edge or drained bus reset cancels the subscription.
BOT class reset leaves it running. A terminal that keeps DTR asserted on
close should send STOP. Verify DTR behavior on the intended hosts.

The [console](../../../mountweazle/crates/core/src/console.rs) uses an
independent 16-entry queue including one reserved critical slot. It taps
events before repeat suppression and uses its own counters. A slow host
can lose events. Loss notices alternate with data under sustained overflow.
Session levels never change runtime history, flash filtering or sequence
allocation. Trace is limited to existing producers and cannot trace every
packet or instruction.

### Local evidence and review

Run the gates above and `cargo test --frozen --test console --test synthetic_scsi`
in mountweazle/crates/core. Tests split every level command at every byte,
exercise case folding, malformed lines, thresholds, DTR, bus and class
reset, stale completion, loss accounting and history isolation. With a
trace IN unacknowledged, 32 more RAM reads returned identical data and
the next transmission reported drops. No physical I/O occurred.

| Growth sizing root | Production | Debug |
|---|---:|---:|
| Recovery alone, flash bytes | 57,420 | 59,028 |
| Recovery and console, flash bytes | 62,812 | 64,420 |
| Free in 128 KiB | 68,260 | 66,652 |
| SRAM bytes including upper storage | 21,984 | 22,112 |

Net versus the published base is +5,288 flash and +504 SRAM bytes.
The two exploratory debug cases still fail the 49,152-byte guard at
49,676 and 49,668 bytes. One compact debug link has only 208 bytes free.
No capacity guard, bootloader, VID/PID or shipping configuration changed.
Codex reviewed command bounds, USB lifetimes, recovery ACK ordering,
journal isolation and media authority. No new dependency. Next measure
the actual adapter, clock sampling and foreground scheduling under
concurrent traffic. Windows enumeration and physical timing remain open.

## Foreground USB integration on 3fba42e

M1 · #25 #27 #11 · MW-USB-03, MW-DIAG-01, MW-LOG-01/02,
MW-SEC-01, MW-TST-01 · T-USB-03, T-LOG-01/02 · ADR-004/015/019.
This follow-up connects the native diagnostic console to the configuration C
packet-memory adapter. The integration remains isolated from stock firmware.

### Service contract

- Process bus reset before completions. Serialize against interrupts and
  configuration changes. The bridge takes stopped endpoint snapshots after
  the platform has handled the transfer flag. Omit any hardware-owned bank.
  Supply the original submission ticket for a completion, including the
  physical ACK for IN. Never infer completion from a free register alone.
- Call [service](../../../mountweazle/probes/usb-pma/foreground.rs) once
  per eligible foreground pass. It checks the proposed arm writes and
  table layout before consuming protocol state. The mixed fixture supplies
  a disjoint aligned PMA image. No reference to real MMIO is created.
  The C helpers access one logical halfword per volatile word.
- [poll](../../../mountweazle/crates/core/src/foreground.rs) checks both
  tickets before retiring either, rejects clock rollback and samples
  journal state without flash access. One pass can consume one OUT packet,
  retire one ACK, stage one IN packet and rearm OUT once. A reply takes
  precedence over live data. Copy synchronously before applying the plans.
  Save each new ticket with its bank. No active wait for the host.
- Never apply partial results. Drop stale observations and resample the
  clock on rollback. On a bank error or interrupted plan application,
  stop submissions and use the full quiescent reset barrier. A BOT class
  reset alone leaves the console available. Keep the foreground service
  out of flash-busy intervals and allow storage a turn even at TRACE.

[USB_PMA.md](USB_PMA.md) configuration C remains at 464 logical bytes.
EP2 OUT starts at 208 and EP3 IN at 272, with 64 bytes each. EP4/5
storage and EP1 notification remain independent. The pinned Artery
AT32F403A/407/407A RM 2.06, chapter 24, table 24-1 matched the
[manifest](reference-manifest.json) SHA-256. No expanded memory
assumption, second COM port, legacy parser, new identifier or drive access.

### Software evidence and remaining checks

The host bridge ran mixed-case FOLLOW TRACE and STATUS with a BOT IN
transfer pending. It rejected swapped addresses, a malformed receive
count and stale ACK, preserved unrelated words and completed the original
storage ACK. The Rust fixture completed 99 interleaved turns with intact
storage status packets. The C oracle checked all 65,536 endpoint snapshots
per direction. Both linked Thumb profiles executed the C CDC bank helpers
for lengths 0–64, including odd tails. Only the host exercised the full
Rust/C exchange. These counts do not measure elapsed USB time.

| Isolated growth link | Production | Debug |
|---|---:|---:|
| Flash bytes | 63,596 | 65,204 |
| Free of 131,072 bytes | 67,476 | 65,868 |
| Accounted SRAM bytes | 21,984 | 22,112 |

Both added 784 flash bytes relative to the preceding sizing experiment.
Static SRAM accounting was unchanged. Measure the complete call stack
and transient packet storage separately. Two exploratory debug links
still exceeded 49,152 bytes at 49,748 and 49,756. A passing compact debug
comparison has only 120 bytes left. No linker guard changed.

Codex reviewed the C/Rust pointer boundary, bank separation, late callbacks,
recovery ACK, bounded command data, journal and media authority. No new
dependency. Still open are actual IRQ capture and register application,
DTR reopen behavior, scheduler deadlines, flash coordination, physical
enumeration, simultaneous traffic timing and raw GW compatibility.

### Coverage interpretation

Run the [host gates](QUALITY_RELEASE.md#host-quality-checks) with a fresh
MW_OUT directory. Run rust.sh coverage before exploring individual lines.
Use the existing ARM emulator environment for probe_window.py --emulate.
The CI mixed-link workflow already invokes this bridge and the Thumb checks.

The LLVM Rust report counts instrumented core code in test binaries.
Separate example binaries, the mixed-language adapter and Thumb execution
do not contribute to the percentage. Core lines rose from 3,450/3,561
(96.88%) to 3,533/3,615 (97.73%). Native USB and diagnostic disk reached
100% in that report. Tests now assert individual failure replies, DTR
cancellation, staging loss, protective MBR fields and partition bounds.
The remaining 82 lines include genuine test opportunities such as retry
and recovery reporting, plus defensive checks. One foreground line would
require a validated ACK to become invalid inside a serialized operation.
Keep the guard. Use branch-specific evidence, particularly for failure
outcomes, alongside the line metric. No exclusions or thresholds changed.

## Centralized SCSI and UFI sense

2026-12-22 · fb0bbc4 · #24 and #29 · MW-SCSI-01, MW-SCSI-03, T-SCSI-01, MW-SEC-01

[The shared catalog](../../../mountweazle/crates/core/src/sense.rs) names
all 16 key values and the ASC and ASCQ values used by the controller.
REQUEST SENSE places the key in byte 2, ASC in byte 12 and ASCQ in byte 13
of an 18-byte fixed response. Existing codes retain their wire values.
Review against the pinned UFI 1.0 §§4.11 and 5 and T10 sense key and ASC
lists in the reference manifest. The project reserves 09/80/00 locally.
No command selects it. Keep standard errors for host recovery.

For events routed through `check_condition`, FOLLOW prints hexadecimal
key/ASC/ASCQ and a fixed description at the selected severity threshold.
The bounded queue keeps only time, event kind and optional catalog entry.
Descriptions never interpolate host data. The 18-byte journal record stays
unchanged. Live delivery, Windows event logging and physical media remain
unverified.

Host tests in `tests/sense.rs` check 18 conditions × 256 allocation lengths
× two profiles (9,216 cases), including truncation and untouched tails.
Console tests cover filtering, interleaving, overflow and restart. Host
quality, AddressSanitizer, Valgrind and ARM emulation passed. Coverage
measured 4,664/4,686 lines and 1,211/1,302 branch outcomes. The reviewed
unreachable SCSI arm moved from line 297 to 282. Thresholds are unchanged.

Retained service links from `probe_window.py --emulate` compared with
218dfb5, in bytes. Static SRAM excludes dynamic high-water measurements.

| Build | Flash before | Flash after | Static SRAM before | Static SRAM after |
|---|---:|---:|---:|---:|
| Production | 64,064 | 64,860 | 21,984 | 21,856 |
| Debug | 65,672 | 66,468 | 22,112 | 21,984 |

### Active sense catalog and footprint

2026-12-22 · #24 · MW-SCSI-03, T-SCSI-01, MW-SEC-01

The synthetic command paths use 11 conditions, six keys, ten ASCs and
qualifier zero. The remaining entries are marked `UNUSED`. This removes
seven test-only or reserved conditions from the Rust API. Before adding
real media transitions, enable the required not-ready, change and reset
entries together with their keys and qualifiers. Recheck per-LUN lifetime,
host recovery and space. Keep 09/80/00 inactive.

Run `python3 -B docs/mountweazle/engineering/check_sense_catalog.py` from
the repository root with the pinned references cached. It checks the
digests and compares the comments and active values with T10 sense keys
(2012-05-18) and the ASC/ASCQ list (2024-11-28). All 16 key positions
(including unassigned 0Ch), 112 families and 766 entries matched.
Three parameterized rows use NN. The index covers device types beyond
floppies and does not imply command support. Offline mutations of a key
name, missing qualifier, parameterized row and overlapping range all
failed the check as expected.

The active response tests cover 11 × 256 × 2 = 5,632 combinations. A
separate fixed-format test checks nonzero qualifiers 01 and 02 in byte
13. A disposable host copy with the commented assignments and conditions
enabled passed the original fb0bbc4 console and sense tests (9,216
combinations). No untrusted code-to-enum conversion, new host command,
or persistent format change was introduced.

Repeated `probe_window.py --emulate` retained-service measurements in bytes.

| Build | fb0bbc4 flash | Six unused key names removed | Active conditions only | Static SRAM in all three |
|---|---:|---:|---:|---:|
| Production | 64,860 | 64,860 | 64,676 | 21,856 |
| Debug | 66,468 | 66,468 | 66,284 | 21,984 |

Numeric key names alone cost zero measured bytes. Excluding unused
conditions and their descriptions saved 184 flash bytes in each link.
Host quality and Thumb emulation passed. Rust coverage was 4,671/4,693
lines and 1,211/1,302 branch outcomes. No board or host USB trial.
