# Independent floppy and diagnostics interfaces

M1 experiment for #24, #26, #28 and #29. MW-USB-01/02/03, MW-DIAG-01,
MW-CFG-01/02, MW-SEC-01, T-USB-02, ADR-002/004/011. Owner requested
the split and excluded SFF-8070i. No baseline or ADR changes.

## Attachment and ownership

The [Rust core](../../../mountweazle/crates/core/src/split_usb.rs) freezes
the descriptor, subclass and initial presentation policy at safe attachment.
Use one owner through resets. Preserve the single-interface control for
comparison. The [prior Windows evidence](M1_DIRECT_IDENTITY.md) covers
that control only. Flux, bootloader and public identifiers are unchanged.

| Interface | Function | Addresses | Logical PMA offsets in bytes |
|---|---|---|---|
| Shared | EP0 control | 00 / 80 | 64 and 128 |
| 0 | CDC interrupt | 81 | 192 (16 bytes) |
| 1 | CDC bulk | 02 / 83 | 208 and 272 |
| 2 | Floppy BOT | 84 / 05 | 336 and 400 |
| 3 | Diagnostic BOT | 86 / 07 | 464 and 528 |

Reserve the first 64 bytes for eight BTABLE entries. All other banks
except notifications use 64 bytes each, single buffered, even offsets,
RX count 0x8400. Full layout requires 592 bytes, exceeding 512 by 80.
768/1024/1280 leave 176/432/688 bytes. All eight registers are occupied.
Without diagnostic storage the layout uses 464 bytes. Reject insufficient
capacity before activation. The C layout test checks the exact boundary.
The caller must establish the actual usable PMA and hardware configuration.

A and B share interface 2. A single configured drive takes LUN 0 even
when it is B. Interface 3 has its own LUN 0, always transparent SCSI,
with fixed diagnostic storage and its own letter policy. CDC remains
available with storage disabled. Use the existing diagnostic-only plan
for zero drives. Route commands, sense, completions and clear-halt by
interface and role. Serialize EP0. Class resets drain the affected BOT
channel. Bus reset waits for all enabled channels before reuse.
Keep independent packet tickets and command status. Separate pipes
confer no additional authority to access physical drives.

## Command sets and transports

[USB-IF class codes](https://usb.org/sites/default/files/Mass_Storage_Specification_Overview_v1.4_2-19-2010.pdf)
distinguish subclass from transport. Transparent SCSI (06) remains the
default. Experimental UFI (04) accepts 12-byte CDBs on synthetic 720 KB
and 1.44 MB media. The read-only planner recognizes ten of the 19
[UFI 1.0 §3](https://www.usb.org/sites/default/files/usbmass-ufi10.pdf#page=11)
commands including TEST UNIT READY, REQUEST SENSE, INQUIRY, READ FORMAT
CAPACITIES, READ CAPACITY, READ and WRITE (10/12), MODE SENSE (10).
Nonempty writes fail protected. Shared operations still need command-set
specific framing, fields and replies. No full UFI claim. SFF-8070i (05)
is obsolete and explicitly rejected.

* BOT (50) uses a command wrapper, optional data and status wrapper.
  Each interface serializes commands. Two interfaces allow independent
  progress if the foreground scheduler services both. Keep BOT fixed.
* CB and CBI require ADSC control requests and different completion,
  recovery and LUN handling. CBI also needs an interrupt pipe.
* UAS (62) uses command, status and two data pipes, tags, queues and
  task management. Replacing only floppy BOT adds two pipes. The present
  one-register-per-direction allocation cannot fit them. Pairing
  directions would require a new allocator and driver. Windows documents
  High Speed and SuperSpeed paths. Full Speed binding remains unproven.
  No demonstrated floppy benefit warrants that work.
  See [Microsoft USB FAQ](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/usb-faq--introductory-level)
  and [T10 UAS proposal](https://www.t10.org/ftp/t10/document.08/08-281r1.pdf).

## Local evidence and limits

Rust check, coverage and branch gates passed. Seven split tests exercised
188/188 lines and 40/40 branches. GCC and Clang passed the allocator test.
Thumb release type sizes from arm-none-eabi-nm on size_of arrays were
428 bytes for Split versus 296 for Composite plus Transport (+132).
Reserve another 280 bytes for a retained Attachment. These figures exclude
buffers owned by callers, media, queues and stack. The retained-service
ARM link and emulator suite passed with 168 bytes free in the tightest
48 KiB debug comparison. That suite exercises the settings change but
does not retain the entire split device. Integrated flash and stack remain open.

## Split packet banks, 2026-12-22

Local probe for #24, #25 and #29 against development base `32ba68b`.
MW-USB-01/02/03, MW-SCSI-01, MW-SEC-01, T-USB-01/02 and the ADRs above.
Reviewed the cached AT32F403A RM 2.06 ch. 24, USB 2.0 §9.4.1 and
Bulk-Only Transport 1.0 §§3, 5.3.4 and 6. Keep the shared path as a control.

The [C planner](../../../mountweazle/probes/usb-pma/bulk_copy.c) checks
all nine active buffer addresses before each split storage operation.
The last bank occupies logical bytes 528–591. Reject the 512-byte layout,
short extents, aliases and invalid counts on arm. The
[Rust bridge](../../../mountweazle/probes/usb-pma/split_banks.rs) uses
296 spaced words to model 592 logical bytes. This is a host representation,
not an extra SRAM allocation on the target. Live integration must verify
expanded capacity, table base, configuration and stopped bank ownership,
serialize reset against each turn and drain if any plan fails. CDC still
uses the original bank checks. A successful copy cannot retire a ticket.

- `mountweazle/quality/host.sh check` and `sanitize` passed. GCC and
  Clang exercised lengths 0–64, both bank pairs, descriptor corruption
  and all 65,536 register values × four endpoints × three actions.
- `python3 mountweazle/probes/journal-sram/probe_window.py --emulate`
  passed. Its **host** recovery suite passed 12 tests. The
  [split tests](../../../mountweazle/probes/usb-pma/split_recovery.rs)
  interleave both INQUIRY responses, distinct status tags and CDC STATUS
  for 32 rounds each with SCSI and UFI floppy commands. A diagnostic
  reset allows the floppy completion during drain and rejects the late
  ticket. A notification bank alias prevents staging without mutation.
  Fixed turns demonstrate progress only under this simulated schedule.
  They do not validate interrupt fairness or the full UFI command set.
- `mountweazle/quality/rust.sh` check, coverage and nightly branches passed.
  The existing retained ARM service builds still measure 64,660/66,268
  flash bytes and 21,856/21,984 static SRAM bytes (production/debug).
  Those emulations omit the split path.
- Cortex-M4 Thumb GCC `-Os -ffunction-sections -fdata-sections -fstack-usage`
  on `bulk_copy.c` measured 494 → 856 text bytes, zero data/BSS and
  16/24/16-byte individual stage/read/plan frames. A local no_std Thumb
  link check retaining both Rust channel specializations and the three C
  entries passed. Neither measurement gives total integrated flash or
  stack cost.

## Retained ARM foreground loop, 2026-12-23 UTC

Local M1 experiment on development base `f0b32da` against the same
`e6396e9` stock source archive. #24–29, MW-USB-01/02/03, MW-SCSI-01,
MW-DIAG-01/04, MW-LOG-01/02, MW-CFG-01/02 and MW-SEC-01. Same ADRs,
USB references and safety limits as above. The official USB identity
remains unassigned. No change to Mount or Flux defaults.

The [foreground loop](../../../mountweazle/probes/usb-pma/split_loop.rs)
gives each ready storage pipe one packet and the console one turn.
A completed IN requires its original ticket. A caller must serialize
observations, drain on error and discard all returned work superseded by
reset. The full table check also covers a CDC-only turn. The
[fixture](../../../mountweazle/probes/usb-pma/split_fixture.rs) supplies
stopped observations, simulated ACKs and clear-halt readback. Its harness
uses no hardware vectors, flash programming, drive selection or media.
Only the frozen synthetic floppy boot sector at LBA 0 and the diagnostic
FAT boot sector at LBA 2048 are provided as block data. Reject unsupported
operations and drain. This is an incomplete command backend.

Run `python3 -Bu mountweazle/probes/journal-sram/probe_window.py --emulate`
with the pinned emulator environment. Production and debug passed.
The [independent emulator checks](../../../mountweazle/probes/journal-sram/emulate_split.py)
cover both SCSI and UFI floppy CDBs, SCSI diagnostics, INQUIRY, both
512-byte reads with staggered ACKs, exact boot bytes, tagged status,
OUT rearm, CDC backpressure, diagnostic class reset, clear IN then OUT,
post-reset traffic, stale completions and a corrupt notification bank.
Reset superseded simultaneous completions at each of eight data packet
boundaries and at status. These are deterministic schedules. IRQ races,
electrical timing, host binding, throughput and suspend remain unmeasured.

| Retained comparison | Flash / 131,072 B | Static SRAM / 32,768 B | Flash free | Static free |
|---|---:|---:|---:|---:|
| Shared production | 64,660 | 21,856 | 66,412 | 10,912 |
| Split production | 73,408 | 26,416 | 57,664 | 6,352 |
| Shared debug | 66,268 | 21,984 | 64,804 | 10,784 |
| Split debug | 75,016 | 26,544 | 56,056 | 6,224 |

The additional link retains shared code for comparison. The 8,748-byte
code increase includes the emulator entry points. State replaces 296
bytes with 752, adds 1,032 for two sectors and cursors, and reserves a
separate 3,072-byte startup stack. The link reuses the FAT workspace.
No new heap, DMA channel, timer, endpoint beyond EP7, flash partition or
change to the 128 KiB stream and 64 KiB upper arena. The linker still
accounts for 8,192 bytes of upper storage. PMA remains 592 logical bytes.

The initial combined constructor peaked at 3,064 bytes. Separating startup
phases and adding frozen sectors measured 2,108 of 3,072 bytes on both
builds. Polling on the linked thread stack peaked at 756 of 1,024 bytes.
The 268-byte margin excludes callers and preemption. Only the emulator
sets the separate startup SP. A real entry sequence and its guard must be
qualified before deployment. The initial 500,000-instruction limit stopped
in CRC calculation. The harness now bounds startup at two million and
each poll at 100,000 instructions and requires a normal return. Neither
image is for the stock updater or the 8 KiB SRAM loader.

### Related acceptance checks

- [Settings](../../../mountweazle/crates/core/tests/settings.rs) tested 257
  byte cuts from SCSI with diagnostics to UFI with diagnostics disabled.
  Each attachment used one generation. An acknowledged RECOVER command,
  bus reset and drain restored diagnostic visibility independently.
  An unrequested recovery configuration was refused.
- [Journal](../../../mountweazle/crates/core/tests/journal_pools.rs) held
  writes closed across 32 simulated minute boundaries. Routine history
  overflowed. A critical USB fault remained queued and committed first
  when the simulated window opened. No target wear or timing inference.
- [Formatting replay and bench controls](M1_DIRECT_IDENTITY.md#offline-replay-of-the-12-mb-format-and-rejected-out-controls)
  narrow the two outstanding shared-interface Windows observations.
- Host check and sanitizer jobs, Rust check, coverage and branch gates,
  formatter tests and ShellCheck passed locally. The Rust check now
  lints the explicit Thumb split configuration. Six existing sizing roots
  expect the argument-count lint to preserve their independent inputs.
  There are no new exceptions on the split code.

### Open gates

Use a separately reviewed private trial for USB binding. Connect real
endpoint completion events, implement full command responses, establish
startup stack ownership and qualify timing before any integrated trial.
Compare SCSI and UFI INF selection, CDB lengths, reconnect, sleep and
restart. Keep the shared Windows results distinct. Stop on missing
binding and do not force a driver. Integrated diagnostic edits, durable
acknowledgement, journal and settings power interruption still require
target evidence. Keep #3 and #11 open through evidence review.

## Captured endpoint completions and multi-sector reads · 2026-12-23 UTC

Base `2468a88`, #24/#25, MW-USB-01/03, MW-SCSI-01 and MW-SEC-01.
The [Thumb fixture](../../../mountweazle/probes/usb-pma/split_fixture.rs)
accepts frozen endpoint register pairs before and after CTR acknowledgement.
The producer must serialize capture through rearm, bind the armed ticket
to its original transaction and discard plans on reset or error. A missing
capture leaves its channel alone. CDC receive and transmit can wait
independently. An idle console bank has a stopped snapshot without a
pending CTR. A ready storage transfer requires the correct direction,
address, NAK and unchanged toggle across the clear.

The [dispatcher](../../../mountweazle/probes/usb-pma/split_loop.rs) now
generates successive sectors for A, B and the diagnostic layout on demand.
Each channel uses one sector buffer. Small replies reuse that space.
Sense is separate per role. Failed no-data commands produce failed CSWs.
A nonempty REQUEST SENSE retires the saved condition only on status ACK.
A reset before that ACK leaves the condition available to retry.

Run the pinned emulator environment's Python with
`-B mountweazle/probes/journal-sram/probe_window.py --emulate` and
the project build environment on PATH. The [register schedules](../../../mountweazle/probes/journal-sram/emulate_split.py)
exercise both floppy subclasses and both ARM profiles. They cross the
720 KB boot/FAT and diagnostic MBR/GPT boundaries concurrently, interrupt
the reads around a sector boundary, park CDC tickets, reject invalid
CTR pairs and check failed command, sense isolation and interrupted
status. The existing alias and reset tests still run.

| Retained split link | Flash bytes | Static SRAM bytes | Flash free | Static free |
|---|---:|---:|---:|---:|
| Production | 74,724 | 26,528 | 56,348 | 6,240 |
| Debug | 76,332 | 26,656 | 54,740 | 6,112 |

Compared with the previous split probe both profiles added 1,316 bytes
of flash and 112 static bytes. Startup reached 2,212 of 3,072 bytes.
Reusing reply storage reduced observed foreground stack from 932 to 860
of 1,024 bytes. Forcing a separate storage call had reached 940 bytes.
The 164 remaining bytes are not an interrupt margin measurement.

**Boundary.** This is an emulator ABI. The register producer is synthetic.
No live interrupt vector or register writer was installed. It still needs
a serialized peripheral adapter, independent halt/clear handling for
data-phase errors, timing and Windows qualification. The padded
[loader trial](STOCK_BENCH.md#guarded-16-kib-window--2026-12-23-utc)
used a different, shared-interface control. Neither link fits that window.

### Settings and journal recovery (#27 and #28)

MW-LOG-02, MW-CFG-01/02, ADR-012/015. The [persistence test](../../../mountweazle/crates/core/tests/persistence.rs)
fills two settings slots and two journal pages before reusing generation
one's space. It commits one store fully and interrupts the other at each
byte prefix of erase and programming, including between marker bytes.
Both possible orders passed, 4,097 states per order. Recovery selected
generation two until the final marker and generation three afterwards.
The fully committed store stayed at generation three. Settings validation
also compared the recovered profile contents. Journal evidence covers
generation selection. This is a serialized prefix model, with no claim
about physical flash fault patterns, wear, timing or cold boot activation.

## Split register and recovery rehearsal · 2026-12-23 UTC

M1 #24, #25 and #29, MW-USB-01/02/03, ADR-002/004. Run
`python3 mountweazle/probes/journal-sram/probe_window.py --emulate`
in the ARM emulator environment. The private probe now reads USBD ISTR
and the selected 32-bit endpoint register through a volatile base.
It accepts only a matching, single-direction bulk completion at NAK.
It clears just the selected CTR, preserving toggle state, and compares
readback. A zero result invalidates the batch. The owner must still
serialize the turn, check reset before rearm and drain on ambiguity.

The Thumb tests model register side effects for CDC and both storage
pairs. They reject setup, wrong direction or address, both CTRs, an
active bank, reset and packet memory overrun. They exercise a rejected
512-byte OUT, a 36-byte reply to a 64-byte request, the wrong clear,
phase error followed by dual HALT, malformed wrappers and independent
class resets. Each status check compares tag, residue and result.
Clear readback and EP0 status completion are simulated. A production
interrupt vector, physical ACK timing and reset races remain open.

| Retained probe | Flash bytes of 131,072 | Static SRAM bytes of 32,768 |
| --- | ---: | ---: |
| Production | 77,420 | 26,528 |
| Debug | 79,028 | 26,656 |

For both builds the capture call peaked at 20 bytes, initialization at
2,212 of 3,072 and polling at 884 of 1,024, up from 860. Separate call
peaks do not prove an interrupt nesting margin. These links exceed the
16 KiB SRAM execution window.

### Private Windows control prepared offline

The separate read-only SCSI/BOT control uses the shared test PID only
in a private build. It links the same capture helper and polls CTR.
It uses a compact command adapter and CDC echo. It cannot qualify the
full Rust loop, class recovery timing or UFI. The 6,628-byte SRAM image
fits the original 8,192-byte window. Its emulator exercised concurrent
reads, either interface resetting mid-read while its peer finishes,
CDC, both maximum LUN responses, role identities and rejected OUT traffic.
Windows verification code passed a syntax check only.

Before any target run, verify bench isolation, pin and review the new
image and sparse backing independently of earlier loader approvals.
On Windows require one composite parent, CDC on MI_00, 1.44 MB and
720 KB on MI_02 (LUNs 0 and 1), and a separate letterless GPT diagnostic
disk on MI_03 (LUN 0). Check each driver, volume identity and file hashes.
Stop on any unexpected identity. Record actual letters and safe eject
before a physical disconnect and stock reset. No Windows or board result
is claimed for this image.

### Delayed activation and journal callbacks

M1 #27 and #28, MW-LOG-02, MW-CFG-01/02, ADR-012/015.
The committed-directory test in `tests/diagnostic_fat.rs` now carries
the validated settings and two staged profiles through a cancelled
marker write. The same controller then commits a queued validation
event. A late settings ticket cannot advance either journal phase,
even with the correct journal bytes. After drain, scanning the slots
selects generation 17 without a durable marker or 18 with it. Stale
replacement after generation 18 is rejected. This exercises simulated
storage and recovery, leaving physical persistence and running-device
activation to separate trials.

## Live split storage and CDC · 2026-12-23 UTC

M1 #24, #25 and #29 · MW-USB-01/02/03, T-USB-02, ADR-002/004.
The private control described above passed one live Windows 11 build
26300 attachment on an externally powered V4.1 with drives disconnected.
The board ran the 6,628-byte read-only synthetic image at 0x20024000
with 5,440 bytes of sparse backing at 0x20030000. The rebuild at
`959b6a8` matched the rehearsal image (SHA-256
`5887d0da49dc2f2b041364736b5bf0c19b76990051d97efb491afdbc2c40e908`).
The debugger verified upload readback before execution. No flash writes.

| Function under usbccgp | Windows observation |
| --- | --- |
| MI_00 | usbser, COM5. Exact echoes of 1, 63, 64, 65, 128 and 129 bytes |
| MI_02, floppy A | USBSTOR → GenSFloppy / sfloppy, A:, 80 × 2 × 18 × 512 |
| MI_02, floppy B | USBSTOR → GenSFloppy / sfloppy, B:, 80 × 2 × 9 × 512 |
| MI_03, diagnostics | USBSTOR → GenDisk / disk, fixed read-only 4 MiB GPT, letterless MOUNTWEAZLE |

Each floppy's current and supported geometries agreed. Both boot
sectors reported the expected totals and 55 AA signature. Each last
sector returned 512 zero bytes. The FAT diagnostic partition reported
the no-default-letter bit. All 14 expected file digests matched.
MWCTRL05.ICO and AUTORUN.INF separately matched their hashes and
read-only, hidden and system attributes.

The controller counted two bus resets, 79 setup requests, one
configuration, 401 status wrappers, 130 READ(10) requests covering
1,487 blocks, 130 corresponding status completions and zero rejected
OUT commands. Normal composite eject succeeded without veto. Windows
held only the parent for eject. After cable removal, SWD matched the
running image, reset to the stock vector table and disabled debugging.
Independent preflight rechecked the running stock core, clocks and
interrupt enables. No host reset was observed.

This establishes split binding and basic read and echo interoperability
for this private SCSI/BOT control. It does not establish repeatability
across enumeration, live overlap under sustained traffic, UFI, writable
media, interrupt timing or the full retained Rust foreground path.
Next repeat the same image across a safe reconnect and compare all
three identity chains and file checks before changing subclass.

## Split reconnect, concurrent traffic and UFI · 2026-12-23 UTC

M1 #24, #25 and #29 · MW-USB-01/02/03, T-USB-02, ADR-002/004.
Windows 11 build 26300, externally powered V4.1, physical drives
disconnected. All images used the shared private test ID, BOT and
synthetic sectors. Each load followed stock preflight and full SRAM
readback. The controls poll endpoint flags with interrupts masked.

### SCSI control

The same 6,628-byte split control ran through safe eject and one
physical data cable reconnect without loss of external power.
Windows returned the same composite parent, child identities, driver
chains, A: (1.44 MB), B: (720 KB), COM5 and letterless diagnostic
volume. The 14 diagnostic file hashes and two hidden assets matched
on both attachments.

On each attachment, three host threads started together. Each floppy
reader checked the boot sector and compared two reads of the first
192 KiB in 16 KiB chunks. COM5 echoed 512 messages cycling through
63, 64, 65 and 128 bytes. All echoes matched before either reader
finished, on both runs. Device counters across the two runs recorded
356 completed reads out of 356 requests, 6,046 blocks and zero rejected
OUT commands. These are overlapping host operations, with no measured
latency guarantee or claim of simultaneous USB packets.

### UFI on the floppy interface only

The 6,828-byte read-only probe advertised MI_02 as 08/04/50 and retained
08/06/50 on MI_03. It accepts padded 12-byte floppy requests and the
shorter control forms. Windows reported those compatible IDs but
failed to install MI_02 (Code 28). No floppy appeared. All command
width counters for that interface stayed zero. This is a binding
failure before command processing. UFI command behavior remains untested
on this host. The installed usbstor.inf listed the generic 08/06/50
match and no equivalent 08/04/50 match.

MI_03 still passed all 14 file checks. COM5 echoed 1, 63, 64, 65,
128 and 129 bytes. All 77 reads completed. The composite parent safely
ejected without a veto. Returning through stock and advertising SCSI
again restored both floppies on the same port without a driver change.
Keep SCSI/BOT as the Windows default pending contrary binding evidence.
This result covers this Windows installation and private identity only.

### Writable split SCSI control

The 7,192-byte private control provided 24 changed-sector slots per
synthetic floppy in SRAM and kept diagnostics read-only. Windows
reported 08/06/50 for each storage interface. Before creating each
new file, the host checked the private composite parent and child
drivers, boot signature, expected size and current drive letter against
the corresponding Windows device object. Exclusive creation, flush and
immediate comparison passed for MWA1192.TXT and MWB1192.TXT (1,196
distinctly patterned bytes each). Both matched again after normal safe
eject and physical USB reconnect under continuous external power.

Both identity chains, diagnostic identity, all 14 file digests and
hidden assets matched after reconnect. The device counted 45 and 44
sector commits respectively, including repeated writes, with zero
overlay exhaustion events. The remount sample showed 236 completed
reads for 236 requests. Both writable eject sequences required one
normal retry. Windows logged a SearchIndexer veto on the first sequence.
No service changes or forced dismount were needed. Final SRAM readback,
stock reset and independent stock preflight passed. The GW data cable
was removed, with external power retained and physical drives isolated.

In emulation, class reset after zero through seven packets of an
eight-packet sector retained the prior contents. Resetting diagnostics
mid-write allowed the floppy write to finish. Resetting the floppy
interface during a diagnostic read discarded the partial sector while
the diagnostic read completed. Full overlays preserved earlier data.
These targeted reset cases remain emulator evidence. Physical reconnect
exercised controller-wide recovery. Neither proves power-loss durability,
real media writes or targeted class-reset recovery on Windows.

Private image SHA-256 values for local reproduction checks

- UFI · `ad7bd784f35ff0904b4600cb08b92b87907440ca20fa428b052fdc9d7a847880`
- Writable SCSI · `3f1090626e2f96495f987cc54a935b2b2fcc223e194d7a978261cba30abbbeea`

## Rust foreground register adapter

2026-12-23 UTC · #24 and #25 · local follow-up to cc589de.

The retained ARM probe now exposes mw_split_turn. Each call consumes at
most one pending transfer using the C capture helper, runs the shared
Rust floppy, diagnostic and CDC dispatcher, and publishes checked endpoint
writes with restored RX capacity. The caller owns initial configuration,
control and notification events (return 2), and physical stop and drain
after failure (return 0). Success returns 1. The test-only frame entry
models recovery separately. Never mix the two entry points on hardware.

Run probe_window.py --emulate from mountweazle/probes/journal-sram using
the repository root as working directory. Production and debug Thumb
emulation passed repeated interleaved sector reads, status replies, halt
isolation, peer ownership rejection and reset or overrun between writes.
A rejected live peer preserved sentinel bytes. The emulator supplies
register transitions and synthetic time. These checks provide no physical
IRQ latency, power management or durable storage evidence.

| Retained probe | Flash bytes / 131072 | Static SRAM bytes / 32768 |
|---|---:|---:|
| Production | 78,080 | 26,568 |
| Debug | 79,688 | 26,696 |

Both add 660 bytes flash and 40 bytes static SRAM over the prior split
probe. Retaining the dispatch frame and separating publication reduced
observed foreground peak from 980 to 924 of 1,024 bytes. Startup used
2,212 of 3,072 bytes. The remaining 100 thread bytes are a measured
margin on these paths only. Before live qualification, integrate EP0,
verified drain, IRQ ownership and real timing, remeasure stack and qualify
a suitable image loading path. This full probe exceeds the 16 KiB loader.
Keep SCSI as the Windows baseline given the UFI Code 28 result.

## Stack and memory monitor

2026-12-23 UTC · #24, #25, #27 · local comparison against 7586dcc.
MW-USB-01/02/03, MW-SEC-01, MW-TST-01. See the
[reproduction procedure](QUALITY_RELEASE.md#mount-stack-gates).

The split Mount link alone replaces the 1,024-byte thread and 3,072-byte
startup reservations with one 4,096-byte thread region. Startup must
return before polling. The separate IRQ stack grows from 512 to 1,024
bytes. Each has an aligned 64-byte guard below it. Stock, Flux and
bootloader linker inputs are unchanged. A stackless reset-only leaf checks
interrupt masking and initial SP before painting. The harness calls it
before constructors. Never call it from an active application.

| Retained split image | Flash / 131072 B | Static SRAM / 32768 B | Static free |
|---|---:|---:|---:|
| Production | 78,824 | 27,264 | 5,504 |
| Debug | 80,432 | 27,392 | 5,376 |

Both cost 744 B flash and 696 B static SRAM over 7586dcc. Stack and guard
reservations account for 640 B of that SRAM change. The 128 KiB stream
reservation and 64 KiB upper arena remain separate.

In each production/debug and SCSI/UFI run, instruction-level SP sampling
measured startup at 2,212 B, foreground at 824 B (previously 924),
monitor at 40 B and the injected guard failure path at 120 B. The emulator
starts each entry with an empty thread stack. These are observed peaks,
not whole-device bounds. Names attribute SP changes to nearby compiled
symbols, including inlined code. The foreground peak moved to formatting.
The startup chain includes 688 B at entry, 1,472 B in start_log and 52 B
of copy helpers. The logger already has a borrowed destination. Assembly
shows intermediate queue copies, including 192 and 384 byte transfers.
Preserve final ownership and measure direct construction before changing
the ABI. Avoid moving this cost to a general heap.

A local arm-none-eabi-objdump -d -C --no-show-raw-insn traversal of
direct BL/BLX targets and unconditional tail branches found no recursive
call cycle in either split ELF. Indirect register transfers including Rust
formatting and diagnostic layout callbacks limit the result. It cannot
exclude recursion on every path.

### Runtime ownership and limits

- The foreground checks the painted guards even with NDEBUG. Damage
  triggers a bounded first-fault assertion record in retained SRAM and
  stops the probe. Corrupting each guard independently recovered the
  expected report. This does not establish recoverability with an exhausted
  SP. Software checking can miss a write jumping past the guard.
- Supply monotonic seconds to mw_split_tick once per second. Each tick
  examines up to 32 words per stack in addition to guard checks. It keeps
  maximum touched depth across sweeps including startup. Untouched frames,
  matching data and delayed samples can underreport depth. The arena
  metric records the highest successful storage reservation, including
  padding. It does not measure heap activity or active payload bytes.
- Every 60 elapsed seconds, explicit FOLLOW DEBUG or FOLLOW TRACE may
  receive one coalesced line when the normal stream drains. No flash,
  journal sequence or background USB traffic is required. Tests verified
  suppression outside these levels, a simulated 144 B IRQ touch and
  an 8,192 B arena reservation. Actual IRQ peak remains unknown.
- STOP, replacement subscriptions and port closure revoke only disposable
  subscriber state. Resetting head, count and loss counters suffices
  because peek bounds by count and push replaces each slot before publication.
  This is logical discard, not data sanitization. Journal history is independent.

### MPU assessment

Verified the [pinned sources](reference-manifest.json) with reference_cache.py
for ds.pdf, rm.pdf, arm.pdf and bsp.zip. Artery DS 2.04 p. 12 and firmware
library 2.2.3 at32f403a_407.h define MPU support for the AT32F403A.
Arm DUI 0553B sections 2.1 and 4.5 describe stack pointers and MPU configuration.
CMSIS cmsis_gcc.h exposes __get_PSP and __get_MSP for instantaneous SP.
The allocator owns arena accounting. The CPU cannot infer its reservations.

Do not enable the MPU implicitly. Before enabling, verify MPU_TYPE.DREGION
on the installed part, reconcile existing regions and privilege settings,
and test two no-access, execute-never guards with a working fault stack.
No-access guards conflict with software reads of those words. Replace
those reads when enabling protection. Verify MemManage handling, stacking
faults, reset recovery, DMA exclusions and Flux handoff separately. A
64-byte guard can be skipped by a large frame. Keep the profiling gates.
The reset, clock and IRQ owners still need integrated board qualification.

## Logger initialization and storage control recovery

2026-12-23 UTC · #24, #25 and #27 · MW-USB-01/02/03, MW-SEC-01,
MW-TST-01. Local follow-up to 6e70a57. The
[hosted baseline](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/51238050398)
recorded the same 2,212 B startup and 824 B foreground peaks as the local
baseline in all four profiles.

### Constructing the permanent logger

The existing destination is a borrowed MaybeUninit in the linker reservation.
Blocking inlining of Queue::default made Thumb LTO materialize larger
temporaries and the emulator caught SP outside the reservation. Rejected.
Instead evaluate the empty slot array as a constant. This preserves the
typed constructor and the one-owner lifetime. No heap, new unsafe code
for initialization or assumption about valid zero bit patterns is needed.
On this toolchain the start_log prologue dropped from 1,472 to 376 bytes
including saved registers. Some temporary storage remains. This is a
measured optimization, not a Rust guarantee of copy elimination.

| Split link | Production flash / static B | Debug flash / static B | Startup peak B |
|---|---:|---:|---:|
| Published baseline | 78,824 / 27,264 | 80,432 / 27,392 | 2,212 |
| Constant queue slots only | 78,696 / 27,264 | 80,304 / 27,392 | 1,776 |
| Plus storage control adapter | 80,464 / 27,280 | 82,072 / 27,408 | 1,776 |

Settings validation now sets the observed startup peak. The final emulator
fills the entire logger reservation with nonzero bytes before initialization
and checks the neighboring PMA sentinel. The final production link leaves
50,608 B of the growth flash budget and 5,488 B of lower static SRAM.

### Split storage control boundary

The retained Thumb entries mw_split_setup and mw_split_status consume a
frozen eight-byte SETUP and matching status completion from a serialized
EP0 owner. GET_MAX_LUN returns 1 for the floppy pair and 0 for diagnostics.
BOT reset drains only the selected synchronous backend. A clear requires
the expected pipe, a validated bank, DATA0 NAK readback and the original
status ID. Every newer SETUP cancels pending observations. Duplicate or
superseded status IDs cannot advance recovery. A normal single-pipe halt
resumes the pending CSW. Dual-halt recovery waits for both clears before
arming the command bank.

Ran probe_window.py --emulate as in the stack gates. Production and debug
SCSI/UFI passed wrong-order clears, failed and short data phases, stale
callbacks, preserved peer data, changed toggle readback, reset and overrun
during clear, and rejection of a still-active endpoint. Setup peaked at
184 B, status at 288 B and foreground at 824 B. Local Rust check, Clippy,
format checks and coverage passed (4,763 of 4,784 lines).

The test harness supplies SETUP and ACK events. Physical EP0 transactions,
IRQ serialization and stopping live banks still need integration. The
adapter stops if the reset owner has not already quiesced both addressed
banks. Do not apply the synchronous storage idle assumption to an
asynchronous backend. Keep the pending reset and timing gates open.

## Configured EP0 and deferred IRQ service

M1 #24 and #25, MW-USB-01/02/03, MW-SEC-01, ADR-002/004.
The baseline for this comparison is [ff74bd9](https://github.com/Jaegermeiste/mountweazle-firmware/commit/ff74bd96d852354a035a06e11ffc4cc045118b4e).
That revision passed all five hosted workflows and all four CodeQL languages.
The following measurements apply to the local successor.

The foreground now owns the configured control pipe. It reads SETUP from
the validated split PMA table and retains the phase through the status
transaction. A newer SETUP wins over a coincident old TX completion. Only
a matching status IN releases a clear ticket. The tests cover both LUN
limits, malformed requests, CDC line coding, supersession and ordered
clears. The older direct callback tests remain independent controls.

A class reset freezes just the addressed storage pair before discarding
its pending operations. With the modeled AT32 toggle semantics a VALID
bank becomes disabled, or a concurrent completion leaves it stalled with
CTR set. The adapter checks the result, retires the stale completion and
checks NAK or an existing halt before issuing status. Each protocol and
build exercises both storage interfaces, IN and OUT, with and without
a racing completion. The other interface keeps its response and CDC
registers stay unchanged. Bad table, stuck bank, RESET or PMA overrun
suppresses the reply and latches a stop. Only the synchronous synthetic
backend is known idle at these boundaries.

### Emulated instruction budgets

Run the same probe_window.py --emulate command and MW_STACK_REPORT setting
as the stack gates. The retained handler reads CNTR and ISTR and masks the
owned sources without clearing events. The serialized foreground consumes
one turn and restores the saved mask on success. Tests cover masked
re-entry, unrelated enables, simultaneous faults and events arriving
during restore. The harness models the handoff and supplies the token.
The vector and critical section are still platform responsibilities.

| Path | Maximum observed Thumb instructions | Regression ceiling |
|---|---:|---:|
| IRQ body | 13 | 64 |
| Foreground resume | 25 | 64 |
| IRQ through SETUP service and resume | 1,626 | 2,500 |
| IRQ through control completion and resume | 1,022 | 2,500 |
| IRQ through bulk or CDC service and resume | 5,249 | 8,192 |

Service totals sum the three executed functions for each event. The
ceilings allow compiler variation. They exclude scheduling delays and
are neither cycle counts nor USB deadlines. The handler alone used 8 B
of stack against a 64 B body gate. Keep irq_peak unknown until measuring
exception entry and nesting. Startup remained 1,776 B and foreground
rose from 824 to 832 B within the 4,096 B thread stack. The retained
production and debug links used 81,720 and 83,328 B of 131,072 B flash
and 27,288 and 27,416 B of 32,768 B lower SRAM respectively. Both added
1,256 B flash and 8 B lower SRAM.

### Remaining timing qualification

Bind the vector, serialized mask handoff, notification endpoint and
preconfiguration request routing in a guarded test build first. Verify
the actual EPR status transitions and handling of SETUP during control
data transfer. Exercise bus reset, reconfiguration and recovery before
treating a stopped fixture as restartable. Keep asynchronous cancellation
separate until the backend acknowledges drain.

With separate bench approval, measure handler entry to exit, masked
duration and event to foreground response separately with a calibrated
counter and an independent bus trace where available. Record clock,
compiler, instrumentation cost, maximum and distribution under concurrent
dual storage reads, CDC, repeated clears and reset. Check for missed
events, unexpected stalls, guard damage, stack peaks including nesting
and peer corruption. Compare against protocol deadlines before acceptance.
No vector, physical timing, live USB or flash qualification is claimed here.

## Enumeration replay and separate IRQ control

M1 #24/#25, MW-USB-01/02/03, MW-SEC-01, ADR-002/004.
[6be3597](https://github.com/Jaegermeiste/mountweazle-firmware/commit/6be35979c48a5d19c3911cd5edab265023200437)
passed five hosted workflows. CodeQL returned no findings, warnings or errors
for Rust, C/C++, Python or Actions. The following work is local.

### Retained Rust link

The optional mw_split_attach replay starts with a drained fixture, reset
registers and a frozen attachment. It gates class traffic until configuration,
applies the address only on status completion, and serves the actual split
configuration in up to two packets. A newer SETUP cancels a pending address.
The notification endpoint owns a ticket until the initial ten-byte SERIAL_STATE
completes. The emulator uses an unassigned device descriptor without strings.
The physical platform still owns bus reset, initial bank placement and identity.

Run probe_window.py --emulate with MW_STACK_REPORT enabled. Production and
debug passed SCSI and UFI including 9, 64, 65 and 255 byte configuration
requests. Startup used 1,776 B, foreground 904 B and the handler body 8 B.
Production used 82,896 B flash and 27,296 B lower SRAM. Debug used 84,504 B
and 27,424 B respectively. Both increase by 1,176 B flash and 8 B lower
SRAM. Neither link fits the qualified 16 KiB SRAM code window.

### Isolated timing control

The owner approved a separate control using the earlier read-only split
fixture, shared Rust split_irq.rs, C foreground, private 1209:0001 and
synthetic A, B and diagnostics. No physical drive connection or flash.
The private flat image is 7,132 B at 0x20024000, SHA-256
`48ff37cb3f7fd5b9a6809cb6fea3ef5999aec540b1f39fe985008de7bced190e`.
The span table and guarded stack retain their previous locations.
The private harness is under .session/split1077/split-adapter/phase1176/integrate1212/timing.
The older polling loader keeps interrupts masked and is incompatible.

Verified pinned rm.pdf (Artery AT32F403A/407/407A Rev 2.06, interrupt
table, CRM_INTMAP §4.3.15 and system timer), arm.pdf (§4.4 SysTick)
and bot.pdf. Check USBINTMAP zero, Timer 5 isolated, no active exceptions,
CAN and DMA idle, untied stock interrupt enables cleared, matching RAM
readback and Thumb IRQ20 vector at offset 0x90. Enable only USBFS_L.
The handler masks the three owned sources. Foreground serializes restore
with PRIMASK and checks pending work. Use the existing downcounter at
HCLK/8 with reload 0xffffff. Record maxima modulo 24 bits for handler
sampling, foreground pickup and through source restore. The samples
exclude exception entry, scheduling before the first sample and final
unmask. Intervals exceeding one wrap are ambiguous.

The initial private build failed the emulated READ CAPACITY replay.
Instruction tracing showed a skipped compare after an IT sequence.
Rebuilt the C control with -fno-if-conversion -fno-if-conversion2 and
repeated all checks. The cause remains unconfirmed. The final pinned
image passed 959 simulated IRQ deliveries, all three write rejections,
overlapping reads, CDC and reset isolation. Observed stack use was
2,008 B including a modeled 32-byte exception frame. Sixteen loader
simulation cases passed. These checks do not measure target time.

### Interrupt starvation and containment

The first physical control failed before the first SETUP. Windows reported
a failed descriptor on the expected hub port. The foreground heartbeat
stayed at 191,220,187 after one reset. CNTR was zero, ISTR 0x8f10, IRQ20
active and the saved mask still 0xc400. The spurious count rose from
81,626,015 to 105,568,648. This establishes starvation despite the mask
readback. The precise internal source remains uncertain. There were no
mounted volumes. After unplug, a guarded halt and reset with the matching
image, stalled heartbeat and active IRQ20 restored stock. Checked the
stock vector table, original NVIC enables, running core and debug off.

The corrected private image is 7,172 B, SHA-256
`de791c175ee8a5d5a67f3a1faf5878c5a000a686ce195a7f933c59dcf83cb004`
in the sibling timing2 directory. Use this revision for recovery of that
exact image only. On the default map with CAN off, mask IRQ20 at NVIC ICER
before returning to foreground. Use barriers and restore through ISER
after successful service, with interrupts serialized. Leave peer IRQs
alone. See the pinned Arm reference §4.2. The revised emulator holds
the source asserted after masking and verifies independent peer enables.
The configuration ACK also arms data channels immediately so a notification
completion can arrive before the next idle poll.

Repeated the 16 loader cases and 959 control interrupts. The full Rust
emulator passed all four profiles. Maxima in executed instructions were
18 for the IRQ body, 29 for resume, 1,657 through SETUP, 1,921 through
control completion and 5,278 through bulk or CDC. The separate vector
wrapper and exception entry are outside those instruction counts.

### Windows timing results for the corrected control

On the isolated V4.1, Windows build 26300 bound both synthetic floppy
LUNs to sfloppy and the letterless MOUNTWEAZLE diagnostic volume to
the disk driver. COM5 used usbser. The 14 file hashes and both hidden
assets matched. Two reads of the first 192 KiB of each floppy matched
byte for byte. All 512 CDC echoes (63, 64, 65 and 128 bytes) finished
before either disk worker finished. Windows ejected the composite
parent on the first request with no veto.

| From the first handler counter read to | Peak ticks | Approximate µs |
|---|---:|---:|
| Handler sample before publishing token | 15 | 0.56 |
| Foreground pickup | 31 | 1.15 |
| Through restore, worst case (floppy OUT) | 2,333 | 86.41 |
| Through restore, EP0 | 420 | 15.56 |
| Through restore, CDC OUT | 680 | 25.19 |
| Through restore, diagnostic OUT | 1,469 | 54.41 |

Conversions assume the previously observed 216 MHz core and verified
HCLK/8 selection (27 ticks/µs). These are cumulative maxima within
one run. The worst sample was already present after enumeration.
There was no independent bus trace or calibration. The smaller control
uses a C foreground and CDC echo, so these measurements cannot qualify
Rust foreground latency or live logging.

Before ejection the controller recorded 178 completed reads of 3,023
blocks and zero rejected OUT requests. Handled interrupts grew from
9,874 to 27,480. Entries with no owned source grew from 9,555 to
26,548. Both counts then held steady while the heartbeat advanced.
This differs from the continuous starvation on the first image.
Re-pending while the original signal is still asserted is plausible.
Measure pending state before and after restore in a separate control.
Preserve new arrivals and verify back-to-back traffic and reset races
before considering a pending-bit clear. No timing gate closes here.

After safe eject and confirmed USB data disconnect, SWD readback matched
the entire 7,172-byte control. Reset returned execution to stock at VTOR
0x08004000 with debug disabled, SRAM option 0x01fe and interrupt enables
0x80000, 0x40100, 0. A fresh read-only SWD session confirmed the stock
clock and timer state, then disconnected. See timing2/stock-return.log
and timing2/stock-confirm.log in the private harness. No flash writes
or physical media operations occurred. Stock USB was left disconnected.

## IRQ20 pending-state comparison

M1 #25 and #24, MW-USB-01/02/03, MW-SEC-01, ADR-002/004. Baseline
[351a343](https://github.com/Jaegermeiste/mountweazle-firmware/commit/351a34339fd9a9746f7db5c3dc2ba486b67fe0d1).
All five hosted workflows passed. [CodeQL](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/51254761004) reported zero results, warnings or errors for all four languages.
Reverified the pinned Arm Cortex-M4 guide (NVIC §§4.2.9–10) and Artery
RM 2.06 (USBFS_L, CRM_INTMAP §4.3.15).

In the earlier trial the extra entries tracked transfers. Between the two
samples, 17,606 useful entries accompanied 16,993 entries with no enabled
source. One explanation is that the USB signal remains asserted on
exception return. IRQ20 can become pending even while disabled. When
foreground finishes the transfer, the USB source can be gone but the
NVIC pending bit can still trigger one more entry. A second transfer
arriving before restore could instead make that entry useful.

### Conditional pending clear

Keep the original resume entry for comparison. The optional
mw_split_resume_quiet entry requires exclusive privileged ownership,
default IRQ mapping, CAN off, only CTR, RESET and PMA overrun enabled,
and PRIMASK held through restore and barriers. Require a successful turn
and a healthy peripheral. Only when IRQ20 is pending and none of those
USB flags is set, write just bit 20 to ICPR0. Order the write with DSB.
Restore CNTR and IRQ20, then resample ISTR. Explicitly set the IRQ20
pending bit for outstanding work, including any new flag that raced
the clear. This routine never clears a peripheral event. Its argument
and register checks do not establish board wiring or vector exclusivity.

### Reproduction and limits

Run probe_window.py --emulate with MW_STACK_REPORT. The NVIC model
separates enable and pending masks and retains the independent IRQ19
bit. Test held and released sources on both paths. Inject six source
combinations before inspection, at clear, just after clear, during CNTR
restore and after enabling. Verify delivery or a latched stop for each,
including a pulse lost at the NVIC while ISTR retains it. Reject a partial
mask, unrelated enabled source or failed turn. Production and debug,
SCSI and UFI passed all 30 arrival schedules. Maxima were 56 Thumb
instructions for the optional resume and 37 for the original path in
this link, within the 64 instruction budget. Both used 16 B stack.
Peak thread use stayed at 1,776 B startup and 904 B foreground.
Retaining both paths added 96 B flash and no static SRAM. Production
used 82,992 B flash and 27,296 B lower SRAM, debug 84,600 B and 27,424 B.

The separate disposable 7,476 B timing control alternates paths every
128 handled events. Private artifacts under the prior harness's sibling
repend directory remain outside Git. Flat image SHA-256
`0cebc4875fe77bb011aa90435d801c58d848958a6dfa5501f2b11e443aa770d9`.
With re-pending deliberately injected after every transfer, the modeled
control preserved 512 stale requests in 512 turns. The alternative left
zero in 447. All three synthetic LUNs, CDC overlap, reset isolation and
write rejection passed. Stack reached 2,016 B including the modeled
exception frame. Sixteen loader simulations passed. This constructed
schedule establishes mechanism only. Compare actual early pending, stale
pending, remaining pending and empty-entry counts before deployment.

### Windows IRQ20 comparison · 2026-12-23 UTC

On the isolated V4.1, SRAM readback matched the image above. Before USB
attachment neither path recorded an interrupt. Windows build 26300 bound
both synthetic floppies through sfloppy, the letterless diagnostic disk
through disk and COM5 through usbser. All 14 diagnostic hashes and the
two hidden asset checks passed. Two reads of the first 192 KiB of each
floppy matched. All 512 echoes (63, 64, 65 and 128 B) completed before
either read job finished. The device counted 768 echo packets, 178
READ(10) completions for 3,023 blocks and zero OUT rejects.

Cumulative samples after traffic were unchanged four seconds later.
Empty entries are additional exceptions attributed to the most recent
128-event path, excluded from the handled count.

| Observation | Original | Conditional clear |
|---|---:|---:|
| Handled events | 13,780 | 13,696 |
| Pending at foreground pickup | 13,778 | 13,696 |
| Pending with no visible source before restore | 13,357 | 13,283 |
| Source visible before restore | 421 | 413 |
| Source visible on restore recheck | 436 | 439 |
| Pending after restore | 13,778 | 439 |
| Empty entries | 13,337 | 0 |
| Peak sampled interval in ticks | 2,354 | 2,357 |

During the traffic interval alone, empty entries per handled event were
6,941/7,252 and 0/7,186 respectively. This supports re-pending while
the source is held. A pending exception can acquire real work before
entry. The counts cannot identify individual races or distinguish each
explicit re-pend from hardware delivery. The sampled peaks are about
87.2 and 87.3 µs at the assumed 27 ticks/µs, excluding exception entry
and final barriers and unmask. Alternating workloads differ. These peaks
do not measure instruction cost or prove a worst-case bound.

Advance conditional clearing to integrated testing only under the same
exclusive IRQ20 and source-mask checks. Keep the original path for
comparison. This control used C foreground and echo with Rust IRQ handling.
Full Rust foreground, live logging and reset under load remain open.

Windows ejected the composite parent without a veto. After the operator
unplugged GW USB, Windows confirmed absence and SWD verified the running
SRAM image before reset. The stock vector table returned at 0x08004000,
the core ran with debug disabled and the SRAM option remained 0x01fe.
An independent stock preflight confirmed the expected interrupt enables
and no pending interrupts. Both probe sessions closed. No flash writes
or physical media access occurred.

## Rust foreground IRQ20 handoff

M1 #24/#25, T-USB-03, MW-USB-01/02/03 and MW-SEC-01. The
[comparison baseline](https://github.com/Jaegermeiste/mountweazle-firmware/commit/2bba03e924b757bfbd481f569b85bf47f3472078)
passed all five hosted workflows. [CodeQL](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/51259351152)
reported zero results, warnings or errors for Rust, C/C++, Python and
Actions. The work below was verified locally on that base.

The retained Thumb probe now calls mw_split_service with the mask from
mw_split_irq. The caller owns the single outstanding token and must keep
IRQ20 exclusive with CAN off and default mapping. Reject partial tokens
and an unexpected CNTR before dispatch. Service a single event with the
incoming interrupt mask, then save PRIMASK, disable interrupts for the
conditional restore above, synchronize and restore the caller's mask.
A failed restore latches stop for drain. Return 2 leaves work pending
for delivery through the vector. Do not replay the original command.
The original resume remains available to the comparison control.

Run probe_window.py --emulate with MW_STACK_REPORT as above. Production
and debug each passed SCSI and UFI. Per run, read both boot sectors
with serialized completions, then repeat in both collision orders.
Inject the peer's actual TX completion at each pending clear, including
the status wrapper. Verify the second interrupt is pending before taking
another turn, then check for an empty pending set except for the preserved
peer IRQ19. Compare all 512 bytes per channel to the serialized control,
check labels and tagged success wrappers, and hold a CDC STATUS response
across each data pair. All 72 injected collisions and 96 console exchanges
passed across four runs. Zero and partial masks and an unexpected source
stopped dispatch with the pending transfer untouched. The 30 isolated
arrival schedules and EP0 fault and recovery tests still pass.

| Retained probe | Production | Debug |
|---|---:|---:|
| Flash bytes (+96 each) | 83,088 | 84,696 |
| Lower SRAM bytes (unchanged) | 27,296 | 27,424 |
| Thread peak at startup / foreground (B) | 1,776 / 904 | 1,776 / 904 |
| New service SCSI / UFI (B including stack argument) | 836 / 884 | 836 / 884 |

Maxima including the modeled handler body were 5,325 Thumb instructions
for foreground, 1,704 for setup and 1,968 for control completion. The
handler body used 8 B before hardware stacking. The emulator schedules
entries and models NVIC and USB registers. Physical interrupt latency,
vector installation, startup and live Rust console coexistence remain
unverified. The link exceeds the 16 KiB loader. The earlier timing
control ran a different foreground and cannot close these checks.

## Integrated SRAM execution

2026-12-23 UTC · #24/#25/#29. See the [guarded transfer procedure](STOCK_BENCH.md#guarded-96-kib-sram-trial).
The private production-derived SRAM image occupies 85,328 of 98,304 B,
including a temporary startup and IRQ harness, vectors and initializers.
The link retained every exported `mw_` name from the production probe.
That checks symbol retention, not execution coverage. The harness uses
the Rust split foreground, EP0, interrupt handling, sector generation and
console with private test descriptors. Upper storage initialization is
retained but not run. No persistent service or physical mechanism is active.

The first linked replay exposed a valid diagnostic WRITE(10) reaching a
dispatcher with no data sink. Split SCSI now advertises protection for
current all-pages MODE SENSE(6/10) and rejects valid, nonempty writes
before arming OUT. The writable nonsplit planner remains available.
The corrected replay checks enumeration, capacities, interleaved CDC
STATUS and storage reads, generated FAT, OUT halt, clear-feature, failed
CSW with 512 B residue, bus reset and intact image and guards on all three
write rejection paths. The diagnostic fixture uses 26 FAT sectors and
13 files, smaller than the separate staging and icon experiment.

Production/debug growth links use 83,352/84,960 B with 27,296/27,424 B
static SRAM respectively. The modeled split initialization and foreground
peaks are 1,776 and 904 B against 4,096 B. A linked flash budget is not a
stock upgrade or permission to program the board.

The integrated board passed preflight, complete image readback, startup,
sentinels, both stack guards and an advancing idle heartbeat without USB
events. Windows showed A: and B: after a subjectively slower attachment.
Both sfloppy children and the diagnostic disk were present. Floppy reads
returned 80 × 2 × 18 and 80 × 2 × 9, 512-byte sectors, expected boot
signatures and zero final sectors. The identity capture was incomplete.

**Failed stability check.** With one cable attachment, the harness counted
116 then 524 RESET indications, reaching 794 by the sample after normal
eject (result 0, veto 0). These are firmware observations of ISTR bit 10,
not proof of 794 host resets. The latter sample showed 21,851 nonempty
entries, 153 empty entries, 581 re-pends and zero harness faults. Maximum
top, dispatch delay and overall service were 14, 42 and 404,086 timer
ticks. The last figure includes reset handling. The counters cannot
attribute it to a particular command. No throughput or timing acceptance.
Stopped before volume hashes or simultaneous CDC and storage stress.
Offline replay of short MODE SENSE, unsupported VPD and format-capacity
queries completed with halt recovery and REQUEST SENSE on all roles.
Next capture reset timing, preceding SETUP and CBW and per-path maxima
with bounded counters before repeating live traffic. Distinguish multiple
indications during a reset from separate host recovery requests.

The RESET count stayed at 794 from the post-eject sample through cable
removal and the pre-reset check while the heartbeat advanced. The prior
smaller control recorded two indications. The integrated image and guards
matched before reset. Stock vectors, running core, disabled debug and an
independent stock preflight passed after reset. No flash or media access.

An offline instrumentation build separates reset and CTR maxima and keeps
the last 64 reset observations in the mailbox, ending at 20026780 exclusive.
Each records the sequence, timer, heartbeat, SETUP request type and code,
floppy and diagnostic CBW header summaries, address and ISTR. No payloads.
A 75-reset emulator replay retained the last 64 sequence numbers with
guards intact. This build has not run on hardware. The cause of repeated
RESET indications remains unknown.

## Reset recovery and offline observation

2026-12-23 UTC · #24/#25/#29 · MW-USB-01/02/03 · ADR-002/004.
The instrumented control reached idle in SRAM with readback and heartbeat
verified before the bench pause. No connected trace was obtained. Verify
the running image and guard state before resuming. Keep this control and
the later offline candidate separate.

The candidate cold-starts once. After each RESET the caller disables
DADDR, masks the interrupt sources, acknowledges RESET and rebuilds
the stopped banks. The Rust entry checks those preconditions, drains
the old tickets, clears per-LUN sense and returns to the default state.
A failed check must leave USB disabled. Preserve the frozen volume,
event history and uptime. End the old console session. Count configuration
only after the successful status stage. GET_STATUS samples actual endpoint
halt without clearing it. GET_INTERFACE reports alternate setting zero.
See USB 2.0 chapter 9, sections 9.4.4 and 9.4.5.

Use the existing journal-sram probe_window.py --emulate run for SCSI
and UFI in production and debug. It covers both active reads, pending
notification and line coding, bad banks, status requests and halt recovery.
The scheduler supplies elapsed whole seconds to the logger. Reject stale,
duplicate and half-range ambiguous samples. Traffic cannot advance time.
No claim of microsecond timing accuracy follows from the timestamp units.

| Offline measurement | e3df432 | Candidate |
|---|---:|---:|
| Production/debug growth link (B) | 83,352 / 84,960 | 84,144 / 85,752 |
| Static SRAM (B) | 27,296 / 27,424 | 27,296 / 27,424 |
| Cold initialization stack (B) | 1,776 | 1,776 |
| Foreground turn peak (B) | 904 | 888 |
| Separate bus reset entry peak (B) | — | 368 |

The private 86,548 B candidate passed 21 loader mock checks, 75 emulated
resets, write rejection and guard checks. STATUS reports journal pending
after configuration because programming is disabled. This is a different
image from the idle trace control. Neither reset frequency nor IRQ latency
has been measured on the candidate board path.

From the repository root, feed a single observer transcript to
`python3 -B mountweazle/probes/usb-pma/reset_trace.py < observation.log`.
Each event contains sequence, 24-bit SysTick, heartbeat, last SETUP,
last floppy and diagnostic CBW summaries and DADDR/ISTR. The fields are
independent last observations since the prior indication. Zero denotes
no recorded header. A gap suppresses elapsed reporting. The 27 MHz
down-counter wraps in about 621 ms, so min_us is only a lower bound.
A frozen emulator counter cannot measure real time. The decoder recovered
the last 64 rows after ring wrap. Correlate with host observations before
assigning a cause or counting independent host resets.

### Persistence across reconfiguration

For #26–28 the host suite checks both settings destinations through
2,049 interruption points each. Reread the marked page and recover both
copies under current limits before handing out the next candidate. Reject
stale completions. Restoring a verified same-controller backup publishes a
new generation without changing the already attached configuration.

As a stress assumption, model 794 successful configurations at ten per
second without a programming window. Live filtering admits 80 configuration
events before queue limits. Two routine records and one independent critical
record commit once the simulated backend can run. Actual event rates,
persistent ring sizing, physical power cuts and flash operation remain open.

## Instrumented Windows reset investigation

2026-12-23 UTC · #24/#25/#29 · MW-USB-01/02/03, MW-SEC-01 · dc5ce06.
The paused 85,708 B control still had an advancing heartbeat, matching
image samples and intact guards before attachment. Windows showed A: and
B: after a visible delay. The composite parent and USB serial binding
appeared but the diagnostic disk query failed. The control reached 218
reset indications and stopped at its breakpoint with error 7 during
endpoint 6 service (ISTR 8306 hex). Fault status registers were clear.
This is a controller stop, distinct from a PC restart.

Of the final 64 retained records, 32 ended with GET_DESCRIPTOR and
32 with endpoint CLEAR_FEATURE and a floppy REQUEST SENSE header declaring
12 bytes. Those 32 included 31 for LUN 1 and one for LUN 0. Only ten also
had diagnostic READ(10) metadata. The samples are last observations per
interface, not a total ordering. The endpoint at the final stop alone
does not identify the cause. IRQ20 was masked by the failed handoff.
After cable removal the stopped image matched in full. Reset restored
the stock vectors and running core with debug disabled. Independent
stock preflight passed. No flash writes or physical drives.

The older successful split fixture matched a REQUEST SENSE prefix. The
integrated transparent planner demanded an exact six-byte CDB. The same
linked Thumb test on both LUNs succeeded with six bytes and stalled IN
with six trailing zeros. Compare BOT 1.0 §5.1, UFI 1.0 §§3 and 4.11
and the SCSI reference limits in REFERENCES.md. Transport length, CDB
width and data allocation are independent. Keep diagnostics and UFI
separate from any transparent floppy compatibility handling.

A second 86,764 B comparison used warm reset handling and the original
parser. The longest measured reset service fell from 404,100 to 738
ticks at 27 MHz (14.97 ms to 27.33 µs), yet the device stopped after
108 indications. Windows cleared endpoint 84h after a 12-byte REQUEST
SENSE with six trailing zeros and allocation 18. The original parser
rejected it before serializing any reply. See [command limits](M1_COMMANDS.md#windows-floppy-sense-compatibility).
ISTR moved from 8317h to 8300h during the failing service. Both runs
lost the Windows storage interfaces. Stock checks passed between images.

There was also a second endpoint selection in the C acknowledgment path.
In emulation a priority change after Rust selected the endpoint let C
acknowledge its peer. Use the original snapshot and recheck transfer,
fault and bank state before acknowledging. The injected test preserves
the pending peer. The physical trace alone cannot prove that interleaving.

The 86,968 B intermediate image applied the snapshot fix and allowed
the exact padded 18-byte allocation on floppies only. A: and B: appeared
sooner by operator observation. The count reached 44 and stayed there.
21 of the retained resets had diagnostic opcode 03h with declared length
12. Windows verified both floppy geometries, COM5, GPT attributes and
13 files on letterless MOUNTWEAZLE. The concurrent run failed at the
idle poll (stop 4, ISTR 8306h, CDC count 171, BOT count 13,365).
Heartbeat stopped with both guards intact. Windows dropped the nodes.
The complete stopped image matched and stock preflight passed after reset.

The diagnostic regression failed with the floppy-only exception. Moving
the exception to the transparent split boundary passed both interfaces.
Independently the wider offline policy tested all 16 declared lengths
for REQUEST SENSE. Production and debug Thumb runs check full fixed replies,
failed command status and retrieval after unsupported 7Fh and 88h.
Growth links use 84,320/85,928 B and static RAM 27,296/27,424 B
respectively (+176 B code, unchanged static RAM from dc5ce06).

The 87,196 B comparison accepted the 18-byte padded request on both
interfaces. A: and B: appeared almost immediately by operator observation.
Four reset indications, both floppies and all 13 diagnostic files verified.
The diagnostic device received a second form, 03 00 00 00 20 00 followed
by six zeros with host length 32. This image still rejected it. The wider
Thumb regression expects 18 bytes of data and residue 14 on that request.

Under concurrency the count held at four, but idle polling stopped again
at CDC 588 and BOT 14,027. The last Rust ISTR sample selected EP0
(8300h), the stop recorded 8304h. The board subsequently lost its Windows
nodes. Full image, reset and independent stock checks passed. Replaying
an EP0 selection without an EP0 completion and a pending bulk transfer
failed the old Thumb loop. The revised path samples ISTR once more when
EP0 lacks both completion flags. Existing validation still owns the new
sample. No retry loop or unconditional acknowledgment. This is a model
of the observed transition, not a silicon erratum determination.

### Revised poll and command envelope

Reproduction on dc5ce06 plus the local changes uses the split path of
`mountweazle/probes/journal-sram/probe_window.py --emulate`. Exercise
both endpoint orders through status ACK, interrupt arrival after ISTR
selection, and a transient EP0 selection before each storage completion.
Inject a vanished interrupt, persistent empty EP0 hint, reset and overrun
on resample. All four must stop without changing any endpoint. Production
and debug pass. Final growth links use 84,360/85,968 B (+216 B each from
dc5ce06), leaving 46,712/45,104 B. Static SRAM remains 27,296/27,424 B.
Emulated initialization peaks at 1,776 B and foreground at 888 B of the
4,096 B thread budget. These are observed test paths only.

MW-SEC-01 boundary review covers the declared CBW length before slicing,
zero-only extension with an opcode allowlist, independent transfer phase,
failed CSW recovery and no additional writable command. Host checks
include 4,822 of 4,843 measured lines, 1,223 of 1,314 measured branches,
Clippy, ASan and Valgrind. Host and Thumb tests do not establish macOS
behavior, actual interrupt nesting or writable media safety.

Private comparison image 87,004 B, SHA-256
`7dd345646d93f7239442b8d4aa6af3872da42954929431032b984ca73ecddb3a`.
Private telemetry counts resamples and records the last replacement
status. Replay of the exact image checked the three roles at four
declared widths against independent 18-byte no-error replies. All 12
passed. The separate reset sequence exercised 75 resets and guard checks.

Windows 11 build 26300, private 1209:0001, externally powered V4.1,
SWD connected and drives isolated. On both attachments Windows presented
A: (1.44 MB), B: (720 KB), USB serial and the fixed letterless diagnostic
volume. All 13 file hashes matched on each attachment. Initial and warm
attachments each produced two reset indications about 106 ms apart within
each pair. Neither workload added any. No later reset loop or stop.

| Read-only workload | Initial | After safe eject and physical reconnect |
|---|---:|---:|
| Reset counter before → after | 2 → 2 | 4 → 4 |
| Bytes per floppy, two matching prefix reads combined | 393,216 | 1,441,792 |
| Unbuffered STATUS.TXT hash matches | 128 | 512 |
| CDC STATUS replies matching the pending journal message | 512 | 2,048 |
| Diagnostic / console completions before first worker finished | 79 / 511 | 342 / 2,047 |
| Additional ISTR samples | 0 | 1 |

The two disk workers used independent device paths and checked boot
signatures and sector counts before comparing copies. A barrier started
all four workers together. The final sample showed replacement ISTR
8304h (floppy IN), continued heartbeat, intact guards and no error.
Worst reset service was 735 ticks at 27 MHz (27.22 µs). Both normal
parent ejections returned zero without veto. Windows held the composite
parent for removal until unplug. The post-eject absence check therefore
passed only after unplug. No UAC, driver changes or forced dismount.

This qualifies one synthetic read-only Windows sequence, including
warm reset and concurrent traffic. Several changes and live timing
vary between runs. Do not infer a single cause for every reset or
generalize to PC restarts, physical media, full write traffic, UFI,
other hosts or release firmware. No automatic reconnect was added.

After the final unplug the counter still read four. The full SRAM
comparison passed before guarded reset. Stock vectors, running CPU,
debug disabled and independent preflight verified. GW data cable out,
drives disconnected, no firmware flashed.

## Status acknowledgement and disposable writes

2026-12-23 UTC · #24/#25/#29 · MW-USB-01/02/03 · MW-SEC-01

The ARM regression reproduced stale ILLEGAL REQUEST after a successful
transparent command. The split owner now retires the saved error only
on the matching successful CSW completion. Tests interrupt the data
and status stages separately, replay late completions and distinguish
transparent TEST UNIT READY from the attached UFI failure state.
See [command policy](M1_COMMANDS.md) for the exceptions.

The emulator additionally links a private `split_ram` variant. It
accepts exact WRITE(10) commands on the two synthetic SCSI floppies.
The normal fixture, UFI and diagnostics retain their write restrictions.
Each drive has 24 slots of 512 bytes plus one 32-bit key per slot.
Admission counts missing sectors before receiving data. A full overlay
can replace its own entries. It cannot evict another sector. A USB
reset discards a partial sector and preserves complete sectors, even
if their command status was interrupted. Cold initialization requires
zeroed buffers. This provides neither whole-command atomicity nor
persistence through power loss.

Run `python3 mountweazle/probes/journal-sram/probe_window.py --emulate`
in the ARM emulator environment. Both production and debug passed
same-LBA isolation, interruption at 64-byte boundaries, multi-sector
cancellation, loss of status, bounds, size and exhaustion checks.
The production comparison grew from 84,208 to 85,216 linked bytes.
The owner grew from 928 to 936 bytes. Moving the 6,176-byte buffers
and adding 24,768 bytes of overlays consumes 30,944 bytes in the last
32 KiB of extended SRAM. This separate link leaves the dormant upper
service outside that region. Peak observed thread usage was 1,776
bytes on initialization and 788 bytes in the writable poll workload
against 4,096 bytes. These are observed paths, not a worst-case proof.

### Integrated writable Windows trial

The private 87,924-byte SRAM image passed full SWD readback and idle
checks. With physical drives disconnected, Windows bound the two
synthetic floppies to A: and B: and mounted MOUNTWEAZLE read-only
without a letter. The host checked the private parent, child devices,
driver, geometry, boot signatures and letter mappings before exclusive
file creation. Each drive received a distinct 1,196-byte file. Both
flushed and read back correctly. All 13 diagnostic hashes matched
before and after the writes. The two initial USB reset indications
remained at two, the heartbeat advanced and both stack and buffer
guards passed. Normal parent eject returned 23, then succeeded on
retry without a forced dismount or service change.

After a five-second physical USB disconnect with external power
maintained, the observer saw A: appear before B:. No per-volume
mount timestamps were collected. Both original test files matched
byte for byte without recreation. All 13 hashes matched again with
diagnostics still letterless. The guard checks passed and the reset
count reached four, two per attachment. The second safe eject also
returned 23 then zero. This tests retention across a powered USB
reconnect only. It does not establish power-loss persistence or
predict the order in which Explorer displays drive letters.

### Interpreting the attachment reset pair

Both second resets occurred at address zero, with GET_DESCRIPTOR
(80h/06h) as the last setup and no intervening BOT header on either
interface. The measured intervals were 106.003 ms on initial attach
and 105.002 ms on reconnect, modulo the 24-bit 27 MHz timer period
(621.378 ms). These are lower bounds between indications. The largest
observed reset service time was 728 ticks (26.96 µs). The first reset
on reconnect still sampled the previous session's address and history.

This matches the [Microsoft USB team's enumeration sequence](https://techcommunity.microsoft.com/blog/microsoftusbblog/how-does-usb-stack-enumerate-a-device/270685/)
for Windows 7. The trace records only the first setup word and does
not establish the descriptor type, host timing policy or reason for
each Windows 11 reset. Treat this pair as a baseline on this host.
Keep handling both resets and investigate renewed resets during steady
traffic separately. The count remained four through final disconnect.
Full image comparison, reset to stock and independent SWD preflight
passed. No flashing or physical media access.

### Writable BOT phase recovery

2026-12-23 UTC · #24 · MW-USB-01, MW-SCSI-01, MW-SEC-01 · T-USB-01,
T-SCSI-01 · ADR-002/004 · development baseline `37742a9`.

The initial writable test checked the OUT halt and immediately reset
the bus. Clearing the halt exposed a missed error in the status wrapper.
For a one-sector WRITE(10) with a 64-byte host transfer, the planner
had converted the disagreement into BAD FIELD. The resulting CSW
reported 01h (command failed). The transport needs the intended
512-byte length to report 02h (phase error).

[USB-IF BOT 1.0](https://www.usb.org/sites/default/files/usbmassbulk_10.pdf)
§§5–6, table 6.1 and §§6.7.1–6.7.3 cover the host and device expectations.
The local bot.pdf digest matched the reference manifest. In the private
split_ram link the new checks cover otherwise admissible WRITE(10)
commands. Only an exact OUT can publish data.

| Host wrapper or transfer | Recovery observed in the ARM model |
|---|---|
| Missing data (case 3) | Phase error directly |
| IN for a write (case 8) | Halt IN, clear IN, phase error |
| 64-byte OUT for one sector (case 13) | Halt OUT, clear OUT, phase error |
| Excess OUT, invalid LBA or over-budget request | Rejected before receiving data, failed CSW with full residue after clear |
| Short packet during an admitted write | Failed CSW after clear, residue counts the uncommitted sector |

For all three phase errors the test verifies both halts after CSW
acknowledgement, performs floppy class reset and endpoint recovery,
then reads both drives at the same LBA. For a short second sector
the first sector remains complete and the old second sector survives
without resetting the bus. Host software must ignore phase-error
residue. The emulator checks its encoding for regression purposes.

Reproduce with the ARM command above. The production and debug
writable links shrink by 24 bytes each to 85,192 and 86,800 bytes
respectively. Lower SRAM stays at 21,128 and 21,256 bytes, the upper
buffers at 30,944 bytes. Peak initialization and writable poll stack
remain 1,776 and 788 bytes out of 4,096. No new allocation, endpoint,
IRQ or flash operation. These recovery paths were exercised in
emulation only. The earlier Windows trial covered ordinary writes.

### Writable storage under CDC backpressure

2026-12-23 UTC · #24/#25 · MW-USB-01/03, MW-SEC-01 · T-USB-01/03 ·
ADR-002/004 · development baseline `a071fd5`.

Run the ARM emulation command under [status acknowledgement](#status-acknowledgement-and-disposable-writes).
The writable exercise in [emulate_split.py](../../../mountweazle/probes/journal-sram/emulate_split.py)
supplies STOP, HELP and STOP in one CDC OUT packet. The host model
withholds the first CDC IN completion through a floppy WRITE(10) and
a simultaneous diagnostic boot-sector read, including both status
acknowledgements. Each foreground turn checks that the parked reply
stays unchanged and the parser cannot accept a new OUT over the
retained commands. Both status wrappers must have their own tag,
success and zero residue. Releasing IN must deliver the three replies
in order and rearm reception. Repeat on drive B at the same LBA with
a different pattern, then verify both drives independently.

The reset variants interrupt A before each of the eight 64-byte
packets while all three channels are active. Each checks the first
fresh HELP response and both previous sectors. Production and debug
passed. The test adds no firmware code. Observed writable poll and
initialization peaks stayed at 788 and 1,776 bytes of 4,096 respectively.
The private 87,896-byte SRAM image also passed register emulation
with delayed CDC IN, both writable drives, matching diagnostic boot
sectors, write protection on diagnostics and intact guards.

A Windows application delaying reads can leave capacity in the host
driver. Only the controlled emulator establishes the exact interval
without a USB acknowledgement. This exercise covers Mount mode on
synthetic storage. Flux protocol compatibility needs independent evidence.

#### Windows slow-reader trial

On the externally powered V4.1 with physical drives disconnected,
Windows 11 saw A: (1.44 MB), B: (720 KB), a serial port and read-only
letterless MOUNTWEAZLE under the private test identity. Check the
composite parent, interface ancestry, driver, capacities, boot sectors
and device-to-letter mappings before creating files. The four workers
started at a barrier. Each storage worker waited for the first CDC
batch before proceeding.

* The serial worker sent 64 batches of eight STATUS lines. It delayed
  reading for 500 ms on the first batch and 15 ms on each later batch.
  All 512 replies matched. Device counters advanced by 64 CDC OUT
  and 512 CDC IN completions.
* Each floppy worker exclusively created a new 1,196-byte test file,
  changed its sequence number 24 times, flushed each version and read
  it back. All 48 comparisons passed. During the measured pauses the
  host completed 23 checks on A: and 24 on B:.
* All 128 unbuffered STATUS.TXT reads matched the expected digest and
  completed during the pauses. All 13 diagnostic hashes matched before
  and after the workload and again after reconnect.

The reset counter held at two during the workload. With external
power maintained, a physical USB reconnect returned A: and B: with
both final sequence numbers and file contents intact. The counter
reached four, consistent with two attachment pairs roughly 106 ms
apart within each pair. SRAM guards and heartbeat passed. Both normal
parent ejects returned 23 then zero on retry, without elevation,
forced dismount or Windows service changes. The [Windows event review](#windows-safe-eject-investigation)
identified the process behind both refusals. This test measured a slow
application reader. USB driver queue depth was unmeasured.

After final data cable removal, the reset counter was still four.
Full SRAM image comparison passed before reset. Stock vectors, running
core, debug disable and a separate stock preflight passed. No firmware
was flashed and no physical drives were attached.

### Windows safe eject investigation

On 2026-12-23, Windows named `SearchIndexer.exe` in all four
first-attempt refusals during the writable split trials. Each System
log event listed both synthetic floppy children (1.44 MB and 720 KB).
None listed diagnostics or CDC. The pattern occurred with ordinary
and delayed console reads. Both earlier read-only ejects succeeded
on the first attempt.

| Writable run | Kernel-PnP 225 UTC | Normal retry succeeded after |
| --- | --- | ---: |
| Ordinary, first attachment | 17:02:48.906 | 28.2 s |
| Ordinary, reconnect | 17:05:16.857 | 28.8 s |
| Slow reader, first attachment | 17:28:19.090 | 27.4 s |
| Slow reader, reconnect | 17:30:39.517 | 28.5 s |

The parent [eject request](https://learn.microsoft.com/en-us/windows/win32/api/cfgmgr32/nf-cfgmgr32-cm_request_device_ejectw)
returned 23 with [veto type zero](https://learn.microsoft.com/en-us/windows/win32/api/cfg/ne-cfg-pnp_veto_type)
(unknown). The process attribution comes from the event log.
The retry intervals measure time between helper log writes. They
cannot establish how long a handle remained open or which file
Windows accessed.

To reproduce the correlation, select single-attempt helper logs with
one verified private parent. Match the complete parent instance to
System provider `Microsoft-Windows-Kernel-PnP`, event 225, XML field
`DeviceInstance`. Compare event UTC with log modification time within
one second either side and inspect `ProcessName` and `VetoingDevices`.
Keep device identifiers and full paths private.

Across 78 eligible attempts on December 22–23, 22 of 23 refusals
matched a unique SearchIndexer event. None of 55 successes matched.
The result held with 250 ms and five-second windows. The December 22
05:51:23 UTC refusal remains unexplained even with a one-minute
search either side for any System event 225.

For the next bench run, close test handles and request normal parent
eject. On refusal, leave USB connected, capture the event, wait about
30 seconds, revalidate the controller and retry once. If refused again,
stop and report the veto. Verify successful removal before unplugging.
All four recent retries succeeded with Windows Search running. No
service change, forced dismount or firmware workaround is indicated.

### BOT case 2 through EP0 with both storage interfaces active

M1 #24/#25/#29, MW-USB-01/03, MW-SCSI-01, MW-SEC-01. Development base
`22a58fa`. The pinned USB-IF MSC BOT 1.0 digest matched the reference
manifest. See §§5–6, table 6.1 and Reset Recovery in §5.3.4.

The new Thumb regression presents a no-data CBW for INQUIRY on each
interface in turn. It checks the tag, zero residue and phase-error CSW,
both halts, the addressed class reset, IN and OUT clears and the status
ACKs through EP0. An independent CDC reply and sibling boot-sector read
must survive unchanged. Both interfaces then complete TEST UNIT READY.
Both SCSI and UFI emulator profiles passed in production and debug.
Peak IRQ plus service was 5,453 model instructions in these read-only
profiles. No firmware or memory layout change is required by this test.

A separate 87,252-byte private V4.1 image leaves 11,052 bytes of the
96 KiB window free. For one successful no-data drive A readiness command
only, the device planner supplied a one-byte IN intent. The normal BOT
implementation produced the phase error. The test hook is absent from
repository builds. It has no host configuration command or write path.
The local replay verified recovery, repeated readiness, read-only storage
and guard checks across 75 bus resets. See the [loader incident and
verification procedure](STOCK_BENCH.md#launch-address-verification-after-relinking).

After the corrected release Windows 11 build 26300 enumerated the
read-only split controller using the private test PID. Two reset
indications preceded the injected readiness phase disagreement. The
trace saw exactly one phase-error CSW completion, clear-feature requests,
zero Bulk-Only Mass Storage Reset requests and two more bus reset
indications. Both LUNs then served commands. This establishes recovery
via a bus reset on this host. It does not establish that Windows followed
the targeted §5.3.4 sequence. Targeted ordered clears with both sibling
interfaces active remain emulator evidence.

Before and after Windows sleep, the composite, both USBSTOR interfaces,
floppy children, diagnostic volume and COM5 retained their identities.
The storage device names obtained from the interfaces mapped A: to
1.44 MB and B: to 720 KB. The fixed diagnostic partition stayed letterless
and all 13 reference files matched. Each pass compared two complete
reads per floppy and 512 concurrent CDC STATUS replies. Windows recorded
Kernel-Power events 42 and 107 six seconds apart. The board remained
externally powered, its heartbeat advanced and the reset count stayed
at four. This is a functional resume check only. It does not qualify
suspend current, independent USB power loss or remote wake.

The Windows boot time advanced on restart with external GW power
maintained. The same identities, A: and B: mapping, letterless volume,
COM5 and all 13 diagnostic files matched again. Both complete reads of
each floppy matched the earlier disk hashes. Across the three passes,
1,536 concurrent CDC STATUS replies passed. The reset count rose from
four to seven during restart and stayed at seven during verification.
The phase error occurred only once across the entire attachment.
Windows accepted the first safe eject request.

After disconnection the first recovery process ended without a result.
A fresh observation confirmed the running SRAM fixture and advancing
heartbeat. The complete 87,252-byte image then matched before reset.
Stock preflight passed with the core running and debugging disabled.
All 262,144 flash bytes matched both independent stock 1.6 backups.

### M1 BOT acceptance review and integrated timing method

2026-12-23 UTC · #24 and #25 · review base `21507df`. The target
is the Greaseweazle V4.1 AT32F403A with private read-only SRAM media.
Verified cached digests with `reference_cache.py arm.pdf rm.pdf bot.pdf usb2.zip`.
References are BOT 1.0 §§5–6, USB 2.0 §§9.2.6.2–9.2.6.5, Arm DUI
0553B §4.4 and Artery RM 2.06 §4.3.15 and system timer description.

| Criterion | Evidence and scope |
|---|---|
| T-USB-01 | Rust wrapper tests cover signature, size, flags, LUN and CDB lengths. The independent thirteen-case table checks direction, data, halt, residue and CSW. Thumb replay exercises both storage interfaces, GET MAX LUN, reset and ordered endpoint clears while other transfers are pending. The preceding Windows trial covers bus recovery. Accept the M1 protocol test scope. A particular host need not issue both recovery sequences. |
| T-SCSI-01 | [Command matrix](M1_COMMANDS.md), golden CDBs and negative vectors cover the planners. [Dual capacity trace](M1_DIRECT_IDENTITY.md#dual-capacity-trace-and-corrected-replay) records Windows formatting and capacity behavior on the earlier synthetic control. Keep control and integrated coverage separate. |
| T-SEC-01 | Reproducible mutation campaign in `phase_order.rs` uses seed 0x24501398, all 256 opcodes, 16 lengths and eight variants each. Each of 24,576 invalid wrappers halts before planning. Each of 8,192 valid wrappers reaches both read-only planners. Check reply bounds, read extents, absence of write plans and reset recovery. No physical drive backend is reachable. This covers the M1 BOT boundary only. |

Run `cargo test --locked --manifest-path mountweazle/crates/core/Cargo.toml`,
`bash mountweazle/quality/host.sh check` and the ARM emulator
`probe_window.py --emulate` with the documented environments. Four
production/debug SCSI/UFI recovery replays passed. Keep asynchronous
backend cancellation, physical writes and release qualification separate.

The private timing build removes the one-shot phase error. Its 87,376
bytes leave 10,928 bytes in the qualified 96 KiB window. SHA-256
`03a84009c0f7f1228a5ff8b9075b8139a9a3d4a463ed058d9fb3acf808647b6d`.
The 24-bit SysTick downcounter runs at the assumed HCLK/8 (27 MHz).
Sample before stack painting, after memory and peripheral preparation,
and after Rust initialization and attachment. Keep DADDR disabled until
the clock and elapsed-time checks pass. The 50 ms regression budget is
local to this probe. It is independent of USB request deadlines. The
post-return check cannot interrupt a hung constructor. The emulator
instruction cap and external idle check remain necessary. Multiple
counter wraps are ambiguous.

The exact-image replay rejected zero elapsed time and 1,350,001 ticks
before enabling the device. It accepted 1,350,000 ticks and a single
wrap. It also exercised 75 resets, storage overlap, CDC and write
refusals. The first instrumentation build misread the direction byte as
the LUN. A three-way INQUIRY check caught this before upload. Decode
the high byte of PMA word six and keep separate opcode bitmaps per LUN.
A set bit records receipt only. No payload or LBA is logged.

The mailbox keeps 16 logarithmic bins per timing series. Bucket zero
covers 0–1 ticks, buckets 1–14 cover [2^n, 2^(n+1)) and the final bucket
includes all larger samples. Capture IRQ body through publication,
foreground pickup, reset, EP0, other transfers and idle poll under
PRIMASK separately. The service samples start in the handler and end
after the Rust call returns. They include instrumentation and can include
preemption. They exclude wire-to-IRQ delay. Idle poll samples exclude
the final bookkeeping and unmask. These are internal latency samples.
A bus trace would be needed to measure complete host request timing.

### Integrated timing and host command observations

Windows 11 build 26300, one powered V4.1 attachment, external supply,
drive ribbon disconnected, no raw media or firmware writes. Private
artifacts under `.session/split1077/split-adapter/phase1176/integrate1212/optionA/timing1398`.
The private startup and IRQ wrappers use the shared
[time checks](../../../mountweazle/probes/journal-sram/split_timing.h).
The Rust service and command paths are unchanged from the review base.
The measurement code is absent from the shipping build.

Startup took 428,617 ticks (15.875 ms) through the attach check, with
24,376 ticks (0.903 ms) before cold Rust initialization. Two adjacent
counter reads differed by zero ticks at startup. This sets no bound on
instrumentation overhead. Full upload readback, guards, an advancing
heartbeat and zero idle USB activity preceded the cable connection.

| Interval through safe removal | Samples | 99th percentile upper bound (µs) | Maximum ticks | Maximum (µs) |
|---|---:|---:|---:|---:|
| Handler body to token publication | 83,685 | 0.593 | 15 | 0.556 |
| Handler sample to foreground pickup | 83,685 | 4.741 | 146 | 5.407 |
| Bus reset | 2 | — | 772 | 28.593 |
| EP0 | 1,116 | 37.926 | 2,552 | 94.519 |
| Other endpoints | 82,567 | 75.852 | 4,622 | 171.185 |
| Masked foreground poll | 82,529 | 37.926 | 1,812 | 67.111 |

The two resets occurred during enumeration. No further reset occurred
through concurrent traffic or ejection. Per-endpoint maxima in descriptor
order EP0–7 were 2552, 309, 1070, 944, 1305, 2302, 3994 and 4622 ticks.
The longest interval was diagnostic OUT. The final count was 1,317
re-pends and 85 empty entries, including 76 empty entries before the
host workload. No fixture fault or guard failure occurred. Treat empty
entries as residual overhead. Endpoint samples record the selected
endpoint at dispatch and cannot count completed host transfers.

The reset sample is below USB 2.0 §9.2.6.2's 10 ms recovery interval.
EP0 service intervals are short compared with the 50 ms SetAddress
status limit in §9.2.6.3. Neither comparison proves an entire control
transfer deadline. There was no independent bus analyzer, clock
calibration or nesting measurement. Use these observations for the
integrated M1 timing baseline only. Keep cold boot, power compliance,
worst-case response and physical drive scheduling separate.

* The host verified two complete matching reads each of A: (1.44 MB)
  and B: (720 KB). Both disk hashes and the composite identity matched
  the previous restart control. All 13 letterless diagnostic files
  matched. All 512 COM5 STATUS replies arrived before either disk
  worker finished. Normal safe eject succeeded on the first request.
* Both floppy LUNs received opcodes 00, 03, 12, 1A, 23, 25 and 28 hex.
  Diagnostics received 03, 12, 1A, 23, 25, 28 and 85 hex. Receipt of
  85h does not establish support for it. See the [command matrix](command-compliance.csv).
  Write and format evidence comes from separate disposable RAM tests.
  Windows did not exercise every optional command in this run.
* Windows Shell reported System.IsPinnedToNameSpaceTree false for
  both floppy drives and true for C: and G:. Explorer listed the two
  floppies under This PC in the main pane. Sidebar presence is a poor
  test of enumeration or readability. No shell settings were changed.
  In a separate comparison on the same PC, the owner also observed
  that Explorer omitted an FD-05PU from the navigation tree. The
  FD-05PU shell properties were not measured.

MW-SEC-01 review covered usb-packet-capacity and usb-lifetime. Replayed
bounded parsing, rejection before data transfer, reset invalidation and
ordered rearming. The probe stores only timing and command metadata.
No flash, physical media, host policy or service changes were needed.

After safe eject and confirmed disconnection the complete SRAM image
matched. The guarded reset restored the stock vector table, running core
and disabled debug state. Preflight passed and the read-only comparison
of all 262,144 flash bytes matched both independent stock 1.6 backups.
Local checks passed 239 Rust tests, Clippy with warnings denied, the
readability pass, GCC and Clang checks, sanitizers and 100,000 PMA
fuzzer runs. LLVM coverage reached all 18 branches in the timing helper.
The host tests and private timing code add no release image bytes.

## CDC fallback and Flux protocol isolation

2026-12-23 UTC · #25 · MW-USB-03, MW-DIAG-01, T-USB-03, ADR-004 and
MW-SEC-01. Development base `c743880`. These are offline tests. The
Windows timing measurements above used the earlier integrated image.

### Mount with storage unavailable

The split adapter validates settings before enumeration. Read-only
fixture selector 2 provides a malformed schema version to the same
validator used for the SCSI and UFI fixtures. A validation or storage
planning failure selects the Mount recovery console. It cannot select
Flux. The console still requires working USB hardware and a logger.
A fault after configuration cannot silently change the host's interface
list. A different plan requires a completed bus drain.

The CDC descriptor is 75 bytes with two interfaces. The minimum packet
memory plan is 336 bytes (64 for the table, 16 for notifications and
four 64-byte banks). The host test rejects 335. The ARM harness keeps
its full 592-byte table and synthetic workspace for this comparison.
Both production and debug Thumb replays leave EP4–7 at NAK with old
command packets in RAM. Requests for absent endpoints and BOT class
requests stall. CDC endpoint status and the console still work.

The replay interrupts `RECO` with a reset, then sends a whole `RECOVER`.
Only completion of the reply followed by a bus reset makes recovery due.
Repeated CDC-only attachment preserves the request. A frozen letterless
diagnostic plan can satisfy it on the next reset. A disabled or automatic
letter plan needs a fresh recovery layout. Tests cover stale receive
tickets, missing acknowledgements and the return to both storage pairs.
Storage remains unavailable while the underlying failure persists.

### Independent Flux check

`emulate_flux.py` runs the pinned 1.8 stock ARM application's
`floppy_configure` and `floppy_process` before linking the Mount probe.
Unicorn substitutes the USB packet boundary, time and board helpers.
V4.1 fields and a 128 KiB buffer are synthetic. The stock parser handles
GET_INFO (`00 03 00`) whole and split at either byte boundary, and
discards an interrupted command on reconfiguration. Each complete
command returns exactly one 34-byte reply. Idle calls emit nothing.
The Mount console sends no binary response to these bytes and rejects
the line when terminated.

With the emulator environment active, capture the complete log. Run
the second command using a Python installation containing Greaseweazle
1.23. Its USB module must match the SHA-256 in the reference manifest.

```sh
probe=mountweazle/probes/journal-sram
python3 -Bu "$probe/probe_window.py" --emulate > replay.log &&
    /usr/bin/python3 -I -B "$probe/flux_client.py" < replay.log
```

The unmodified [client parser](https://github.com/keirf/greaseweazle/blob/623f6d369904c60b3ba61ca9a90934d77723bfa4/src/greaseweazle/usb.py)
accepted both captured replies over an in-memory serial adapter. A
negative control prepending a console line failed as expected. CI runs
the stock byte checks and requires a CDC-only stack report for each
build. Client replay is an additional local check.

The read-only split link grew from 84,688 to 85,272 bytes in production
and from 86,296 to 86,880 in debug. Accounted SRAM stayed at 27,296 and
27,424 bytes respectively. All ten stack profiles passed. The highest
observed thread use was 1,912 of 4,096 bytes at initialization. The
CDC-only register turn used 704 bytes. These observations bound only the
exercised paths.

This completes the proposed M1 evidence for review alongside concurrent
Windows traffic. It does not exercise a live mode transition, magnetic
media, a real serial port or the installed 1.6 firmware. M5 retains mode
handoff and broader client qualification. Public USB identity and final
release approval remain separate.
