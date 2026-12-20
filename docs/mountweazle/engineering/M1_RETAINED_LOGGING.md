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
and the event name, for example `0us TRACE CommandAccepted`. No raw host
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
