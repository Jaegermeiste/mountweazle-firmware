# M1 bench evidence and acceptance

## Owner acceptance

**Accepted on 2026-12-31 UTC for private M1.** The owner approved the
published guide as a preview, accepted the evidence and limitations for
all 15 [test IDs](#evidence-against-the-15-m1-tests), and authorized
closure of [#3](https://github.com/Jaegermeiste/mountweazle-firmware/issues/3)
and [M1](https://github.com/Jaegermeiste/mountweazle-firmware/milestone/2).
This completes the transport and early observability gate and permits
progression to M2. It grants no permission to publish firmware, change
USB identity, operate hardware or write media.

| Decision | Evidence accepted | Limits carried forward |
|---|---|---|
| #69 and #52 · Guide | [Settings](https://github.com/Jaegermeiste/mountweazle-firmware/wiki/Understanding-settings), [troubleshooting](https://github.com/Jaegermeiste/mountweazle-firmware/wiki/Settings-help) and [backup](https://github.com/Jaegermeiste/mountweazle-firmware/wiki/Settings-backups) at wiki revision `ede1ba2d5fce968d2af6f83ad8d2031a91deaaeb`. The walkthrough covered defaults, error messages, examples and undo choices. | Complete the supported access, apply, export and restore walkthrough with live maintenance and release documentation in M5 #43/#56 and M8 #57. |
| #70 and #11 · Evidence | Windows exercised synthetic disks, the editor and FAT repair. The V4.1 retained both settings slots, both journals and the synthetic crash archive across power removal. The host and ARM replays consumed the recovered records. | These runs used separate builds. Interruptions during programming were simulated. Brownout protection remains best effort. Revisit integrated operation and fault handling in M5 #43 and M8 #16. |
| #71 and #3 · Exit | The Windows experiment established a private SCSI/BOT baseline. No physical floppy was required. | M2–M4 cover mechanisms and physical media. Recheck 1.2 MB formatting in M4 #40. Carry UFI Code 28, letter assignment and generic fallback into M8 #44. Production identity remains a release blocker under M8 #66. |

The accepted development tip was [4417c3f](https://github.com/Jaegermeiste/mountweazle-firmware/commit/4417c3f16bd19c7ba056f95e332fe29ef7c050f1).
The changes since the tested code at `1d968ab` were documentation,
traceability, guide metadata and illustrations. All five workflows
passed, including [both ARM profiles and AT32F4](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/52925960453)
and [four CodeQL analyses](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/52925959811).
The dated plans and intermediate stops below remain as historical evidence.

## M1 exit review for durable storage

2026-12-31 UTC · [#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11) ·
[reviewed revision](https://github.com/Jaegermeiste/mountweazle-firmware/commit/1d968ab2cb5cee8034dfade1927874af7c927679)
· ADR-011, ADR-012 and ADR-015. This review supersedes earlier planning
estimates below. Those dated records preserve failed attempts and limits.

All five hosted workflows passed on this revision.
[ARM replay and AT32F4](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/52921107462)
combined all 18 cases. [CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/52921107573),
[host quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/52921107534),
[guide review](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/52921107492)
and [CodeQL](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/52921106978)
passed. All four CodeQL analyses returned zero results. The optional
extended, profiler and diagnostic-volume jobs skipped this push.
The supplemental local replay below used private copies of the records.

**The owner accepted #67 and #68 for private M1.**
The board demonstrated persistence across complete power removal. Tests
interrupted programming in simulation. The controller did not lose power
mid-write on the bench. No real floppy media were involved.

The [roadmap](../ROADMAP.md) requires no real floppy media for M1.
The [test matrix](../TRACEABILITY.csv) explicitly calls for simulated
power cuts in T-LOG-02. T-CFG-01 requires recovery and T-CFG-02 includes
torn commits and restore. Neither specifies a number of physical cuts.
The [owner review](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11#issuecomment-8013345116)
originally held the gate for actual store integration. A clean cold boot tests persistence.
A deliberate interruption during programming tests a different failure
and needs a separate decision. No write, restore or interruption is
authorized by this review.

### Decision for the remaining M1 work

#### Journal and crash archive · #27 / #67

1. **Ownership and recovery passed.** Review the [page checks](#physical-page-binding),
   [independent recovery](#recovery-boundary) and [live operations](#physical-durability-qualification-from-915).
   USB and drives were disconnected. Each grant named one page. Locked
   controller readback and full bank comparisons checked untouched bytes.
   The largest batch erase took 18.52 ms. After the lost 917 reply, the
   team recovered independently from the predicted image without replay.
2. **Both rings passed.** Pages 8 and 12 retained the initial events.
   Pages 9 and 13 held 32 critical and 31 routine events. Both batches
   reported two drops and the routine path suppressed one repeat.
   [ARM contention](#arm-continuation-from-the-915-store) demonstrated
   critical priority when routine arrived first. The separate physical
   approvals exercised each writer individually.
3. **Retirement and recovery passed.** The [writer](../../../mountweazle/probes/usb-pma/split_durability.rs)
   requires [locked full-store equality](../../../mountweazle/probes/journal-sram/batch_sram.c)
   before retiring the synthetic report. ARM replay checked warm retention
   and duplicate suppression. Page 10 survived power removal. The
   [921 observer](#low-first-integration-and-cold-archive-observation)
   confirmed the archived text checksum from storage with no new fault.
   A real panic was never induced.

#### Settings and rollback · #28 / #68

1. **Authorization and recovery passed.** The [first installation](#first-physical-settings-installation)
   and [replacement](#physical-settings-replacement-routine-append-and-rollback)
   used independently checked proposals and bounded destinations.
   The host compared complete banks and verified return to stock.
2. **Activation and rollback passed within the test split.** The board
   stored generation 1 SCSI, generation 2 UFI and the original values at
   generation 3. The two remaining slots matched independently after
   power removal. Observers 916 and 921 selected generation 3 SCSI.
   [Editor replay](M1_FLASH_HEADROOM.md#editor-activation-and-rollback-under-interruption)
   checked deferred activation. Host tests refused missing profiles,
   malformed and stale edits. No live USB editor controlled the writer.
3. **Interrupted recovery passed in simulation.** Both ARM profiles
   exercised [first-install recovery](#integrated-supervised-bank-replay)
   and [cuts during replacement](#arm-continuation-from-the-915-store).
   Retain ambiguous evidence and require a fresh decision. Neither a
   clean cold restart nor the failed 917 poll proves brownout behavior.
   The rollback used the known original payload. A user-initiated restore
   from a backup file on the target remains outside this demonstration.

#### Diagnostic review with recovered records · #26 / #70

The reviewer ran `cargo test --frozen --tests` and its `--release`
equivalent on the reviewed core (Rust 1.100.1, x86-64 Linux).
Each passed 273 tests. The one fixture-dependent test normally runs
in ARM replay. Two additional private host checks used copies of the
published tests with the following input changes. Firmware was unchanged.

* Supply the 55 storage pages starting at bank offset 0x24800 from
  each independently verified 921 postimage to the [mount walkthrough](../../../mountweazle/crates/core/tests/settings_walkthrough.rs).
  Select the crash on page 10 and render page 9 then 13 separately
  because EVENTS.LOG has one slot. Independently construct the expected
  newest rows using boot 917 or 918, IDs 3 or 2 and 60,000,000 µs steps.
  A 61-byte header leaves exactly eleven 41-byte rows. The omitted
  counts are 21 and 20 respectively. These older events remain stored.
* Both builds and captures passed generation 3 selection, SCSI,
  letterless attributes in both GPT copies, backup round trip with a
  synthetic controller identity, ACTIVE.INI, SNAPSHOT.BIN, CRASH.TXT,
  EVENTS.LOG, protected sector rejection and FAT regeneration. The
  harness supplied boot ID 1 and selected the report inputs.
* In the [regeneration tests](../../../mountweazle/crates/core/tests/m1_boundaries.rs),
  use the matching recovered copy, both configured drive limits,
  selected page 0, generation 3, page 10 crash and each event page in
  turn. Keep disposable staging separate. All four cases passed per
  ring in each build. They compared exported sectors, checked the
  expected runtime repair event and rejected partial staging across
  interrupted repair. No test persisted a new repair event to the GW.

A private extension to [the split ARM replay](../../../mountweazle/probes/journal-sram/emulate_split.py)
also started a fresh CPU per profile with the matching 55 pages and
no retained report. Use selector 0, expected generation 3, CRC of
the original SCSI payload and the cold archive check. Both profiles
served both synthetic INQUIRY requests, rejected a one-byte-short
archive comparison, accepted the complete text and preserved every
store byte. The production and debug links respectively used 94,108
and 95,716 flash bytes and 26,640 and 26,768 static SRAM bytes. The
review added no firmware code.

This joins physical records to the host renderer. The earlier Windows
session used synthetic snapshots. No single deployed USB build performed
this entire sequence. The owner accepted #26 with this split
record and applied [#29's Windows disposition](https://github.com/Jaegermeiste/mountweazle-firmware/issues/29#issuecomment-8013328426).
No descriptor change arose from this work. Keep the 1.2 MB format
failure and UFI Code 28 visible. The production identity gate remains
with #66 in M8.

#### Guide and owner review · #52 / #69–#71

Rechecked the [local guide](#local-guide-and-evidence-review) against
`1d968ab`. The wiki base and seven-file digest below still match.
[Home](https://github.com/Jaegermeiste/mountweazle-firmware/wiki/Home)
and the local sidebar lead to Understanding-settings, Settings-help and
Settings-backups. Relative links resolve, four diagrams parse and all
17 error messages match. The published pages match the reviewed drafts.

Both host profiles reproduced the Letterless, Floppy and SCSI defaults,
12 supported combinations and six UFI refusals. A missing profile and
duplicate presentation were rejected. The edit, activation, rollback
and backup examples agree with the library checks. A reader can identify
the active file and repair a draft. The preview refers to future release
instructions for opening a letterless volume, applying a set and
exporting or restoring it. There is no supported end-user walkthrough
of those controls on this revision. The owner accepted this preview scope under #69.

For T-SEC-01 the local Linux runs used MW_SEED=921 and MW_RUNS=1000000
with [host.sh](../../../mountweazle/quality/host.sh) (Clang 21.1.8)
and [rust.sh](../../../mountweazle/quality/rust.sh) (Rust nightly
4d56d8a17), both in fuzz mode. These exercise packet memory allocation
and settings parsing. No physical motor or media was present.

All 15 IDs below match #11 and TRACEABILITY.csv exactly once.
The [owner decision](#owner-acceptance) records the accepted limits.

### Evidence against the 15 M1 tests

| Test | Evidence and disposition |
|---|---|
| T-USB-01 | #24 closed. [BOT cases and endpoint recovery](M1_SPLIT_USB.md#m1-bot-acceptance-review-and-integrated-timing-method) cover the M1 boundary. |
| T-USB-02 | #29 experiment accepted. [Windows observations](M1_DIRECT_IDENTITY.md) include occupied letters, sleep and restart. Preserve the 1.2 MB format failure, generic fallback and UFI Code 28. Closed after #26. |
| T-USB-03 | #25 closed for private M1. [Concurrent traffic and Flux separation](M1_SPLIT_USB.md#cdc-fallback-and-flux-protocol-isolation) do not qualify every release command. |
| T-USB-05 | Private identity only. Production authorization and collision review remain with [M8 #66](https://github.com/Jaegermeiste/mountweazle-firmware/issues/66). |
| T-SCSI-01 | #24 closed. Retain the [command matrix](M1_COMMANDS.md) and the distinction between host traces and emulated paths. |
| T-DIAG-01 | #26 SRAM scope accepted. Carry early status, logs and fallback forward. Do not claim the first identity tests used durable storage. |
| T-DIAG-02 | Windows presentation and disabled-volume recovery exercised. Generation 3 selected Letterless on both host GPT copies. |
| T-DIAG-03 | [Windows editor](M1_DIAGNOSTIC_INTEGRATION.md#guarded-arm-staging-on-windows) passed in RAM. Host protected and multiblock refusals passed. See recovered-record review above. |
| T-DIAG-04 | [USB repair](M1_DIAGNOSTIC_INTEGRATION.md#integrated-fat-repair-on-usb-reset) used synthetic stores. Recovered records survived offline corruption and interrupted staging. Runtime repair event checked. |
| T-DIAG-05 | Host files matched generation 3, archived text and each journal snapshot. Boot ID supplied by host. Live CDC has separate evidence. |
| T-LOG-01 | #27 [registry and filtering](M1_RETAINED_LOGGING.md), batch counts and decoded records agree. Log truncation differs from queue drops. |
| T-LOG-02 | #67 physical readback and cold retrieval passed. [Full rings](M1_FLASH_HEADROOM.md#full-ring-foreground-latency), priority and cuts exercised offline. |
| T-CFG-01 | #68 physical startup and rollback passed. Negative edits and torn commits covered offline. |
| T-CFG-02 | [Schema migration](M1_SCHEMA_2.md) and [backup tests](../../../mountweazle/crates/core/tests/snapshot.rs) passed offline. Physical rollback used known values. |
| T-SEC-01 | Seed 921, 1,000,000 runs each of host.sh fuzz (PMA) and rust.sh fuzz (settings) completed without failures. ARM grant refusals and full board comparisons cover isolation separately. See [security scope](CONTROLLER_SECURITY.md). |

### What still prevents a physical write trial

Historical assessment before the supervised trials. See the current [decision](#decision-for-the-remaining-m1-work) above.

1. **First settings record on target.** The [core replacement planner](../../../mountweazle/crates/core/src/persistence.rs)
   distinguishes no generation from a stale generation. It checks that
   both slots are erased before accepting a first record. The private
   [detached adapter](../../../mountweazle/probes/usb-pma/split_store.rs)
   requires a current record for ordinary replacement. The
   [explicit first-install command](#provisioning-in-emulation)
   and [spare-slot recovery](#interrupted-first-installation) are confined
   to the emulator. A target still needs a trusted producer and a verified
   recovery plan. Keep a torn record,
   conflicting generations and unknown contents distinct from a blank
   device. Never infer permission to erase from failed recovery.
2. **Physical ownership.** The supervised SRAM fixture supplies synthetic pages,
   clock samples and a trusted grant. Bind the one intended page to
   independently read geometry and controller state. The detached commands
   currently select settings or one of two synthetic journal events.
   Foreground retained crash archival has separate coverage. Verify its
   real path to a safe write window before crediting it as durable.
3. **Recovery and timing.** Follow the [controller review](M1_FLASH_HEADROOM.md#controller-and-recovery-review)
   and [recovery gate](M1_FLASH_HEADROOM.md#recovery-gate-before-any-physical-experiment).
   Verify the actual SRAM call graph, stack and exception paths, clock,
   watchdog ownership, reset flags, quiescent USB, DMA and drive outputs.
   Check the pre-trial image and independently recoverable backups. The
   shared protection group spans application and store pages. The separate reset
   lead allowed [stock identification under reset](#direct-stock-reset-trial).
   The later [SRAM trial](../STATUS.md#consolidated-sram-evidence--2026-12-29-utc)
   caught the stock reset vector after an intentional stall. This does
   not establish recovery after a damaged boot path.
   A stock bootloader entry
   rehearsal does not prove restoration after damage to the boot path.
   Stop on a mismatch or an unknown controller state.

### First-installation evidence

The local [detached ARM test](../../../mountweazle/probes/journal-sram/emulate_maintenance.py)
uses the linked firmware from the reviewed revision. In the repository
root with the CI emulator dependencies installed, run

```sh
export MW_STACK_REPORT="$(mktemp -d)"
python3 -Bu mountweazle/probes/journal-sram/probe_window.py --emulate
```

Hold both rings, staging and receipts fixed and use the same valid schema 2
candidate on four fresh CPUs per build. The table compares initial slot
contents and expected outcomes. Generation zero is the caller's attempted
empty-store value, not a valid committed generation.

| Slot pair | Expected generation supplied | Expected result |
|---|---:|---|
| Both erased | 0 | Reject |
| Complete body without a commit marker, second erased | 0 | Reject |
| Different valid payloads at generation 1 | 1 | Reject |
| Committed generation 1, second erased | 1 | Commit generation 2 to the second slot |

Every rejection must return before watchdog arming or controller unlock
with no erase, program or reset request. Compare all 55 pages. On success,
compare the complete replacement page including CRC and marker and every
byte outside it. This verifies the boundary of the existing replacement
operation. It does not implement provisioning or assume that a stock
board has an erased store.

**Observed on 2026-12-24 UTC.** Codex ran this offline on Ubuntu 26.04.1
LTS with Python 3.14.4, Unicorn 2.1.4, Rust 1.100.1 and Arm GCC 14.2.1.
Production and debug matched all four rows. Each rejection left the
controller locked and all 55 simulated pages unchanged. The positive
control wrote only the inactive slot. Look for `Settings entry` once
per build in the emulator output. The extra cases are local additions
to the reviewed revision. No target operation took place.

### Provisioning in emulation

2026-12-24 UTC · #28, #11 · T-CFG-01, T-CFG-02, T-SEC-01 · ADR-012.
Local follow-up to `8e43e161c8dc31627b2d02d8891d95554af32d7c`.
The preceding four replacement controls remain in the suite.
Run the same [offline replay](#first-installation-evidence).
No USB, INI or production startup entry can request this operation.

* In the [detached boot fixture](../../../mountweazle/probes/journal-sram/busy.c),
  private command 5 needs a matching one-use boot offer and the exact
  grant `0x2f` (quiet state, settings owner and first-install permission).
  The grant is consumed before planning. The controller checks command,
  grant and slot zero again before sharing the settings write path.
* In the [Rust owner](../../../mountweazle/probes/usb-pma/split_store.rs),
  zero means no prior generation only for this command. Require all
  4,096 bytes of both settings slots to be erased. The common writer
  independently validates the entire candidate and the absent generation
  before selecting slot zero and generation 1. Other store regions
  need not be blank and must remain byte-identical.
* A valid schema 2 candidate selects UFI in this test to distinguish
  it from the SCSI baseline. The new CPU must recover generation 1,
  the candidate checksum and the expected attachment. This does not
  change the default USB subclass or qualify UFI on Windows.

| Additional detached trials per build | Count | Pass condition |
|---|---:|---|
| Incorrect authorization, mismatched offer, malformed candidate, nonzero predecessor, redirected slot or expired deadline | 9 | Refuse before arming the watchdog or unlocking |
| Occupied first or second slot, conflicting pair or one programmed byte at either extreme | 5 | Preserve the complete store |
| Successful first installation | 1 | Exact page and marker, no changes elsewhere, reset and fresh activation |
| Retained boot at six transaction boundaries | 6 | Consume stale input without replay, even with an intact old grant |
| New permission after partial programming or commit | 2 | Refuse both without erasing evidence |

**Observed in emulation.** Production and debug each passed these 23
cases and the preceding 113 detached cases. A fresh CPU selected the
expected generation 1 checksum and UFI attachment. All 18 ARM profiles
passed. The private store builds grew by 192 bytes to 92,304 production
and 93,912 debug bytes of 131,072. Lower SRAM was unchanged at 24,056
and 24,184 bytes. Maintenance stack peaked at 1,264 of 4,096 bytes,
up eight. The longest startup in the suite measured 1,334,298 of
1,600,000 Thumb instructions. These are emulator counts only.

The first run caught an outdated boolean return from the final ordinary
replacement control. The harness now supplies the expected generation
and payload independently for every restart. A complete rerun passed,
as did 545 host checks, 271 AddressSanitizer tests and both coverage
gates (99.68% lines and 94.14% branches in the core).

An interruption before programming can leave both slots erased. A
subsequent attempt still needs a new trusted offer and grant. A partially
programmed first record cannot be repaired with this command. Preserve
the evidence for an independent recovery decision. An already committed
record can only be changed by a separately authorized replacement.
The replay models interruption between operations, not a physical
brownout. The [physical write hold](M1_FLASH_HEADROOM.md#controller-and-recovery-review)
remains in force.

### Interrupted first installation

Run the [same offline replay](#first-installation-evidence). The
[ARM harness](../../../mountweazle/probes/journal-sram/emulate_maintenance.py)
boots a fresh CPU with the bytes captured after the first halfword of
installation. There is no committed configuration. Verify CDC-only
recovery across USB resets, with both storage interfaces unavailable
and every byte of the simulated store preserved.

A trusted caller must supply the complete intended settings again.
The first two bytes can match many settings records. They cannot identify
the original settings or authorize a write. The emulator supplies a fresh
command 6 offer and the exact one-use grant `0x4f` with no predecessor.
Neither ordinary replacement nor first installation can reuse this grant.

The [writer](../../../mountweazle/crates/core/src/settings_writer.rs)
prepares generation 1 in existing scratch space. Slot zero must match
that image through the last programmed halfword, including any internal
erased bytes. The commit marker must remain erased and the entire second
slot must be blank. The detached controller independently checks the
destination. Only slot one can be erased, programmed and verified.
The original page remains available for inspection.

| Additional detached trials per build | Count | Pass condition |
|---|---:|---|
| Wrong grants in both directions, wrong offer, invalid settings, nonzero predecessor, redirected destination or deadline | 10 | Reject without a write |
| Blank source, committed source, different body, damaged marker, stray data or occupied spare | 6 | Preserve the entire store |
| First halfword or complete body without marker | 2 | Commit the expected record in slot one and preserve all other bytes |
| Second interruption at each of six handoff points | 6 | Never replay retained requests, including an intact grant |
| Fresh recovery attempt after the spare was partially or fully programmed | 2 | Refuse to overwrite either page |

When both slots are incomplete, leave them intact and expose only
the recovery console. When the second marker is complete, normal boot
must select generation 1 with the expected checksum and UFI attachment.
A physical power loss during an individual operation remains unqualified.

**Emulator measurements.** Production and debug each passed 26 new
detached cases in addition to the previous 136. Both builds passed
the fresh-boot checks for one and two incomplete slots and for the
committed spare. Private store images grew by 344 bytes each to
92,648 and 94,256 bytes of 131,072. Lower SRAM stayed at 24,056 and
24,184 bytes respectively. Maintenance stack remained at 1,264 of
4,096 bytes. Longest measured startup was 1,334,307 of 1,600,000
Thumb instructions, up nine.

The [host test](../../../mountweazle/crates/core/tests/settings.rs)
checks all 1,023 halfword boundaries before the marker, malformed
slot lengths, invalid input, partial markers and writer reservation.
An initial assertion expected oversized input to reach the record
writer. The settings validator already rejects it earlier. The corrected
suite passed 547 host checks, 272 sanitizer tests and the core coverage
gates (99.69% lines and 94.18% branches).

### Read-only evidence for two unfinished slots

**Scope.** This private ARM emulator operation preserves both settings
pages without choosing a winner or authorizing a repair. Two nonblank
bodies with erased markers may contain unrelated data. They do not
establish a particular interruption history. Keep raw bytes private.
There is no USB command, public diagnostic file or target flash access.

The [store entry](../../../mountweazle/probes/usb-pma/split_store.rs)
runs between turns under the existing exclusive owner. It clears the
fixed output on refusal. It requires no active generation, no quarantine,
an unreserved settings writer and two idle journal services. The controller
returns no page while an operation is pending. Both pages must be full
length and nonblank with both bytes of each marker still erased.

**Reproduce from the repository root** with the CI emulator environment.
The optional output directory must already exist. Use a fresh directory
for each run. An existing evidence file causes a refusal to overwrite.

```sh
export MW_EVIDENCE_DIR="$(mktemp -d)"
probe=mountweazle/probes/journal-sram
python3 -B "$probe/test_settings_evidence.py"
python3 -Bu "$probe/probe_window.py" --emulate
cmp "$MW_EVIDENCE_DIR/prod-interrupted.mwte" "$MW_EVIDENCE_DIR/debug-interrupted.mwte"
python3 -B "$probe/settings_evidence.py" "$MW_EVIDENCE_DIR/prod-interrupted.mwte"
```

The [reader](../../../mountweazle/probes/journal-sram/settings_evidence.py)
prints each slot number, length and SHA-256 digest. The 4,108-byte
container has little-endian fields and never enters the backup importer.

| Offset | Bytes | Field |
|---:|---:|---|
| 0 | 4 | ASCII `MWTE` |
| 4 | 2 | Format version 1 |
| 6 | 2 | Page size 2,048 |
| 8 | 2,048 | Slot zero including padding and marker |
| 2,056 | 2,048 | Slot one including padding and marker |
| 4,104 | 4 | CRC-32 over all preceding bytes |

CRC detects accidental damage. It cannot authenticate the source.
The synthetic records captured at the first programmed halfword share
the same prefix. A separate pair with distinct contents checks slot
order and full-length copying. A write hook rejects even same-value
writes to the store during recovery boots. The harness checks both
mailbox boundaries, every returned byte and the full store after resets.
Refusal controls include blank pages, either single page, a partly
programmed marker, a committed generation and watchdog quarantine.

**Regression.** The first replay succeeded before reset but refused
after reset. The diagnostic status includes queued events. Checking the
actual journal writers allows a read with queued events and leaves the
queue untouched. Maintenance and settings write admission are unchanged.

**Measured in ARM emulation for [#68](https://github.com/Jaegermeiste/mountweazle-firmware/issues/68).**
All 18 profiles passed. Both builds produced identical files. Each
accepted the captured pair and the distinct pair, before and after
USB resets. All refusal controls preserved the store and cleared the
output. Four reader tests covered exact framing, both markers,
corruption, no overwrite and digest-only output.

Compared with `8696a22`, private store images grew 404 bytes each to
93,052 production and 94,660 debug bytes of 131,072. Lower SRAM remained
24,056 and 24,184 bytes. The emulator supplies the existing 6,144-byte
mailbox outside the target SRAM budget. A physical port would need its
own reviewed buffer and access design. The export peaked at 116 bytes
of stack and 46,577 Thumb instructions on these inputs. No previous
stack peak changed. These measurements do not qualify physical timing.

### Controller ownership and recovery review

2026-12-24 UTC · [#67 journal](https://github.com/Jaegermeiste/mountweazle-firmware/issues/67)
and [#68 settings](https://github.com/Jaegermeiste/mountweazle-firmware/issues/68)
· [a942fa1](https://github.com/Jaegermeiste/mountweazle-firmware/commit/a942fa155893c7fb66d987c96b8f584f9366e704)
· GW V4.1, AT32F403ACCT7 · **Physical writes remain blocked.**

**Measured offline.** Rechecked the pinned Artery RM 2.06, DS 2.04,
ES0002 2.0.17, library 2.2.3, Arm DUI 0553B and V4.1 board package
against the [reference manifest](reference-manifest.json). Both saved
256 KiB images passed their private manifest, full comparison and
[stock 1.6 code check](check_stock_backups.py). All 55 proposed store
pages were erased in both historical images. A fresh read and an
independent recovery path remain necessary. Neither image captures option
bytes or demonstrates restoration.

**Ownership.** The [Rust planner](../../../mountweazle/probes/usb-pma/split_store.rs)
and [C issuer](../../../mountweazle/probes/journal-sram/busy.c) use a
relocated synthetic controller. Only the emulator supplies the boot offer.
The C entry checks the command, grant and region, then binds one index.
The writer must present that exact page before unlock. The settings
writer independently selects the inactive slot. First installation and
spare recovery have separate permissions and fixed destinations. For both
journals, review the ring scan and selected page against the prior
generation. Never authorize a region alone.

**[Bug #72](https://github.com/Jaegermeiste/mountweazle-firmware/issues/72).**
At `d491a61` the detached claim checked both DMA clock gates and the USB
clock. The per-operation check repeated protection and reset checks but
omitted those gates. A change after claim could pass the first unlock check.
This simulated fault does not establish that a real clock changes
spontaneously or explain any previous PC restart.

| Focused Thumb replay, per build | Cases | Published code | Temporary comparison |
|---|---:|---|---|
| Redirect destination at admission to the other settings slot or next page in the same ring | 3 | Watchdog, no key | Same |
| Remove erase permission after admission | 3 | Watchdog, no key | Same |
| Enable USB, DMA1 or DMA2 after admission for settings, critical or routine | 9 | First key attempted | Watchdog, no key |
| Software reset plus pin or power flag, or no reset cause | 3 | Refuse before watchdog | Same |

Reproduction method for this independent review. Use the private
[maintenance harness](../../../mountweazle/probes/journal-sram/emulate_maintenance.py)
with stock base `e6396e9`. For commands 2, 3 and 4, change R2 at
`mw_maintenance_begin` to 0, 9 and 13 respectively, leaving the
writer's intended page unchanged. In separate runs at the first
`mw_maintenance_issue`, clear EPPS or set APB1 bit 23, AHB bit 0 or
AHB bit 1. Stop at the first simulated key access or watchdog expiry.
Check zero launches and identical synthetic store bytes. For the reset
controls, use command 2 with CRM bits 28+26, 28+27 or none.

Both production and debug gave the results above. The temporary build
repeated the three clock checks at the start of each issue. It added 20
load bytes and 64 lower SRAM bytes per private link. The comparison was
limited to the focused cases.

### Per-operation ownership regression

The integrated probe shares one inline predicate between planning, claim
and the last check before writing the unlock keys. Each erase and each
nonblank halfword requires new volatile reads. A conflict leaves the bank
locked and waits for the already running independent watchdog. The page,
reset history, protection and programming order checks remain in place.

Run `python3 -Bu mountweazle/probes/journal-sram/probe_window.py --emulate`
in the ARM emulator environment. The maintenance harness sets one clock
bit at entry to the selected operation. Each trial starts with a fresh CPU.

| Dimension | Cases |
|---|---|
| Transaction | Replace settings, install first settings, recover interrupted installation, append critical journal, append routine journal |
| Conflicting clock | USB, DMA1, DMA2 |
| Injection point | Before erase, before first program, before second program |
| Build | Production, debug |

The oracle snapshots the entire synthetic store at injection. Two key
writes, one launch and one watchdog refresh must already have occurred
for each completed operation. None may follow the injection. The bank must
remain locked, the watchdog must expire without a requested reset and the
snapshot must match byte for byte. A completed erase or partial program
remains visible. Recovery is a separate boot decision.

2026-12-24 UTC · Local replay on base `d491a61`. Both builds passed
45 of 45 injections each. A separate negative control ran the same
assertions with the original C issuer and rejected all 90 cases.
The full replay produced all 18 stack reports. Each private store link
grew by 20 load bytes and 64 static SRAM bytes. The production link
used 93,072 of 131,072 load bytes and 24,120 of 32,768 static SRAM bytes.

| Maintenance maximum | Production and debug | Budget |
|---|---:|---:|
| Thread stack | 1,264 bytes | 4,096 bytes |
| Startup | 1,334,307 instructions | 1,600,000 instructions |
| Single page scan | 30,967 instructions | 40,000 instructions |

The first out-of-line helper variant stopped at a Thumb conditional
branch in Unicorn's claim test. The inline version passed the same
test with both interrupt masks. No emulator checks were relaxed.
Instruction counts describe these traces only. Hardware timing remains open.

Keep an exclusive owner through reset. These reads cannot prevent a
change after the final sample or prove disabled clients or safe outputs.

**Remaining blockers.** RM §4.3.10 p. 72 gives power-on defaults of one
for both PORRSTF and NRSTF. The emulator starts with software reset alone.
A physical handoff must capture the original history, separate a new boot
from retained state and demonstrate the actual flags. Do not discard a
watchdog or mixed cause to make admission pass. RM §5.1 p. 78 groups
sectors 62 and above under one protection bit. That group includes part
of the application and the guard before store sector 73. Retain independent
geometry and destination checks. Prove the real clock, watchdog, IRQ and
exception paths, device revision, USB/DMA shutdown and drive inhibition.
Keep the stock option-programming branch unreachable. The
[controller review](M1_FLASH_HEADROOM.md#controller-and-recovery-review)
still governs erase sequencing, loss of access and restore decisions.

### Private maintenance request admission

2026-12-24 UTC · #67 and #68 · MW-SEC-01, MW-LOG-01/02, MW-CFG-01/02.
Emulator only, based on `ff8c534`. Physical writes remain blocked.

A matching command word alone could previously select settings from
the retained mailbox. The private startup fixture now fills a separate
plan in zero-initialized BSS before publishing the one-use command.
It supplies boot ID, store-relative page, new generation, expected
settings generation, length and candidate bytes. The issuer consumes
the command and grant under interrupt masking and saves the planned
page. Rust compares the request with the plan and prepares settings
from the approved copy. Journals take no external payload. The slot or
ring scan must independently agree on page and successor. The SRAM
issuer compares the destination again before claiming the controller,
including changes within a permitted region.

Run the ARM replay above. For each build the negative controls include
35 missing or mismatched plan fields across five commands, six settings
substitutions (same-length valid edit or oversized input), two journal
payloads and three in-region redirects at the C boundary. Each refusal
requires a locked bank, no watchdog start, no key or launch, no reset
request and unchanged synthetic storage. The stale retry supplies a
corrected plan as well as a rewritten grant to exercise the boot latch.

The reset matrix covers CRM bits 31 through 26 on the AT32F403ACCT7
(RM 2.06 §4.3.10 p. 72). For each command the normal control uses
software reset alone. The other 63 combinations must preserve the
original flags and refuse even a matching plan before timed planning.
Focused production and debug runs each refused 46 substitutions and
315 reset cases. These are simulated register states. They do not
establish actual reset behavior, independent reset access or power loss.

The private plan requires exclusive producer ownership through reset.
It cannot authenticate a faulty producer or prevent a producer from
reissuing an old request. A real producer must independently establish
identity, fresh authority and quiescence before publication. No USB
request, retained buffer or hardware startup path populates this plan.

The final full ARM replay included all 92 substitution and 630 reset
refusals, the corrected same-boot retry, 90 late clock injections and
retained recovery. All 18 stack reports matched the first run byte for byte.
The private store link grew by 212 load bytes and 2,136 static bytes
including alignment. No new stack page, allocator or USB buffer is used.

| Measured on the private link | Production | Debug | Limit |
|---|---:|---:|---:|
| Load bytes | 93,284 | 94,892 | 131,072 |
| Static bytes | 26,256 | 26,384 | 32,768 |
| Maintenance stack bytes | 1,256 | 1,256 | 4,096 |
| Startup instructions | 1,334,385 | 1,334,385 | 1,600,000 |
| Page scan instructions | 30,973 | 30,973 | 40,000 |

The maintenance peak still passes through settings validation. These
counts cannot establish hardware latencies or real interrupt headroom.

### Isolated bench and reset path

**Retired from the bench.** Both [EP-0243 trials](#stock-reset-compatibility-and-isolator-preflight)
failed to establish reliable debugger access. No further tests with
this hub are planned. Isolation was never verified.

The [52Pi EP-0243 manual](https://wiki.52pi.com/products/power-ups/usb-digital-isolation-hub-high-speed-ep-0243/)
(Description and Specifications, retrieved 2026-12-24, SHA-256
`c26f942f177864b8b6b73ab9010d69a3a18c693e8e97095d28c0e1a3b91f45a6`)
lists four downstream ports and full-speed USB support. Its 12 V,
2 A example calculates to 24 W despite the adjacent 48 W claim.
Treat the [ADuM3165](https://www.analog.com/en/products/ADUM3165.html)
as a component. The complete bench isolation, shield connections,
downstream ground sharing and behavior during sleep remain unverified.

The pinned V4.1 schematic (2023-03-24, sheet 1, J2/J3/J4 and JP1)
shows JP1 disconnects USB power from +5 V. J3 signal ground stays
connected to board ground. Shield and ground are distinct, with R3
and C8 between them. The Treedix DAP-Link V2 manual supplied by the
owner (English, p. 15, SHA-256
`f4382368ed39899b902b1f586b10f8f225f93ea4483d8929514560360dc9f083`)
labels pin 15 on the 20-pin header NRST. GW J2 pin 8 is RST.
The present SWD lead has no reset signal. Pin names alone do not
establish voltage, drive mode or connect-under-reset capability.
The stock trial below used a separate verified lead. Stock TXO–RXI entry
depends on a working bootloader and cannot recover every failure.

**Direct stock reset setup used for the trial**

```text
PC ── USB ── DAP-Link ── GND, SWCLK, SWDIO, NRST ── GW V4.1
                                                     │
                                             separate 5 V supply
```

GW USB and drives stayed disconnected. The direct path has no
galvanic isolation. The following checks apply to stock recovery.

1. With the bench disconnected and de-energized, check for alternate
   returns via chassis, mounting, shields, adapter returns, drive cables
   and other instruments. Check accessible low-voltage ground paths
   separately from shields. A continuity check may reveal a bypass but
   cannot certify isolation. Resolve unknown paths before powering up.
   Never lift protective earth or remove SWD ground during use.
2. Save work because earlier PC resets remain unexplained. Verify the
   standalone debugger identity and HID interface. Safely remove the
   probe and disconnect power to both boards before changing wiring.
3. Keep the drive cables disconnected, the red lead insulated and both
   USB 5V ENABLE and WRITE ENABLE open. Verify GW power before connecting
   debugger USB. Check the actual USB path, stock identity, fresh
   read-only baseline and stable probe access. Stop on an unexpected
   reset or uncertain identity.
4. Keep GW USB disconnected during any future detached maintenance.
   No USB port cycle proves a cold target restart. Account for probe
   power and possible backfeed before any power cycle. Prove independent
   reset assertion and release on stock before risking loss of debug
   access. Require separate authorization for every physical write.

### Independent recovery baseline

For the private pre-trial stock baseline, use
`python3 -B check_stock_backups.py --pristine ARCHIVE READ_A READ_B`.
Use the pinned stock 1.6 archive and two independently acquired full
CCT7 main-flash images. This stricter mode also requires all padding
and unused sectors to be erased. The ordinary comparator allows
retained bytes after a stock update. Never erase a difference to pass
this check. Preserve both readings and investigate.

On 2026-12-24 the seven historical manifest entries revalidated and
both archived reads passed the strict comparison, including the guard
and all 55 store pages. A host regression rejects matching files with
one unexpected programmed bit in each sector tested separately and at
four region boundaries. This verifies the saved recovery material only.
See the [direct stock trial](#direct-stock-reset-trial) for fresh reads
and the limits of attachment under reset. Neither a main-flash comparison nor stock bootloader
entry verifies option bytes or recovers a lost debug connection.

### Standalone Treedix reset output

2026-12-24 UTC · #67 and #68 · DAP-Link V2, HID firmware 0259.
The operator safely ejected the G: child then the debugger. Windows
confirmed the parent held for removal. The externally powered GW was
switched off and separated from the probe. The EP-0243 stayed unused.

The actual header is right-angled. With the connector facing the viewer,
notch up and the PCB below it, the measured pin is in the upper row,
third from the left. Do not transpose a top view of the solder pads
directly onto the mating face. With power removed the operator verified
continuity from the orange wire to the pin 15 leg (count 19, 17, 15
on the PCB), and no continuity to ground. Confirm the physical contact
on each unit before relying on the row orientation.

Only the probe was USB powered. The meter used the four-wire SWD
harness ground. The private helper checked a single HID interface,
product, firmware and report lengths. It selected SWD mode, then used
[Arm DAP_SWJ_Pins](https://arm-software.github.io/CMSIS-DAP/latest/group__DAP__SWJ__Pins.html)
with only nRESET selected (bit 7). The pin samples were high, low,
high. The measured unloaded levels were 3.285 V idle, 0.011 V during
the ten-second assertion and approximately 3.3 V after release. The
session closed normally. No target transactions were issued.

**Standalone load check.** The two outer terminals of a potentiometer
measured approximately 10 kΩ independent of shaft position. The wiper
remained free. The meter measured pin 15 relative to SWD ground.

| Condition | NRST | Windows or probe observation |
|---|---:|---|
| Load to ground present at USB startup | 1.643 V | MAINTENANCE storage only, no CMSIS-DAP interface |
| Restart with load open | 3.285 V | DAPLINK and CMSIS-DAP returned |
| Load connected after normal enumeration | ~1.64 V | Normal debugger available |
| SWD selected, release requested for 15 seconds with load | ~1.64 V throughout | nRESET sampled high, no assertion requested |
| Load reopened after disconnect in software | ~3.285 V | Voltage recovered |

The equivalent source resistance calculated as
`R_load × (V_open / V_loaded − 1)` is about 10 kΩ. This is consistent
with a weak pull-up during release. A digital high alone cannot establish
voltage. The DC test cannot identify the output circuit or rule out a
brief transient. Starting under load may have selected maintenance mode,
consistent with [Arm's description of reset during USB startup](https://github.com/ARMmbed/DAPLink/blob/main/docs/TROUBLESHOOTING.md).
One observation does not establish a switching threshold. Keep the test
load off at startup. No firmware update or GW connection was attempted.

The following sections cover the subsequent target review and trial.

### Stock reset compatibility and isolator preflight

2026-12-24 UTC · #67 and #68 · No physical programming.

The pinned V4.1 schematic (sheet 1) connects J2.8 to U2.7 NRST
with C4 (100 nF) to ground. The [AT32F403A datasheet](https://www.arterychip.com/download/DS/DS_AT32F403A_V2.04_EN.pdf#page=58)
§5.3.12 gives an internal 30–50 kΩ pull-up, low up to 0.8 V and
high from 2 V. The standalone levels above meet those thresholds.
With the estimated probe pull-up in parallel, the nominal release
time constant is 0.75–0.83 ms. The target adds at most about 0.11 mA
of steady load at 3.3 V during assertion. These calculations assume
both boards powered with common ground. They do not cover capacitor
discharge transients, backfeed, the actual waveform or startup order.
Remove the test load before use. Keep the red supply lead insulated.

The owner verified the original 12 V, 2 A adapter and polarity.
No other known conductive path or sustained upstream-to-downstream
shell continuity was found. Signal grounds were inaccessible.
Electrical isolation remains unverified.

Windows found one new four-port EP-0243 hub (1A86:8091) at USB 9.2.
The parent hub on USB 9 reported self power. Windows reported the new
hub as bus powered, matching its configuration descriptor (attributes
0xA0, bMaxPower 0x32, 100 mA). The Treedix on downstream ports 4 and 1
reported 0x80 and 0xFA (500 mA), with configuration zero, Code 10
and status 0xC000009A at the composite parent. No HID or disk appeared.
The [USB-IF power table](https://usb.org/sites/default/files/USB20_32_BC12_Drop_Droop_1_4_1.pdf#page=6)
distinguishes 100 mA bus-powered and 500 mA self-powered USB 2.0
hub ports. A configuration budget conflict is plausible. Descriptor
values do not measure actual current or establish the exact failure.
Both configurations in `src/usb/config.c` also advertise 500 mA.

The second topology placed the EP-0243 on 9.1 and a powered
05E3:0610 hub on 9.1.1. The spare reported self power (0xE0 and
a clear bus-powered flag). On its ports 1 and 2 the debugger stalled
at [DeviceEnumerating](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/usbioctl/ne-usbioctl-_usb_connection_status)
without a device ID or a debug interface. This earlier failure does
not confirm the power hypothesis. Neither path qualified. Do not rely
on the adapter label or the presence of LEDs to establish connectivity.

With both extra hubs removed, the original PC connection also stalled
before identification. The owner reported the target unpowered with SWD
attached and promptly disconnected debugger USB. The same stall persisted
with all target leads removed, including on a second PC path and with
a second data cable there. The target is unnecessary to reproduce this
symptom. Its cause and any relationship to previous PC resets are unknown.
No target transaction took place during these attempts.

### Direct stock reset trial

2026-12-24 UTC · #67 and #68 · One physical reset on stock 1.6.

The owner reported immediate standalone enumeration on another PC.
After a Windows restart the original PC took longer to show DAPLINK
on G: but all four interfaces and the firmware 0259 HID query passed.
The pre-existing root port 7 failure remained. Both usbipd and
VBoxUSBMon were running. The cause of the delays remains open.

The operator removed probe USB and connected GND, SWCLK, SWDIO and
the verified orange pin 15 to J2 RESET with both boards off. The red
supply lead stayed insulated. GW external power came on first, then
probe USB on the original PC path. GW USB and physical drives stayed
disconnected. This direct debugger path has no galvanic isolation.

| Observation | Result |
|---|---|
| Initial stock read | All 256 KiB matched both independently archived images and the pinned digest. |
| Ordinary SWD control | DHCSR bit 25 cleared after the initial read and stayed clear across a fresh connection. |
| Single hardware pulse | Probe sampled high, low and high. After 50 ms low, SWD synchronization at 100 kHz and reads of DPIDR 0x2BA01477 and MEM-AP IDR 0x24770011 succeeded before release. |
| First reconnect | DPIDR responded but DP SELECT returned FAULT. CTRL/STAT read 0x60. Clearing only STICKYERR via DP ABORT.STKERRCLR (0x04) gave 0x40. The origin of the fault is unknown. |
| Recovery | DHCSR read 0x03010000 then 0x01010000. The new reset indication cleared on read. VTOR returned to 0x08004000 and SysTick advanced. |
| Final checks | Full image matched both backups again. FLASH_USD stayed 0x03FFFFFC and EOPB0 stayed 0x01FE. Another independent connection returned 0x01010000 twice with SysTick advancing. |

Capture the failure before clearing a known sticky error. Stop on an
unexpected status or a repeated fault. No further reset was needed.
See [Armv7-M C1.6.2](https://web.eecs.umich.edu/~prabal/teaching/eecs373-f10/readings/ARMv7-M_ARM.pdf#page=564)
for DHCSR and [pyOCD's debug port implementation](https://github.com/pyocd/pyOCD/blob/main/pyocd/coresight/dap.py)
for STKERRCLR. The probe session closed without a halt or target
memory write. The trial proves identification under reset on stock.
It leaves halt before startup, recovery from a faulty application,
and repeatability of the first reconnect open.

### Offline SWD reconnect policy

2026-12-27 UTC · #67 and #68 · Based on the direct stock trial.
Run `python3 -B test_swd_recovery.py -v` in this directory. The
[policy](swd_recovery.py) has no device discovery or USB backend.
Give one fresh `Reconnect` to each independently authorized attempt.
The caller must check probe identity, establish SWD and supply one
bounded [DAP_Transfer](https://arm-software.github.io/CMSIS-DAP/latest/group__DAP__Transfer.html)
per callback. Use `select_hid` for raw 65-byte Windows reports. It
checks length, report ID and command echo before decoding the reply.
Use `select` only with an already checked payload. Keep the trace
on failure. Do not retry a transport timeout.

1. Require DPIDR 0x2BA01477. Select bank zero and read CTRL/STAT.
   An ordinary success requires 0x40 and performs no clear.
   Only [independent recovery from a stopped session](#live-stop-before-release)
   can inherit two consecutive 0xF0000040 readings after successful
   selection. No flag clear or SELECT retry applies in that case.
2. Only on the first connection after a known reset, allow a SELECT
   response of zero transfers and FAULT (00 04). Require status 0x60
   before writing only STKERRCLR to DP ABORT. Verify 0x40, retry SELECT
   once and verify 0x40 again. Any other result stops the attempt.
3. Never replay an access-port or memory transaction. Independently
   check target identity, vector, ticking clock and full image. For the
   deliberate pulse comparison, `verify_reset` expects the reset bit only
   on the first post-pulse DHCSR read, with no halt or lockup across
   all three pairs. An intervening DHCSR read would consume evidence.

Four clean connections, three DHCSR pairs and one reconstructed fault
sequence passed offline. The fault replay combines register readings
from separate sessions with the observed FAULT and synthetic success
framing. The tests also change each bit of each of the three recovery
status words and inject failed transfers at every step. The private
stock reader adapter passed four simulated Windows HID exchanges
(clean, recovered, unapproved clear refused, repeated fault refused).
Single-session hardware recovery and the cause of the original fault
remain open.

### Offline comparison for one completed operation

Run `python3 -B check_store_readback.py --help` from this directory.
Keep the raw images, payload and printed digests private. Supply two
independent 256 KiB reads before and two after the operation, each in a
separate file. Take the operation, store-relative page, generation and
exact payload from the prior plan. Never derive these from the result.
For a refusal use `unchanged` with only the two pairs of reads. Matching
images establish final byte equality. They cannot rule out a transient
unlock or an erase followed by a rewrite.

The checker reconstructs the destination from the prior records, builds
the expected page including padding, CRC and commit marker, and requires
every other byte to match. It covers first installation, recovery of a
matching interrupted first installation, replacement and the two specific
single-event journal fixtures in `split_store.rs`. A mismatch means stop
and investigate. A match cannot establish board identity, INI validity,
timing, reset recovery or permission to write.

Focused production and debug ARM replays at `88457ba` supplied ten store
image pairs across the five operations. The 73 pages before the store
used a synthetic pattern. All ten comparisons passed. Flipping one byte
in each of 128 pages separately for every pair gave 1,280 rejections.
These checks used no physical flash.

The [prior-image model](store_plan.py) also accepts `critical-batch`,
`routine-batch` and `crash`. Supply the expected `--boot-id` for batches
and for any single event outside the original boot 2 fixture. Batches
must use the expected pool, strictly increasing sequence numbers and
nondecreasing uptime. Gaps can reflect other consumers of the event
counter. For a crash, supply the 196-byte retained report without the
separate RAM checksum. Only the critical pool can receive this record.
The offline checker grants no permission to issue these operations.

The detached ARM replay checks the destination against the prior store
and the complete result against the planned page. The foreground replay
checks the observed event rows against the injected kinds, boot and
minute schedule. It checks sequence ordering rather than predicting
every USB event. The crash replay starts with the retained mailbox and
covers interrupted erasure, partial programming and lost acknowledgement.
The full-image tests change one byte in each page of two synthetic
images in turn. All 256 altered results were refused.

2026-12-27 UTC · #67 and #68 · Production and debug ARM emulation
each matched 27 prior scans and committed pages across all five
detached commands. Each passed both foreground ring loads and seven
normal plus seven quarantined archive boots. All 18 stack reports
matched the previous baseline byte for byte. These comparisons do
not measure physical erase times or establish a safe target write path.

### Shared journal and settings rehearsal

2026-12-30 UTC · #67 and #68 · MW-LOG-01/02, MW-CFG-01/02 · base `d486a7e`.

The [detached replay](../../../mountweazle/probes/journal-sram/emulate_maintenance.py)
and [foreground restart](../../../mountweazle/probes/journal-sram/emulate_split.py)
now carry one synthetic 55-page store from blank media through rollback.
Each detached command has its own explicit page, generation and boot ID.
The independent prior-image model checks the plan before the offer.
Every restart constructs fresh CPU state and RAM, retaining only the
specified inputs. The UFI selection exercises configuration recovery
in the emulator. It does not change the default subclass on Windows.

| Step | Expected change, store-relative | Check |
|---|---|---|
| 1 | Settings 0, generation 1 | Install SCSI and boot with its exact checksum. |
| 2–4 | Critical 8, settings 1, routine 12 | Append the first event to each ring around the UFI edit. Recover UFI at generation 2. |
| 5 | Critical 9, generation 2 | Archive the retained report. Reject competing settings work while busy. Verify the committed copy before retiring RAM. Pass actual foreground readback to the next command. |
| 6 | Settings 0, generation 3 body only | Suppress the commit marker. The watchdog path retains UFI at generation 2. |
| 7 | None | A fresh request with watchdog history must leave the controller locked and all bytes unchanged. |
| 8–10 | Settings 0, critical 10, routine 13 | On a clean simulated boot restore SCSI at generation 3. Append to both rings without overwriting the archive, then verify the restored settings on restart. |

A separate local comparison used the existing full-image checker with
each simulated store and a fixed stock prefix. Production and debug
matched at all ten steps. Eight commits matched the planned page.
The incomplete marker and refusal matched their exact expected images.
Flipping one unrelated byte in each of four locations per commit
produced 32 refusals. The prefix is a fixture. These comparisons
do not establish the physical flash address reached by a controller.

From the repository root, use the CI emulator environment and run
`python3 -Bu mountweazle/probes/journal-sram/probe_window.py --emulate --arm-build prod`
and repeat with `--arm-build debug`. Use separate temporary directories
for `MW_STACK_REPORT` and `MW_IRQ_REPORT`. Both builds passed 42 checks
against the prior store, 10 cold and 10 watchdog settings boots, and
seven normal plus seven quarantined archive boots. All 18 stack reports
and 18 interrupt reports matched the #94 baseline byte for byte.
This scenario adds no firmware code. Hardware acceptance still needs a qualified detached
issuer and a physical cold restart after separately authorized writes.
A retained report injected in emulation cannot substitute for cold
readback of the archived record.

### Read-only stock preflight for both stores

2026-12-30 UTC · #67 and #68 · V4.1 AT32F403ACCT7, stock 1.6.
The owner confirmed external power and direct Treedix SWD with GW USB
and physical drives disconnected. Two independent 100 kHz SWD sessions
read 256 KiB each. A used ascending 1 KiB windows and block transfers
of up to 15 words. B reversed the window order and used individual
reads grouped in transfers of up to 13 words. Both matched both archived
images byte for byte. The recovery archive and backups also passed
the private manifest and pristine stock comparison. Sector 72 (guard)
and sectors 73–127 (all 55 proposed storage pages) were erased.

| Observation | Result |
|---|---|
| Before and after each read | Bank 1 STS 0, CTRL 0x80, EPPS 0xffffffff, revision bits 2. Idle and locked on all four samples. |
| Both sessions | USD 0x03fffffc, EOPB0 0x01fe, VTOR 0x08004000, advancing SysTick, debug pause register zero. |
| Stock startup | Clock configuration 0xa869e40a and reset flags 0x0c000000 in both sessions. Neither required a sticky-error clear. |

The access policy allowed debug-port setup and memory reads only.
Both sessions closed without halting or resetting the core, loading
SRAM, clearing reset flags or programming flash. Raw logs remain private.
The 31 offline recovery, interruption and readback tests passed.

**No write admission.** The controller lock and sector protection are
separate. EPPS bit 31 leaves the entire upper group unprotected,
including application sectors 62–71 and the guard. The prospective
issuer must independently restrict each operation to its exact page.
The observed stock clock and power-on history both fail the detached
issuer's required 144 MHz and software-reset-only checks. Preserve this
evidence. Do not clear flags to make a request pass. Recheck ownership,
history, controller state and destination at the time of a future trial.
See AT32F403A RM 2.06 §§4.3.10, 5.1 and 5.7 and the
[controller review](M1_FLASH_HEADROOM.md#controller-and-recovery-review).

### Maintenance startup and exact page binding

2026-12-30 UTC · #67 and #68 · MW-SEC-01, MW-LOG-01/02, MW-CFG-01/02.
Offline changes based on `d76cb47`. **Physical writes remain blocked.**

The [ARM harness](../../../mountweazle/probes/journal-sram/emulate_maintenance.py)
now supplies an independent, non-retained startup offer instead of writing
the private BSS plan or command. The [compiled gate](../../../mountweazle/probes/journal-sram/busy.c)
consumes the one attempt and clears the retained grant under interrupt
masking, even on refusal. It requires matching command and nonzero boot
identity, positive USB detach, DMA drain and Flux stop observations, a
bounded plan and a permitted destination. It copies at most one page of
candidate bytes into the existing private plan. Rust checks the retained
request against that copy and independently derives the successor and
destination from storage. A fresh boot without an offer cannot replay a
retained grant.

The bank selector is numeric evidence only. Range-check the index before
multiplication, then require the exact start of that 2,048-byte page
within the [approved layout](M1_FLASH_HEADROOM.md#admission-findings).
The issuer checks the synthetic pointer against the admitted page,
rechecks the selector, geometry, protection and ownership before and
after unlocking, and checks again before feeding the watchdog or asking
for reset. On loss of authority after unlock it locks the bank and waits
for the watchdog. The real controller remains unmapped.

Run both [offline ARM profiles](#reproduce-offline). Each profile checks

* 290 gate decisions across five commands, all 55 pages, one past the
  end, a wrapping index and the guard. Gate acceptance permits planning
  only. No decision in this matrix may start the watchdog or write a key.
* The observed stock clock and mixed power-on and pin reset flags,
  independently. Both must refuse. Preserve the cause for inspection.
* Four changes after the second key and before erase. Redirecting to
  the other settings slot, changing density, removing protection
  permission or losing ownership must relock with zero launches.
  Changing the copied page after erase must prevent the first program.

Unicorn crashed when a callback tried to change permissions on a live
read-only mapping. Only the two host mutations of the offer use writable
backing with a separate trap for guest stores. The remaining offers use
read-only mappings.

| Private store link | Image / 131,072 B | Lower SRAM / 32,768 B |
|---|---:|---:|
| Production | 93,516 B | 26,640 B |
| Debug | 95,124 B | 26,768 B |

Each link adds 252 image bytes and 192 lower SRAM bytes over the prior
rehearsal. The independent offer is emulator input outside these budgets.
All 18 stack and interrupt reports passed. Peak thread stack remained
2,108 of 4,096 bytes. In each profile, maximum startup cost rose from
161,932 to 163,159 Thumb instructions and the longest planning step
rose from 12,568 to 12,595. The limits remain 1,600,000 and 40,000
respectively. These are instruction counts in the replay.

Both full replays passed, including 42 independent storage plans per
build. The 290-case matrix was also run separately against each linked
image. Two USB timelines and six paired traces passed local validation.

A board implementation still needs a reviewed source of fresh authority,
measured quiescence, a qualified clock and reset transition, and a
separately reviewed physical issuer and recovery procedure. This test
does not authenticate the producer or qualify real flash timing.

### Detached board startup and bank 1 replay

2026-12-30 UTC · #67 and #68 · MW-SEC-01, MW-LOG-01/02, MW-CFG-01/02.
Base `6cf76ad`, pinned stock `e6396e9`, AT32F403ACCT7 on GW V4.1.
**Offline only. No hardware programming approval.**

The [private link](../../../mountweazle/probes/journal-sram/board_store.c)
uses the MCU's bank 1 addresses. It is built only for the full
[ARM replay](#reproduce-offline). The original synthetic link keeps
the physical controller unmapped. Neither stock startup nor a USB
command invokes the new entry. The emulator starts it with a valid
thread stack and stale SRAM contents. The startup routine masks
interrupts, consumes the retained grant, initializes DATA and BSS and
copies the SRAM execution window before requesting controller ownership.

The linked ROM permit is all zero and cannot authorize an operation.
Only the [offline harness](../../../mountweazle/probes/journal-sram/emulate_board_store.py)
substitutes an independent test permit with a fictional three-word
device ID. The retained request cannot supply the permit. A UID selects
a device. It does not authenticate the source or guarantee freshness.
Before any target attempt, review the one-use authority source, disconnected
drive and USB state, actual entry stack, reset path and recovery plan.
Never enable writes by installing a permanent valid permit.

* Require software reset alone, reset clock state, inactive peripheral
  gates, no enabled or pending external IRQs, matching device and density,
  approved revision and memory option, clean locked bank and watchdog
  availability. Preserve reset history. Neither observed stock condition
  (216 MHz and mixed reset flags) qualifies.
* Enable and settle supply monitoring, bound the crystal, PLL and clock
  switch waits and verify the 144 MHz profile. Keep HICK running. This
  models the V4.1 crystal and reset conditions. Silicon settling time
  and the actual transition from stock remain unqualified.
* Reuse the idle stream reservation exclusively. Keep the mailbox and
  consumed request in the first three pages at `0x20008000`, below the
  96 KiB boundary. The 55-page shadow spans `[0x20009800, 0x20025000)`.
  It is populated only after checking the extended SRAM option. Rust
  borrows this shadow and never a mutable reference to mapped flash.
* The SRAM issuer checks the exact page again after unlock. Follow
  the vendor and stock sector sequence of mode, address and start,
  program aligned halfwords and clear mode after busy ends. Relock,
  check terminal flags and verify bytes before updating the shadow.
  Compare all 55 pages again before requesting reset. The harness
  independently compares the expected record, sibling pages and every
  byte below the store. It traps bank reads and execution during busy.

Reference review used the pinned RM 2.06 §§4.3 and 5.2, DS 2.04,
ES0002, Artery library 2.2.3, Arm DUI 0553B and board package in the
[manifest](reference-manifest.json). See the
[controller review](M1_FLASH_HEADROOM.md#controller-and-recovery-review)
for protection granularity, ordering and timing limitations.

| Board replay | Image / 131,072 B | Lower SRAM / 32,768 B | Thread peak / 4,096 B |
|---|---:|---:|---:|
| Production | 99,896 B | 28,936 B | 1,256 B |
| Debug | 101,504 B | 29,064 B | 1,256 B |

Each build exercises installation, interrupted first-install recovery,
replacement and both journal pools. Thirty negative cases include
the 96 KiB-only map, missing permit, replayed token, wrong device,
clock stalls, low supply, protected sectors, redirection to the guard,
lost ownership after unlock, failed erase readback, program status
error and a changed sibling. The watchdog stop is an emulator
observation. It does not measure physical recovery latency.

Both images exceed the 96 KiB SRAM loader and the stream shadow would
overlap its code starting at `0x2000E000`. Raising the loader limit alone cannot qualify this
layout. Keep live trials blocked pending a separate deployment design,
independent review and explicit approval. Neither physical timing,
retained crash archival on the board nor persistence is signed off.

### Guarded maintenance loader in ARM emulation

2026-12-30 UTC · #67 under #27 and #68 under #28 · MW-SEC-01,
MW-LOG-01/02, MW-CFG-01/02, MW-TST-01. Base `b407b05`, stock
`e6396e9`, AT32F403ACCT7 on GW V4.1. **Offline only.** The experiment
uses the same controller references as the [board replay](#detached-board-startup-and-bank-1-replay).
The 29 pinned reference files passed local digest verification.

The [dedicated entry](../../../mountweazle/probes/journal-sram/maintenance_sram.c)
links the detached startup and Rust storage owner against an SRAM-only
page implementation. It omits stock startup, USB, the physical store copy,
controller unlock and erase/program sequences. The 55-page simulation
replaces the stream buffer while detached. The 32 KiB running-firmware
limit and the separate 96 KiB USB loader stay unchanged. Never overlay
this layout on a running stock session.

**Measured local layout.** Addresses are offsets from `0x20000000`,
with exclusive ends. The [linker](../../../mountweazle/probes/journal-sram/maintenance_sram.ld)
separates code and writable state on a Unicorn page boundary. Padding
to that boundary explains the increase from the 23,400 B feasibility link.

| Range | Bytes | Use |
|---|---:|---|
| 00000–00200 | 512 | Untouched prefix |
| 00200–06000 | 24,064 | Vectors, code, constants, padding and fictional permit |
| 06000–08C20 | 11,296 | 204 B initialized data, retained state, BSS and logger |
| 08C20–09000 | 992 | Margin before mailbox |
| 09000–0A800 | 6,144 | Request, consumed copy and unused tail |
| 0A800–26000 | 112,640 | 55 simulated 2 KiB pages |
| 26000–27000 | 4,096 | Inaccessible guard |
| 27000–28000 | 4,096 | Stack |
| 28000–30000 | 32,768 | Inaccessible gap |
| 30000–33820 | 14,368 | Shared buffers |
| 33820–38000 | 18,400 | Unused tail, writes forbidden |

**Trust boundary.** The [loader](../../../mountweazle/probes/journal-sram/emulate_sram_loader.py)
accepts a fresh emulated CPU with a 224 KiB SRAM mapping and no application
flash mapping. It checks ELF segments, vector targets, stack, data, logger
and buffer bounds. The digest binds the transfer to the separately built
template within this run. It is neither an external signature nor a live
allowlist. The template must contain an empty permit. Only the harness
supplies the independent fictional offer in that field before sealing.
The retained mailbox cannot provide that authority.

Every byte of SRAM, including untouched gaps, must match the planned
transfer before release. The loader checks PC, SP and interrupt masking.
The reset entry installs its own vector base. Controller registers are
read-only. The emulator limits execution to code and checks writes against
the state, token, request copy, independently selected page, stack and
buffer boundaries. The guard and access hooks are emulator protections.
A denial stops separately from an unexpected vector or watchdog wait.
Every operation starts with a fresh CPU. The harness carries only the
synthetic store forward and verifies all 112,640 bytes after each attempt.

**Measured in each local production and debug run.** Both links produced
the same 24,268 B transfer, with the first 35,872 B of SRAM occupied or
reserved before the mailbox gap. The observed thread peak was 1,264 of
4,096 B through settings validation, 8 B above the bank-address replay.
The 48 negative checks cover malformed transfers, stale state, corrupted
readback, permissions, invalid slots, unsafe writes and execution outside
code. Installation, replacement, interrupted first-install recovery and
both journal appends passed along with 26 refusal cases. No controller
keys or launches were observed. The separate board replay retains the
four physical-controller fault cases. Reproduce with both
[full ARM builds](#reproduce-offline). Each job logs the image digest,
case counts and stack chain.

**Still open.** This does not test real probe transfer, hardware handoff,
interrupt nesting, physical watchdog latency, flash timing, power loss or
persistence. The 96 KiB-only memory configuration is rejected before
transfer. An invalid option register is also tested independently on the
full emulated mapping. Review the authority source, reset and recovery
procedure and a separately bounded deployment plan before requesting any
bench action. No device loader or hardware authorization is added here.

### Physical SRAM transfer and stock recovery review

2026-12-30 UTC · #67 and #68 · MW-SEC-01, MW-LOG-01/02, MW-CFG-01/02,
MW-TST-01. Base `eb29c5d`, pinned source `e6396e9`, installed stock 1.6,
GW V4.1 AT32F403ACCT7 and direct Treedix CMSIS-DAP v1 HID. **Offline
implementation and packet-model evidence only. No target access in this
work package.** This is a second analysis of the linked image and reset
procedure. Independent human approval for a live run remains outstanding.

#### Review findings

* **Do not resume the previous PC.** The flash boot vector observed in
  the earlier reset catch uses MSP `0x20000630` and PC `0x080009D0`.
  The new template occupies `[0x20000200, 0x200060CC)`, which includes
  that stack and live stock state. A readback failure does not make
  returning to the interrupted instruction safe. Halt at the stock reset
  vector with DMA, peripheral and interrupt checks before copying. Catch a
  fresh reset and verify the boot PC and MSP again before releasing stock.
* **The emulator supplies authority and memory protection.** Neither
  transfers to the target. The emulator computes the digest of its own
  build and substitutes a fictional permit. The physical policy has a
  separate fixed digest and transfers the unmodified, empty permit only.
  The test never sets a core register to the SRAM entry. It leaves the
  reset history intact. In particular, an NRST pulse does not establish
  the software-only reset condition for maintenance.
* **Check inside each address window.** A simulated reset after the first
  packet exposed a gap in the initial once-per-KiB halt check. Each write
  packet now checks DHCSR and sets and verifies CSW and TAR. The reset
  injection stopped at 56 bytes. These transactions cannot make a
  physical reset and an in-flight packet atomic. Reset catch remains armed.
* **Limit recovery authority.** A complete readback mismatch still goes
  through the checked return to stock and remains a failed transfer. A
  lost halt, unexpected device, partial command, timeout or bad reset
  observation stops the session. An interrupted connection can leave the
  board halted or the reset line state uncertain. Never resume blindly.

#### Measured image and transaction

The production and debug images in the prior run had the same SHA-256.
The physical acceptance value is
`8db2465131bf52cc17f24b48eea34d57f212000e7e9d12942dfadad99d895b5c`.
An independent `arm-none-eabi-readelf -lW` and `arm-none-eabi-nm -SCn`
inspection identified RX at `0x20000200` (0x5A90 B), RW at
`0x20006000` (204 initialized bytes), BSS end `0x20008C20`, reset entry
`0x20000E60`, trap `0x20000B28` and the 2,096-byte permit at `0x20004A04`.
The first vector holds `0x20028000`. All 127 handler words are checked
including their Thumb bits. A relink needs fresh review if any byte changes.

| SWD write region | Bytes | Allowed content |
|---|---:|---|
| 0x20000200–0x200060CC | 24,268 | Pinned inert template |
| 0x20009000–0x2000A800 | 6,144 | Empty request area |
| 0x2000A800–0x20026000 | 112,640 | 55 erased synthetic pages |

Ranges exclude the end. Read the entire 224 KiB before and after. Require
the expected 143,052 bytes and unchanged remaining 86,324 bytes, including
the boot flag, stack, guard, logger and buffers. No stock firmware path,
permanent RAM reservation, USB endpoint, drive or flash layout is changed.

#### Operator and software boundaries

1. Before any separately authorized attempt, save work and verify the
   [isolated bench](#read-only-stock-preflight-for-both-stores), power,
   four leads including the tested orange NRST, red insulated, jumpers
   open, no physical drives or GW USB, and an exclusive direct probe.
   Avoid reconnecting a working setup. Confirm the private 12-byte target
   UID from independent evidence, exact Windows HID path and two distinct
   pristine backups against the pinned recovery archive. If the full UID
   is unavailable, obtain it in a separately authorized read-only session.
   Never enroll the target automatically during placement.
2. The [Windows binding](maintenance_windows.py) accepts those explicit
   inputs only. Use the repository's stock verification dependencies in
   64-bit Python. There is no autoselection, command-line actuation or
   UAC request. Each report uses a two-second wait. On timeout, cancel
   the pending I/O and drain completion before releasing its buffer, as
   required by [CancelIoEx](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-cancelioex).
   Driver cancellation latency is outside the ten-minute command budget.
3. The [session](maintenance_transfer.py) checks probe identity, DP and AP,
   silicon, UID, density, extended SRAM, controller status and protection,
   stock clock, tick, VTOR, debug state and every flash byte. Debug writes
   select PC/MSP for reading only, control halt/release and vector catch.
   No flash, option, peripheral clock or vector-table writes are issued.
   Pulse NRST with [SWJ Pins](https://arm-software.github.io/CMSIS-DAP/latest/group__DAP__SWJ__Pins.html).
   Require a new reset indication and verified halt. Split
   [TransferBlock](https://arm-software.github.io/CMSIS-DAP/latest/group__DAP__TransferBlock.html)
   at 1 KiB MEM-AP boundaries, at most 14 write or 15 read words per report.
4. After return through the second reset catch, compare all 256 KiB of
   flash before releasing stock and again after stock is running. Confirm
   no stale halt, reset or lockup, controller locked, advancing tick and
   debug cleanup. On uncertain state stop and preserve private evidence.
   The separate recovery-only entry requires a fresh connection, approval,
   verified target and stock evidence. It never repeats a placement. Use
   the [narrow reconnect rule](#offline-swd-reconnect-policy) only after a
   known reset. An unrecognized status or failed recovery requires operator
   review and potentially a controlled cold restart. No automatic power
   cycling, debugger retry or firmware restoration is provided.

#### Offline reproduction and limitations

Use the [ARM environment](#reproduce-offline). Add
`--arm-build prod --maintenance-output NEW_FILE` to the full `--emulate`
command to retain a private, empty template. Existing destinations,
debug builds and software CRC are refused. No output is retained by
default. Never export the emulator's substituted permit.

Run `python3 -B -m unittest test_maintenance_transfer test_maintenance_windows test_swd_recovery`
in this directory. CI uses synthetic vectors and an inert surrogate.
Local testing also passed the exact pinned bytes through a simulated
Win64 API and HID probe. Nominal placement required two pulses and one
stock release. An injected timeout stopped after 56 bytes. A separate
recovery restored modeled stock without another payload write. Other
checks include malformed reports, wrong UID, wrong vectors, altered
stock, active DMA, stale halt, missed second catch, corrupted SRAM
and a changed neighboring byte. All 29 pinned references verified.
See the [board controller review](#detached-board-startup-and-bank-1-replay)
and [Stock bench](STOCK_BENCH.md) for the earlier loader. The private
parked-core control recorded DHCSR `0x02030003` at reset catch and checked
PC and MSP before stock release. That control did not place this image.

The model cannot verify the Windows driver, real SWD timing, electrical
isolation, actual reset effects, SRAM retention or watchdog behavior.

#### Live inert placement and stock recovery

2026-12-30 UTC · #67 and #68 · MW-TST-01 · `c4222fb`. The owner
confirmed the externally powered GW V4.1, direct Treedix connection
and disconnected GW USB and drives. Approval covered a read-only
identity check and two controlled resets. The earlier review describes
the offline stage. No independent human code review is claimed.

* Decoded the single historical stock USB serial using the three word
  order in `src/usb/core.c`. Both block and individual word reads matched
  this 12-byte UID. The separate preflight verified controller state,
  clock, stock tick and all 256 KiB against both pristine backups.
* One Windows HID session took 325.33 seconds, including verification.
  The first NRST catch confirmed the stock PC and MSP. With the core
  halted, 143,052 bytes were placed as listed above. All 229,376 SRAM
  bytes matched, including 86,324 untouched bytes outside the spans.
* The second NRST catch verified the stock vectors again. All 256 KiB
  matched before release and again with stock running. The stock tick
  advanced, the bank was locked and the debugger closed cleanly.
  No retry, manual power cycle, elevation or cable change was needed.

The template stayed inert. There was no flash programming, option change
or intentional transfer interruption. Recovery after interrupted transfer
remains model evidence. Next review the startup handoff, clock and
fresh request authority before any execution trial. Physical persistence
and interruption testing still require separate approval.

### Maintenance startup and authority review

2026-12-30 UTC · #67 and #68 · MW-TST-01 · Local ARM replay on
`e42cb3b`. Reviewed the same AT32F403ACCT7 and pinned references as
the [board replay](#detached-board-startup-and-bank-1-replay). All 29
reference digests passed. This review used the existing production and
debug ELFs. No target access or firmware change.

**Decision.** Keep the live placement image inert. The boot stack
overlaps its contents. A second pin reset returns to stock and cannot
launch maintenance. Redirecting the PC alone would also inherit the
wrong stack. In the emulator a fresh CPU receives a masked thread entry,
MSP from the SRAM vector and the Thumb reset handler. The handler installs
VTOR and consumes the mailbox token before checking the reset state.
With a zero token it clears BSS and denies the request before sampling
the cause. The refusal path parks at a breakpoint and needs supervised
recovery. It cannot serve as an unattended exit.

| Check per profile | Result |
|---|---|
| Inert SRAM spans | Both plans matched the pinned physical policy byte for byte. Pin, pin plus power, and software reset each reached denial. |
| Six sticky reset flags | With a valid fictional offer, all 63 masks other than software alone reached denial. No reset flags were written. |
| Early refusals | Empty permit, missing boot ID, missing ownership bit, consumed token, UID mismatch and stock clock rejected. The only allowed peripheral or system write was VTOR. |
| Successful synthetic transactions | All five commands retained HICK, enabled the crystal, configured and enabled the PLL, enabled stepping, selected PLL and removed stepping. Watchdog start required the 144 MHz profile and correct VTOR. |
| Regression coverage | 51 loader refusals, 28 SRAM fault cases and 30 board-address fault cases passed. SRAM thread peak remained 1,264 B of 4,096 B. |

Reproduce with the [full replay](#offline-reproduction-and-limitations)
for each profile. The inert fixture zeros the entire three-page mailbox.
Other cases retain poison in unused RAM to catch missing initialization.
The harness observes register writes, so undoing a clock change or
clearing and restoring reset flags cannot satisfy the early checks.

**Next experiment.** Use a separate SRAM control with no store issuer,
grant or flash controller writes. Exercise the reset-clock to 144 MHz
transition and supply gate with bounded waits and a supervised return
through stock reset. Earlier 216 to 144 MHz measurements cover a
different starting state. Confirm stack, masked entry, vectors, reset
cause, peripheral state and full stock readback. Require a new image
review and operator authorization before any live execution.

**Authorization remains open.** A physical issuer must distinguish a fresh
owner-approved operation from retained bytes. Capture the original reset
history before any planned transition. Reject mixed causes and never
clear them just to pass admission. Bind one operation to the target,
fresh boot, quiet owners, command, exact page, generation and content.
Consume the opportunity before work and independently check the destination
again before unlocking. Neither a USB request, a matching UID nor the
emulator's substituted permit supplies this authority. A reset between
admission and completion must return to inspection without replay.

### Live reset clock to 144 MHz

2026-12-30 UTC · #67 and #68 · MW-TST-01 · `b8d849f`. One owner-approved
SRAM control and two NRST pulses on the externally powered GW V4.1
AT32F403ACCT7 with direct Treedix SWD. GW USB and drives stayed
disconnected. All 29 available reference digests matched. See the
[board review](#detached-board-startup-and-bank-1-replay) for RM 2.06
§§3.7 and 4.3, DS 2.04 tables 13 and 15 and the 8 MHz crystal profile.

The private control compiled the clock wait and startup functions
from `board_store.c` and the supply and clock gate from `busy.c` with
the project headers and Arm GCC 14.2.1 at `-Os`. No storage issuer,
permit, watchdog start or flash controller writes. The 1,212-byte
image at `0x2000E000` had SHA-256
`9a86bb284a74c564c2db081aa9d11e163cf5df59e6747d2f9b060153fa40ae59`.
The isolated Cortex-M4 replay passed nominal startup and 14 refusals,
including crystal, PLL and switch timeouts and an edge during the switch.
The packet model checked normal recovery and ten fault cases.

After the stock and UID checks, the first reset stopped at the stock
vectors. The host compared all 224 KiB of SRAM and checked the masked
entry at `0x2000E2A4` with MSP `0x20028000`. The control parked at
`0x2000E298` with a matching stack guard and image.

| Observation | At reset | After transition |
|---|---|---|
| Clock control | `0x0000A283` | `0x0303A283` |
| Clock configuration | `0x00000000` | `0xA845E40A` |
| MISC2 | `0x0D` | `0x0D` |
| Reset history | `0x1C000000` | `0x1C000000` |

Supply monitoring read `0xF0` with no low indication, pending warning
or clock failure. Four running 24-bit HCLK/8 SysTick reads gave
6,494,064, 15,783,100, 8,295,000 and 806,786. Summing the three
modulo differences gives 22,464,494 ticks. Host timestamps around the
first and last SWD reads bound the interval to 1.245004–1.251014 s.
This suggests 143.66–144.35 MHz assuming no missed wraps. It checks
the selected profile without establishing calibrated oscillator accuracy
or a voltage margin. Halted SysTick stayed at 259,715.

The second reset caught stock again. All 256 KiB matched both pristine
backups before release and after stock resumed. The stock tick advanced,
the bank was locked and the debugger session closed after 236.08 s
total. No manual intervention, elevation or retry was needed.

**Scope.** The clock-only control preserved mixed pin, power and software
reset flags. The maintenance owner must still reject that history. The
next offline step is to specify and replay the trusted handoff between
a recorded prior boot and a fresh authorized operation, including
interruptions. Never turn an old token or mixed history into permission.
Storage execution and flash writes remain separate decisions.

### One-use authorization across a supervised reset

2026-12-30 UTC · #67 under #27 and #68 under #28 · MW-SEC-01,
MW-LOG-01/02, MW-CFG-01/02 and MW-TST-01. Offline ARM replay based
on `2d31960`. Scope is the private supervisor and board entry. No
firmware was installed and no device was accessed. See the
[clock run](#live-reset-clock-to-144-mhz) and AT32F403A RM 2.06
§4.3.10 for the observed reset history and flag definitions.

**Trust boundary.** The [supervisor](../../../mountweazle/probes/journal-sram/emulate_authority.py)
owns the boot sequence and an independent prior observation in the
test process. Each scenario starts with a fictional device and a clean
software reset. The supervisor accepts one exact operation, page,
generation and candidate before creating the next CPU. It checks the
prior store with [the independent page model](store_plan.py). Journal
payloads are generated internally. Neither the boot number in the
mailbox nor a UID proves that an operator approved anything.

1. Keep the prior history intact. Both observations must show software
   reset alone, with USB detached, DMA drained and Flux stopped. Refuse
   an absent observer, competing approval, exhausted sequence or
   incomplete evidence. Require a new consecutive boot of the same UID.
2. Consume the opportunity on the first delivery attempt, including
   missing approval or refusal. Compare all 55 pages and the exact
   request before supplying a permit. Late approval cannot reopen that
   boot. Power loss or loss of supervision requires inspection and a
   separate decision. No automatic retry.
3. At the [board entry](../../../mountweazle/probes/journal-sram/board_store.c),
   R0–R3 carry the previous sequence, previous cause, current sequence
   and owner bits. Take the retained token first, even on rejection.
   Check the sequence against the permit, plan and retained request
   before clock setup. The existing detached startup checks the live
   reset flags, UID and hardware. Rust independently scans the store
   and the controller checks its destination again before unlocking.

**Limits.** Entry registers are independent of retained memory only
when a trusted caller supplies them. The emulator models that caller.
The design does not authenticate a debugger or implement a persistent
counter on the board. The pinned SRAM template still has an empty
permit and no physical issuer. Only the board-address link accepts
the four supervisor arguments. Direct malformed offers in fault tests
deliberately exercise the inner checks independently of the supervisor.

**Original replay at `da3f962`.** Run `python3 -B mountweazle/probes/journal-sram/test_authority.py`
and the [full ARM replay](#offline-reproduction-and-limitations) with
each build. Eight focused tests exercise both reset masks, every byte of
a sample install request, eligibility, exact destination, competing offers
and expiry. The missed-handoff test originally reproduced late approval
after an empty delivery. The first delivery now also closes enrollment.

| Per ARM profile | Board addresses | Guarded SRAM |
|---|---:|---:|
| Exact approvals completed | 5 | 5 |
| Changed or interrupted approvals denied | 65 | 25 |
| Existing fault cases | 30 | 28 |
| Peak thread stack, bytes | 1,256 | 1,264 |

For each command the supervisor tests owner loss, an already spent
offer, another reset, changed store and a changed retained request.
The board model adds eight register or plan controls per command,
including a matching old permit and mailbox on a later boot, mixed
prior flags `0x1C000000`, watchdog history and sequence wrap. The
refusals consume the token, preserve the store and never start a
watchdog, unlock or request a reset. The board link grew by 56 bytes
to 99,952 production and 101,560 debug, with unchanged static SRAM
and stack peaks. The 24,268-byte SRAM template retained its pinned
digest in both builds. The changes add no code to stock firmware.

**Remaining physical prerequisite.** The actual V4.1 flags from the
clock run are ineligible. A second pin reset cannot establish a clean
software reset. Before physical deployment define a separate, read-only
inspection and reset-history accounting procedure. Preserve the full
original cause and discard every pending request. Any future history
acknowledgement needs its own review, interruption tests and explicit
approval. Never convert a prior refusal into a grant. The live boot
observer, source of protected sequence numbers and a reviewed way to
deploy the issuer remain open. No physical write or reset is authorized
by the replay.

### Reset accounting and interrupted authorization

**#67 and #68 · MW-SEC-01 · private emulation only.** The
[supervisor](../../../mountweazle/probes/journal-sram/emulate_authority.py)
keeps the complete reset register for each valid observation, including
unrelated bits. Sticky flags record causes since the last acknowledgement.
They cannot establish the order or number of resets. Only the independent
observer supplies the sequence. Losing that observer ends the session.

1. On each observed reset, revoke the outstanding permission before
   checking the evidence. Require the same device, consecutive sequence,
   quiet owners and a complete 55-page snapshot. Stop on gaps, wrap,
   incomplete reads or disagreement. Preserve the originals privately.
2. Compare the entire store against the last observation and, only if
   permission was delivered, the independently planned result. An
   unchanged store spends the opportunity. An exact result records
   completion once. Neither outcome initiates a retry.
3. Any other difference blocks the session. Preserve both images for
   independent review. For an interrupted first install, a new supervisor
   can consider a separate recovery request only for a compatible prefix
   and an erased spare. Keep the damaged source intact.
4. Confirm the latest observation with a second, matching read. Require
   a separate software-only boot before considering a new decision, then
   the next software-only boot for delivery. A stale mailbox consumes
   the new opportunity even when the payload is identical.

**Reproduction.** Run the authorization tests and both ARM profiles
as above. The host tests cover all 64 reset masks and all 1,023 interior
halfword cuts in the first settings page. They reject a wrong prefix,
a used spare, sibling changes and late approval. The ARM scenarios start
with synthetic mixed flags `0x1C000000`, model a watchdog interruption
before delivery, then compare a stale request with a fresh decision
for each command. The next observation after the ARM reset request
uses the resulting store and a synthetic reset cause.

**Results.** All 17 host tests passed. In production and debug, both
ARM replays completed all five fresh approvals. Per profile, the
board-address replay denied 70 changed or interrupted handoffs and
the guarded SRAM replay denied 30. Both totals include the five
expired requests. Stack and IRQ reports matched the previous runs
byte for byte. The guarded image retained its 24,268-byte length and
pinned digest. All 51 loader rejection checks passed in each profile.

**Deployment boundary.** The second read and clean resets are supplied
by the test driver. This in-memory record cannot establish physical boot
continuity or survive supervisor loss. No code acknowledges hardware
flags. Before a live trial, review the protected observer, interruption
points around any proposed acknowledgement and independent recovery.
The earlier mixed V4.1 evidence remains ineligible.

### Physical boot observer and protected sequence review

2026-12-30 UTC · #67, #68, MW-SEC-01 · local work on
[`05fdd9c`](https://github.com/Jaegermeiste/mountweazle-firmware/commit/05fdd9cc86338ac6817ef7f5a7188d8c7e509499).
Same V4.1, AT32F403ACCT7 and [reset evidence](#direct-stock-reset-trial).
All 29 pinned reference digests matched. This was an offline review.

**Decision.** The current debugger can witness a reset catch. It cannot
prove how many resets happened between reads. Keep the physical image
inert. No proposed history acknowledgement or change to admission rules
is approved here.

| Source | Evidence and limit |
|---|---|
| Treedix SWJ Pins | Command and observed level for NRST. The [prior measurement](#standalone-treedix-reset-output) established the electrical response of this probe. No count of other reset sources. |
| First DHCSR read | The [packet regression](test_maintenance_transfer.py) models the observed read-to-clear indication. One and two pin releases before the read give identical DHCSR pairs and cause flags. A missed catch or another reset while halted stops placement. |
| CRM reset history | The [clock trial](#live-reset-clock-to-144-mhz) preserved `0x1C000000`. The [inert session](maintenance_transfer.py) now records the complete cause register before and after the catch alongside the first DHCSR sample. Prior cause bits must remain and only PIN may be added. A lost cause blocks SRAM placement. An unexpected cause on the final recovery pulse fails the trial after otherwise verified stock recovery. The helper never clears the register. |
| UID, retained bytes, CRC, page generation | Identify a board, bytes or committed state. None advances on every boot. A restart with no store change defeats a sequence derived from the latest page. |
| Host log and R0–R3 | A host can count its own actions. Loss of the host, an unseen reset or a replayed snapshot breaks continuity. The temporary board link assumes a trusted caller. The guarded placement entry has no such ABI. |

**Shortest path under current criteria.** Separate an operation number
from an actual boot count. The [M2 time requirement](../REQUIREMENTS.md#mw-log-03--time)
does not require building the production time service in M1. A candidate
private design would allow exactly one externally approved transaction
in one continuously supervised, halted session. Bind the UID, full
before image, target, payload, generation and recovery image before
release. Consume permission before executing. Never restore it from
retained RAM, a log or a reconnect. Require a new independent inspection
and decision after any loss of observation. This design would change the
two-software-boot contract. Review that change explicitly before any
implementation that could issue a physical permit. Until then reject
mixed history, missing witnesses and uncertain resets as before.

**Deployment sizing.** The existing guarded template cannot become a
physical writer by filling a mailbox. Its controller operations are
compiled out and its permit must be empty. The archived production
ELF reproduced the [pinned template](#measured-image-and-transaction)
digest. Section sizes leave 880 bytes before data (24,064 minus
23,173 text, three padding and eight exception-index bytes) and 992
bytes before the request (12,288 minus 204 data, 200 retained and
10,892 BSS). Measure a dedicated link before choosing a deployment.
Do not count the inaccessible gap or stack guard as spare capacity.
Avoid replacing the stock application solely to run this experiment.

**Recovery constraint.** The stock `Baseline` requires an erased guard
and all 55 store pages erased. The original placement and recovery calls still require
that pristine image. The [separate recovery call](#single-operation-approval-and-committed-recovery)
rebuilds the expected committed bytes while preserving both backups. A partial transaction requires separate inspection.
Never substitute a fresh target dump for the trusted baseline.

For offline checks, the [readback tool](check_store_readback.py) accepts
`--previous first.bin second.bin` alongside the normal fresh before and
after pairs. Supply the last accepted pair, starting with the protected
baseline. All files must be distinct. Both previous images must equal
both fresh before images in full. Use `unchanged` across cold restart.
This closes a gap where two individually valid comparisons could start
from different stores. It grants no authority to write or resume a CPU.

The [grouped readback regression](test_store_readback.py) used distinct
files for each pair. It carried first installation, both event batches,
replacement, crash and rollback through six single-page comparisons.
A clean simulated cold restart passed. Two matching cold reads that
reverted a valid record to an earlier generation failed. Separate
controls rejected a changed boot byte, guard, settings or final store
byte between operations. All 47 related engineering tests passed,
including the Treedix packet model and the independent comparison.
These fixtures check byte continuity. They cannot authenticate a file
or establish target identity.

### Shared cold restart and diagnostic review

**Offline evidence for #26, #27 and #28.** The temporary board-address
and foreground links now exchange one 55-page store. Reproduce with
both [ARM profiles](#offline-reproduction-and-limitations). The
[board harness](../../../mountweazle/probes/journal-sram/emulate_board_store.py)
runs the additional [host walkthrough](../../../mountweazle/crates/core/tests/settings_walkthrough.rs)
explicitly. Ordinary Cargo runs omit this case because its input is
created during ARM emulation.

1. Provision generation 1, append a critical event, replace settings at
   generation 2 and append a routine event. Pass those bytes to a new
   foreground CPU. Inject the warm retained report and verify the
   committed archive before retiring its RAM marker.
2. Pass the resulting store back to the board replay. Restore the original
   values at generation 3. Append to both rings again. Require the critical
   append to follow the archive and preserve its complete record.
3. Start another foreground CPU with no retained report. Check the
   selected generation and checksum, empty mailbox, USB service and
   unchanged store. Recover the prior crash from storage alone.
4. Give the host Rust renderer the resulting bytes. Check backup round
   trip, both letterless GPT tables, ACTIVE.INI, SNAPSHOT.BIN, CRASH.TXT
   and EVENTS.LOG. Render each ring separately in the single event slot.
   Reject a self-linked CONFIG.INI chain and a protected write. Regenerate
   the volume and repeat the file and layout checks.

**Limits.** The emulator supplies independent synthetic boot observations
per transaction. The crash writer runs in the foreground flash model.
The host supplies report selection and a synthetic snapshot boot ID.
These are separate links with a shared store, not a deployed board image.
No flash programming, physical cold restart, new Windows observation or
end-user release is claimed. Real batching, drop counters, busy intervals
and repair-event provenance still require target evidence.

### Single-operation approval and committed recovery

2026-12-30 UTC · #67 and #68 · Private offline qualification on
`0b087ae` plus the local changes. **Physical durability remains in M1.**
The same independently reviewed plan can constrain both the next
transaction and a return to stock after a committed transaction.

1. **Establish the starting state.** Keep the original backup pair and
   pinned recovery archive. Independently identify the UID. Reconstruct
   all prior committed operations in order. Compare the complete image,
   including code, guard, spare pages and unused bytes. Preserve the
   separate before/after read pairs described above.
2. **Approve one halted transaction.** The [emulated supervisor](../../../mountweazle/probes/journal-sram/emulate_authority.py)
   compares the UID and all 55 store pages with the prediction. It binds
   a fresh operation number, page, generation, exact bytes, quiet owners
   and reset observation to one uninterrupted stop. A second approval,
   cancellation, session loss or changed observation invalidates the offer.
   Consume it before release. The operation number occupies the private
   boot-ID fields. It cannot count unseen boots or authenticate a caller.
3. **Check at entry.** The [separate ARM image](../../../mountweazle/probes/journal-sram/caught_sram.c)
   receives the operation number, its bitwise complement, observed CRM
   register and owner mask in R0–R3. The complement catches corruption.
   The code requires PIN and POR with at most the prior software cause,
   checks the exact register at entry and rechecks cause bits during work.
   It consumes the token even on failure. An accidental CPU reset cannot
   establish a fresh session. The original software-reset policy stays
   in the separate board-address link.
4. **Verify before proceeding.** [Step.apply](store_plan.py) reconstructs
   the page, including padding, checksum and final marker. It checks the
   destination and generation against prior history. Retain the planned
   bytes separately from the observed result. A mismatch stops the run.
5. **Recover independently.** The [Windows entry](maintenance_windows.py)
   `recover_committed` takes the pristine pair and a nonempty tuple of
   reviewed steps. The [packet helper](maintenance_transfer.py) compares
   all 256 KiB before halting, twice while halted before pulsing reset,
   at reset catch before resuming stock and after stock is running.
   Both recovery calls require a fresh private evidence directory. Only reset and debug controls are available.
   No SRAM upload, erase, programming, automatic retry or acceptance of
   a replacement dump. A changed byte after resume fails verification.
   A torn or unknown result needs separate inspection. Do not add an
   unverified step to make the bytes match.

**Coverage.** The shadow link refused 62 cause combinations and 11
handoff or hardware faults. It committed an installation, both journal
entries, a replacement and rollback. A separate known interrupted
first-install fixture preserved its first halfword and used the spare
slot. That special fixture does not authorize live torn-image recovery.
Production text measured 23,269 bytes, 96 more than the inert link.
The pinned inert template remained byte-identical. The packet tests
also cover two event batches, a wrapped critical ring and retained
crash archival. The host model checks 21 authorization cases and the
engineering suite runs 53 tests. All of these checks run without USB.

**Deployment decision.** Review this replacement for the two-boot
contract before implementing a physical issuer. The test harness owns
the session and operation number. A live implementation must verify
the entire prefix, actual halt continuity and entry registers and
invalidate the operation on every communication failure. The shadow
link cannot issue bank commands. Keep the published template allowlist
unchanged. Qualify the exact deployment and independent recovery
before requesting bounded physical writes. Use one shared setup and
one cold restart for both issues wherever possible.

### Physical authorization for the SRAM shadow

2026-12-30 UTC · #67 and #68 · MW-SEC-01 · Review of `171f575` and
local changes. **Offline only.** The new host path can launch the
reviewed SRAM payload over the direct Treedix. No operator grant, live
session, physical durability result or independent human sign-off is
implied. Keep #27 and #28 open through the shared physical evidence run.

**Review finding.** The prior packet helper only inspected the stock
PC and stack. Unicorn supplied the entry state separately. An arbitrary
PC write or reusing a previous mailbox would bypass the approval
boundary. The [new session](maintenance_authority.py) derives the
complete launch from one decision and the [independent store plan](store_plan.py).
The `media-authority` and `usb-lifetime` lessons apply by analogy.
The operator and exclusive local debugger are trusted. Neither the
proposal object nor a firmware checksum authenticates an untrusted host.

| Stage | Required evidence and refusal behavior |
|---|---|
| Before opening USB | Verify the original distinct backup pair against the recovery archive, UID, pinned template, step order, page and generation. Accept only install, replace, critical or routine. Prior steps reconstruct synthetic SRAM contents only. The entire physical store must remain pristine. |
| Halt and review | Check stock execution, flash, bank protections, pin reset catch, preserved causes and quiet owners. Present UID, causes, operation number, page, generation, candidate and image digests to the trusted caller. The reviewer must return that same proposal during that stop. A stale copy, timeout or refusal cannot issue the token. |
| Stage once | Recheck the stop and full flash before placement. Clear the mailbox token, place the sealed template and shadow, zero unused request space and write the token last. Compare all 224 KiB of RAM. Verify the stop, UID, locks, reset register and full flash again. Reserve at least 180 seconds of the original 600-second budget before launch. |
| Release once | With vector catch armed, set PRIMASK, MSP and R0–R3. Set the fixed PC last. Read back every selector and Thumb state. Check identity and history again and mark the session spent before issuing release. No retry after a missing reply. |
| Return | Require a fresh software reset catch, retained cause bits, stock PC/MSP, consumed token, exact 55-page result and three unchanged guard regions. Compare all 256 KiB of flash before releasing stock and again after checking the running stock tick. |

**Recovery rule.** Stop on every mismatch or lost observation. Keep
power and wiring stable and preserve the last stage privately. A failed
call may leave the target halted. Never resume a partial placement or
repeat a release. Obtain separate authorization for an independently
verified stock reset using a fresh session. An unexpected flash change
requires inspection before recovery. No automatic repair is allowed.

**Reproduction.** From the repository root use the pinned Unicorn
interpreter and the normal production replay with
`--emulate --arm-build prod --shadow-output NEW_FILE`. The output must
be new and cannot be combined with `--maintenance-output` or software
CRC. The approved shadow template is 24,268 bytes, SHA-256
`a71ffadacca468550fd5331d2ebd4cd027880c57688fd43ab71ec2d782cf8c26`.
The original inert digest and permissions remain unchanged. The
[Windows binding](maintenance_windows.py) has no device discovery,
automatic approval or arbitrary register interface.

**Offline evidence.** The [HID model](test_maintenance_authority.py)
runs the five installation, critical append, replacement, routine
append and rollback transactions through the linked production Thumb
code. The packet image, mailbox, seed, PC, stack and arguments agree
with the separate emulator before release. Returned RAM must match the
independent prediction. The hardware reset response and stock tick are
simulated. Negative controls cover stale approval, changed history,
lost stop, late reply, failed register readback, reset timeout, watchdog,
incorrect page, altered guard and changed physical bytes. The mock
Windows binding uses an exclusive handle and rejects the wrong image
before open. No driver is loaded by the tests.

**Bench planning.** The packet model counted 71,064 reports for one
successful shadow transaction versus 54,663 for inert placement.
Scaling the earlier 325.33-second observation gives about seven minutes
per shadow transaction before operator review. Actual timing and reset
behavior remain unmeasured. Keep the externally powered, isolated GW
and direct debugger setup unchanged between successful trials. One
journal and one settings control can share that setup with separate
decisions and sessions. Neither requires a GW USB connection or UAC.
Review the bank-enabled deployment separately before requesting any
physical write. The shadow cannot qualify flash durability.

### Live journal and settings authorization

2026-12-30 UTC · #67 and #68 · MW-TST-01 and MW-SEC-01 ·
[127f760](https://github.com/Jaegermeiste/mountweazle-firmware/commit/127f760dddb911e5078d1697c169c828c6ad04c6).
Both supervised launches passed on the externally powered V4.1 with
Windows 11 and the direct Treedix over four leads. GW USB, ribbon
and drives stayed disconnected. The board owner confirmed the setup
and approved each operation separately at reset catch. The
[pinned SRAM image](#physical-authorization-for-the-sram-shadow) ran
with physical bank commands compiled out.

| Task | Synthetic operation | Verified result | Session time including review |
|---|---|---|---:|
| #67 journal | 802, append a critical event to page 8 | Generation 1 with the original settings preserved | 490.53 s |
| #68 settings | 803, replace settings on page 1 | Generation 2 with page 0 and the critical event preserved | 479.11 s |

Each fresh session reconstructed its own starting store in SRAM.
The first used a synthetic installation on page 0. The second started
from a reconstruction matching the verified first result. This checks
continuity of the expected bytes without relying on RAM retention.
The helper compared all 224 KiB after placement and verified every
entry register. Each launch consumed one token, requested a software
reset and returned to the stock reset vector. Cause bits stayed at
`0x1C000000`. The fresh debug reset indication and vector catch were
checked separately. Sticky flags alone cannot establish another reset.

Both 55-page results matched byte for byte. A separate encoder also
reproduced the SHA-256 digests below for the synthetic 112,640-byte
stores. All three guard regions remained unchanged in each session.

* Journal — `2081ea89a8dab0f2c0db41e0e452e8d5dd759776d50c76b85f3c15bf92d365d9`
* Settings — `ae12470f5e78f5a07a8b610fcf4af3a1e8abb69f0cc242c15147c2e0a75e99b2`

The helper compared all 256 KiB of flash five times per session
against the verified pristine pair. Every comparison passed. Both
sessions ended with stock running, advancing tick, locked controller
and debugger closed. No extra recovery pulse, cable change, power
cycle, UAC prompt, firmware flash or physical storage write occurred.

**Still open.** These results qualify the supervised SRAM path.
They do not measure physical erase or program timing, durability,
activation after restart, rollback, interrupted writes or cold crash
recovery. Review the exact bank-enabled deployment and nonblank
recovery controls before requesting separate write authorization.

### Flash deployment and independent recovery review

2026-12-30 UTC · #27/#67 and #28/#68 · Offline review of `b8b5a97`.
**Hold physical writes.** The supervised loader and the controller
implementation have separate evidence. No reviewed image yet combines
them. The next deliverable is one bank-aware ARM replay with a matching
host verifier. Keep the qualified SRAM control intact.

#### Deployment boundary

The [caught entry](../../../mountweazle/probes/journal-sram/caught_sram.c)
requires the SRAM-only build. The existing board replay places code in
flash over stock and uses a different handoff. Its mailbox and snapshot
start at `0x20008000` and `0x20009800`. The caught layout uses
`0x20009000` and `0x2000A800`. Preserve the caught reset witness, single
approval and guards. Copy the real store into scratch only after checking
ownership and geometry. Never seed a simulated predecessor on this path.

A temporary offline comparison redirected controller accesses to an
emulated register block. Both profiles reproduced the pinned SRAM image
before substitution. In the comparison, text grew by 296 bytes to 23,565.
Alignment and unwind data left 488 bytes before data. BSS ended 992 bytes
below the request and observed stack use peaked at 1,264 of 4,096 bytes.
The entry, exception trap and permit moved despite identical file length.
Derive and review a separate manifest from the exact final link, including
vectors, reachable code, data, stack guards, permit, hashes and addresses.
Repeat fault and timing checks on that build. The sizing comparison is
temporary evidence only and cannot authorize a transfer.

#### Physical page binding

On the reviewed 256 KiB geometry, store page `p` is sector `73 + p` at
`0x08024800 + 2048 * p`. Validate the index before arithmetic. Settings
can use 0–1, critical events 8–11 and routine events 12–52. Exclude
staging 2–7, receipts 53–54, guard sector 72 and all earlier sectors.
The Rust planner must independently select the same page and generation
from the observed contents. Keep the [controller checks](../../../mountweazle/probes/journal-sram/busy.c)
on ownership, selector and page before keys and again before launch.

The pinned AT32F403A reference manual V2.06 assigns sectors 62 onward
to one protection bit (EPP3 bit 7). That includes application, guard
and store. Hardware protection cannot confine an erase to one page.
Bank 1 FLASH_ADDR is write-only (§5.7.6). An emulator tracing the
address does not establish hardware readback. Check the intended
address before issue, then require idle, clean status, relock and two
independent full reads matching the predicted result, including all
bytes outside the approved page. Preserve timing and watchdog evidence.

Each temporary ARM profile accepted install 0, critical 8, replacement 1,
routine 12, rollback 0 and spare-slot recovery 1 from a known torn prefix.
It denied 62 reset histories, 11 handoff faults and 50 selector mutations
before keys. Ten mutations per command included a consistent but wrong
page and address. Four additional cases covered ownership loss after
keys, erase failure, programming failure and a late sibling change.
These checks cover the model only. Carry them into the permanent replay.

#### Recovery boundary

The [supervised host](maintenance_authority.py) expects pristine flash
at the stop and on return. It would reject even a correct first physical
commit and could not admit the next one. Retain the two pristine backups
unchanged. Derive exact before and after images independently from those
backups, the previously verified history and one approved operation.
Require the observed before image to match before release. Never accept
a new baseline learned from the device after a failed session.

Offline, both archived full reads passed the pristine stock check.
A separate record encoder reproduced five successive images for
operations 801–805. For each, [committed recovery](maintenance_transfer.py)
in a fresh packet model issued one reset and resumed stock without an
upload. Cuts after two bytes and before the commit marker were refused
against both histories. One changed byte in each of 128 sectors, a busy
controller, missing lock and changed protection each prevented reset
and resume. The 63 engineering tests also passed.

A fresh session still shares the same reset code and requires intact
stock. It cannot restore damaged boot code or classify arbitrary torn
pages. The current preflight consumes the historical debug reset flag
and compares flash before halt. For an interruption, capture the first
observations before any reset, establish idle and a stable stop, and
preserve two matching reads for independent classification. Distinguish
unchanged, exactly committed, known partial and unexplained images.
Stop on uncertainty. Never automatically erase, retry or reset. Rehearse
the recovery decision separately before seeking physical authorization.

### Integrated supervised bank replay

2026-12-30 UTC · #67/#27 and #68/#28 · MW-SEC-01, MW-LOG-01/02,
MW-CFG-01/02, T-CFG-02, ADR-019. Local work based on `2b8475c`.
The [deployment review](#flash-deployment-and-independent-recovery-review)
now has a repeatable ARM regression. **Emulation only.** No physical
programming, board access or change to the approved stock backups.

**Boundary.** The [new link](../../../mountweazle/probes/journal-sram/bank_sram.c)
uses the caught reset ABI and real page selectors in Unicorn. The
controller is synthetic at `0x60020000`. The actual controller mapping
is read-only. The main bank is non-executable data. A firmware read of
the write-only erase selector fails the test. The issuer must copy all
55 pages in order into poisoned scratch before the first key. The
monitor then confines changes to the selected page. Neither physical
loader accepts the model and no output option exports it.

**Measured in emulation.** Both focused builds used a 24,268-byte
model image with SHA-256
`2f9ddd873ff56f00eaafe0c0ccc713050cd959f8d0a354024af3d51cb61f00a7`.
The earlier 488-byte code margin and 992-byte static margin held.
The peak thread stack was 1,264 of 4,096 bytes. The shadow image
retained its pinned digest. No new application flash, heap, USB, IRQ,
DMA, timer or drive resource is allocated on the supported target.
The roughly 40 seconds per local focused replay measure host runtime,
not target timing.

| Per ARM build | Required result |
|---|---|
| Five [packet-to-Thumb operations](../../../mountweazle/probes/journal-sram/emulate_bank.py) | Install 0, critical 8, replacement 1, routine 12, rollback 0. Compare the complete 256 KiB before transfer and release, twice after completion, and through stock return. Reconstruct each committed history again in a fresh packet session without uploading anything. |
| Admission | Refuse 62 reset histories, 11 handoff faults, three controller states and 50 wrong selectors before keys. Include consistent but incorrect page/address pairs. |
| Faults | Loss of ownership after keys, erase failure, programming failure and sibling corruption all park for the watchdog without reporting success. |
| Interruption | Sample after erase, after the first halfword and before the marker for all five operations. Also stop an independent installation after its first halfword. Preserve initial debug and reset observations in a fresh packet model and compare two halted reads. Both pristine and committed recovery must refuse the partial image without reset, resume or upload. |
| Separate sixth commit | On a fresh CPU, explicitly approve recovery into spare slot 1 using the interrupted bytes. Preserve slot 0. This separate ARM scenario does not authorize a host launch from arbitrary torn inputs. |

The [offline verifier](maintenance_outcome.py) reconstructs both full
images from a pristine baseline and ordered decisions. It distinguishes
unchanged bytes, exact commitment, a possible programmed prefix and
unexplained changes. Matching an erased spare cannot prove whether an
erase occurred. A matching prefix alone never permits replay. The
[independent tests](test_maintenance_outcome.py) cover 5,120 pre-commit
halfword boundaries, malformed evidence and one changed byte in each
of 128 sectors. No mismatch allows stock recovery.

Reproduce with `probe_window.py --emulate --arm-build prod` and repeat
with `debug` in the pinned emulator environment. Run
`python3 -B test_maintenance_outcome.py` from this engineering directory.
Both full local runs passed (production 8m11s, debug 8m13s). The
resource checks accepted nine profiles per build. All 67 engineering
tests passed, along with the C and Rust host checks.
The existing ARM matrix exercises the model. The linkage job runs
the independent encoder and recovery tests.

**Still open.** The physical supervisor remains restricted to pristine
stock. The model tests transport and decision logic with simulated
registers and intact boot code. It cannot establish physical pulse
timing, cold persistence or recovery from boot damage. Before requesting
a write, review the exact hardware image and matching host together,
including authorization bound to the full prior and proposed images,
capture before intervention, timing, watchdog and a separate recovery
decision. Keep unexpected bytes and uncertain controller states stopped.

### Device-address deployment and host verifier

2026-12-30 UTC · #27/#67, #28/#68 · MW-SEC-01, MW-LOG-01/02,
MW-CFG-01/02, T-CFG-02, ADR-019. Based on `8b478af`.
**Offline qualification only.** No board access, permit issuance to a
device, persistent changes or permission for physical writes. The
[physical recovery gate](M1_FLASH_HEADROOM.md#recovery-gate-before-any-physical-experiment)
still applies. Keep the existing SRAM-only controls separate.

**Measured link.** The [dedicated SRAM entry](../../../mountweazle/probes/journal-sram/physical_sram.c)
binds bank 1 at `0x40022000` and the first store page at `0x08024800`.
The same 24,268 bytes run in Unicorn with emulated registers. Unsealed
SHA-256 is `9a9d366c5267ce8d24b8dfc98424f9ec209b574b78510a23d659ae20ffabb3b0`.
The Thumb entry is `0x20001029`, exception vector `0x20000C79`, empty
permit `0x20004BCC` and timing report `0x20007220`. The host compares
the exact empty template before substituting a single reviewed grant.
The production replay has a distinct opt-in `--physical-output` for
a new file only. Ordinary builds retain no deployable template. Never
substitute the simulated controller, inert image or shadow template.

| ELF load extent | Controller model | Device address |
|---|---:|---:|
| Exclusive end of executable segment | `0x20005E18` | `0x20005E58` |
| Gap to data at `0x20006000` | 488 bytes | 424 bytes |
| Exclusive static end | `0x20008C20` | `0x20008C38` |
| Gap to mailbox at `0x20009000` | 992 bytes | 968 bytes |

These gaps use the actual load headers, including alignment and unwind
data. Earlier manual subtraction understated the code gaps by four bytes.
The device link uses 64 extra code bytes and 24 extra static bytes.
Thread peak remained 1,264 of 4,096 bytes. No heap, additional peripherals,
IRQ or USB work, drive access or supported stock application growth.
The 55-page scratch remains exclusive while detached.

**One operation.** The [Windows binding](maintenance_windows.py)
requires the exact probe path, V4.1 identity, original stock pair and
archive, ordered committed decisions and two distinct prior reads.
The [host verifier](maintenance_physical.py) independently predicts
all bytes before and after. It admits only initial settings, replacement
(including rollback at a new generation), or one critical or routine
event. The torn-prefix spare-slot scenario remains emulator-only.

1. Use a fresh private evidence directory and a separately authorized
   session. Preserve the initial reset indication and caught reset
   history. Compare the entire running and halted bank with the
   predicted prior image. Never manufacture prior settings in SRAM.
2. Bind the stopped review to UID, reset history, operation, candidate,
   page, generation, address and the three image digests. Only the
   same proposal returned within that session can proceed. The
   operator must confirm physical isolation. Software cannot inspect
   leads, power quality or physical drive connections.
3. Repeat the halted capture, place the sealed image with the token
   last and compare the complete SRAM and flash before release.
   The startup consumes the request before admission. Keep the
   [page-binding checks](#physical-page-binding) through the last pulse.
4. Preserve observed terminal state and two complete post-reset reads.
   Require clean idle status, relock, exact predicted bytes, unchanged
   guards, consumed token and a matching 55-page snapshot. Reopen the
   evidence with `verify_evidence` before stock release. That function
   can also check the saved transition offline with independently
   supplied baseline, history and step. It cannot prove stock execution.
   The live host separately compares the full bank before and after
   stock resume and checks the advancing tick.

**Timing and limits.** The five 32-bit report words contain the selector,
erase ticks, programmed halfword count, maximum program ticks and
completed operation number. Completion is set only after full-store
reconciliation. At 144 MHz the HCLK/8 timer advances at 18 ticks/µs.
Intervals include setup, polling and relock. The host refuses zero or
at least 9,900,000 erase ticks or 4,500 program ticks. The controller
keeps its own [deadline and watchdog gates](M1_FLASH_HEADROOM.md#timing-budget).
Emulated ticks do not demonstrate silicon timing or analog supply margin.
Allow 240 seconds within the 600-second session for final verification.

**Recovery boundary.** Stop on any unexpected observation, incomplete
record, storage error or lost connection. A host failure can occur after
a successful write. Preserve existing evidence and inspect the board
before any new action. No automatic retry, reset, erase or resume.
The [fresh recovery path](#single-operation-approval-and-committed-recovery)
requires separate authorization and an exact known image. A partial
page, uncertain controller or damaged boot path needs independent review.
Keep all raw reads, UID, settings and debugger paths private.

**Verified locally.** Production (7m47s) and debug (7m46s) each
passed six emulated commits, five packet-driven returns, 50 incorrect
selectors, four controller faults, 15 intermediate snapshots and the
interrupted installation. Nine resource profiles passed per build.
The exported empty production template matched the pinned hash and
both older loaders rejected it. Host checks passed for C and Rust.
The 105 engineering tests include the mocked Win64 HID binding,
tampered observations, failed storage, timing limits and refused
approvals. These tests do not involve a physical probe.

The initial isolated replay exposed an indirect dependency on the
Intel HEX parser. Raw bank reads use the standard library. Only the
archive checks load the pinned Intel HEX and CRC packages. All 30
raw-read, outcome and deployment tests passed with site packages
disabled. The stock archive and both pristine reads passed separately
with the firmware dependencies installed.

### Independent deployment review

2026-12-30 UTC · #27/#67 and #28/#68 · `0331c8e` · Offline only.
**Hold the first physical write.** No probe or board was used.

Reconstructed both images directly from ELF load segments without the
host verifier. Both matched the archived 24,268-byte template and digest
above. The vector table, empty permit, segment permissions and both gaps
matched. All 1,416 decoded direct branch targets checked per build were
inside SRAM code. This check does not cover indirect transfers. The
[bank window](../../../mountweazle/probes/journal-sram/busy.c) checks
the boot plan, grant, page and physical selector. The host excludes the
spare-slot recovery command. No page-selection discrepancy was found.

Two changes are needed before requesting a disposable page.

1. **Preserve authorization and reset evidence across transport loss.**
   In the [physical session](maintenance_physical.py), simulate a timeout
   at the release transfer immediately before and immediately after the
   packet model executes the command. Zero and one simulated commits
   left byte-identical directories, with no terminal record. Neither
   resumed stock. Persist a one-use intent before release and include
   the release transfer in failure handling. Treat missing confirmation
   as unknown, never as permission to retry. In a separate run, a prior
   watchdog flag blocked execution but left only `initial.bin` after
   one pin reset. Preserve the pre-pulse history before asserting reset
   and the observed result before testing it.
2. **Compare again while halted before a recovery reset.** In both
   [fresh recovery paths](maintenance_transfer.py), change the final bank
   byte at the halt request after a matching running read. Both issued
   one pin reset, then rejected the image before stock resume. Preserve
   two matching full reads and controller and reset observations while
   halted before authorizing a reset. Require zero pulses and zero
   resumes on mismatch. Keep the post-reset comparison as well.

Repeat these packet cases alongside normal completion, refusal and
independent recovery. An intent alone cannot establish a commit. Keep
partial or unexpected images stopped for review. Physical timing, cold
persistence, crash retirement, settings activation and rollback remain
open and require separate authorization.

### Release uncertainty and independent recovery qualification

2026-12-30 UTC · #27/#67 and #28/#68 · Host changes against `3b1bf40`.
The two review findings above passed offline regression. The device
image and firmware are unchanged. No device access or write approval.

**Authorization.** The [launcher](maintenance_physical.py) saves the
pre-reset history before the pin pulse. A prior watchdog indication
stops the launch without a pulse. The caught observation is saved before
checking it. After approval, placement and comparison, the host writes,
flushes, syncs and reads back `release-intent.json` in a new directory.
Its contents must match the approved proposal. A missing reply leaves
an unknown outcome. The host attempts to save only observations already
available in memory. Intent, a missing file or an incomplete stop record
cannot establish success or justify retry. Stop even if persistence fails.

**Fresh recovery.** Both [Windows calls](maintenance_windows.py) require
a new private `evidence` path. Choose an independently reviewed history
before opening the probe. Preserve initial status and cause, verified
controller state, identity and two full halted reads. Both reads must
match that history. A changed byte, lost halt, changed cause or controller
mismatch blocks reset. An inconsistent recovery pulse blocks resume.
Keep the comparisons at catch and after stock resumes. Never try histories
on a device to discover which one matches. Ambiguous or partial images
still require a separate read-only investigation and recovery decision.

**Offline results.** All 134 engineering tests passed. The 50 maintenance
tests also passed with site packages disabled. The original halt-drift
injections now produced zero pulses and zero resumes on both paths.
A separate packet replay dropped the release reply before and after
each of five commands. All ten cases recorded intent and stopped. The
records deliberately cannot distinguish these two physical outcomes.
On independent copies, ten wrong histories stopped before reset and ten
correct histories returned to stock with no upload. The saved pairs
classified as unchanged or committed as expected. Both Thumb profiles
repeated six commits, five returns, 50 selector refusals, four controller
faults, 15 cuts and an interrupted install with 1,264 bytes peak stack.
These checks do not measure real flash timing or cold persistence.

### Live stop before release

2026-12-30 UTC · #67 and #68 · `009a738` plus local recovery changes.
Direct Treedix, pin 15 reset, external GW power, USB data and drives
detached. Two independent 256 KiB reads matched pristine stock 1.6.
Operation 901 reached halted review at 97.46 seconds. The operator
decision arrived at 179.87 seconds. After SRAM placement and comparison,
the remaining session budget fell below the required 240 seconds.
The host stopped before entry setup and CPU release. No bank command
ran. Preserve the 600-second total and 240-second verification reserve.
The review callback timeout alone overstates the available decision
time. Never reuse a stopped session or its approval.

The first independent recovery stopped at debug port status before
memory access. A separate diagnostic read observed ID 0x2BA01477 and
CTRL/STAT 0xF0000040 twice. Both debug power requests remained asserted
and acknowledged. The earlier packet fixture had cleared power by hand.
The revised fixture keeps it outstanding. A fresh recovery can accept
the exact stable signature after successful SELECT only. A changed
confirmation, ordinary launch, single-bit variant or simultaneous
post-reset fault exception is refused. All 136 engineering tests passed.

With separate approval, the corrected recovery compared pristine stock
before halt confirmation and twice at halt, caught one pin reset with
unchanged 0x1C000000 cause flags and compared again before and after
stock resume. The tick advanced and the session closed. This establishes
recovery from the pre-release stop only. It provides no evidence of
durability or recovery from partial programming.

### First physical settings installation

2026-12-30 UTC · #28/#68 · MW-CFG-01/02 · `a982aee` · Operation 911.
Direct Treedix, external GW power and separate pin reset. GW USB data,
ribbon and drives stayed disconnected. The operator approved only the
exact first installation. No repeat of 901 or later operation.

Both pristine reads and the stopped comparison matched. The independent
host reconstruction checked the board identity, 0x1C000000 reset cause,
template, proposal and complete before and after images. The host accepted
the decision at 104.99 seconds after reaching review at 97.45 seconds
from session start. It repeated the comparison and verified SRAM before
releasing the CPU. The private SRAM image programmed generation 1 of
the schema 1 SCSI fixture on settings page 0, 0x08024800–0x08024FFF.

| Device report | Observed |
|---|---:|
| Erase interval at 18 MHz | 282,161 ticks (15.676 ms) |
| Programmed halfwords | 92 |
| Longest halfword interval | 157 ticks (8.722 µs) |

The software reset was caught and both 256 KiB post-reset reads matched
the predicted image byte for byte. Exactly 183 bytes changed, all within
page 0. The controller was locked and the bootloader, application, guard
and other 54 store pages were unchanged. The host verified the complete
bank before and after stock resume, confirmed an advancing tick and closed
the session at 536.41 seconds. These timings describe one operation.

Preserve the pristine backups separately. Future comparisons must use
the reviewed 911 history and its accepted after pair. The board now
contains that settings record. Cold persistence, activation by MountWeazle,
replacement, rollback and interrupted programming remain open. No journal
operation or power interruption was performed.

### First physical critical journal append

2026-12-30 UTC · #27/#67 · MW-LOG-01/02 · `fc00abb` · Operation 912.
The GW remained externally powered after 911 with the direct Treedix
connection, separate pin reset, USB data and physical drives disconnected.
The operator authorized only the exact first critical append. The host
reopened the 911 evidence, reconstructed the prior image from the pristine
pair and checked both live images against it. At 97.46 seconds the CPU
was halted at the stock reset vector with cause flags 0x1C000000. An
independent reconstruction matched the board, template, proposal, blank
destination and full before and after digests. Approval was accepted
at 105.76 seconds. The host repeated the halted read and checked SRAM
placement and the whole bank before release.

The SRAM image appended one synthetic `UsbControllerFault` event
(0x003, boot 912, sequence 1, uptime 0) to generation 1 of critical
page 8 at 0x08028800–0x08028FFF. The event was a test input.

| Device report | Observed |
|---|---:|
| Erase interval at 18 MHz | 234,176 ticks (13.010 ms) |
| Programmed halfwords | 18 |
| Longest halfword interval | 157 ticks (8.722 µs) |

After the software reset, both 256 KiB reads matched the independently
constructed bank including the event, checksum and commit marker.
Exactly 36 bytes changed on page 8. Settings page 0, the routine ring
and all other bytes remained intact. The controller was locked. The
host verified the bank before and after stock resume, confirmed the
advancing tick and closed the session at 537.11 seconds.

Keep the pristine pair and the 911 and 912 evidence separately. Future
comparisons require both reviewed operations and the accepted 912 after
pair. Routine journal writes, batching, priority, drop counters, retained
crash retirement and cold recovery still need physical evidence. No
further operation, power interruption or cold restart was performed.

### Physical settings replacement, routine append and rollback

2026-12-30 UTC · #27/#67 and #28/#68 · MW-LOG-01/02, MW-CFG-01/02 ·
`d5fad10`. The V4.1 stayed externally powered after 912. The direct
Treedix and four signal leads remained connected. GW USB data and
drives stayed disconnected. No wiring change, UAC prompt or supply
interruption was required.

Each operation had separate conditional approval. Before each release
the host verified the preceding evidence, board identity, reset catch,
0x1C000000 history, full bank, template, candidate and destination.
An independent reconstruction matched the halted proposal. Each
session then repeated the bank check, verified SRAM placement and
issued one page operation. After each software reset the controller
was locked and both 256 KiB reads matched the predicted bank. Stock
resumed with an advancing tick and matching bank before the host
closed the debugger session. The next session depended on that result.

| Operation | Page and record | Erase ticks at 18 MHz | Halfwords programmed | Bytes changed | Session |
|---|---|---:|---:|---:|---:|
| 913 | 1 · schema 2 UFI fixture, generation 2 | 382,424 | 123 | 245 | 540.78 s |
| 914 | 12 · synthetic BotReset, generation 1 | 332,473 | 18 | 36 | 540.93 s |
| 915 | 0 · original schema 1 SCSI fixture, generation 3 | 282,512 | 92 | 5 | 540.24 s |

Maximum observed halfword interval in each run was 157 ticks (8.722 µs).
No bytes changed outside the selected page. The routine event used
kind 0x002, boot 914, sequence 1 and uptime 0. It was a test input.
Operation 915 erased and reprogrammed the older slot. Its 165-byte
payload matched 911 exactly. Only the generation byte at offset 8
and the CRC bytes at offsets 2042–2045 differed from 914. Page 1 and
both journal records remained intact. Independent decoding confirmed
all four checksums and commit markers.

Keep the pristine pair separately. Future comparisons must reconstruct
the ordered 911–915 decisions and use the accepted 915 after pair.
These warm checks establish storage and rollback of the payload.
Stock firmware does not exercise MountWeazle settings activation.
Cold recovery, interrupted updates, logging policy and retained crash
retirement still need evidence. No further operation was authorized.

### Shared cold restart and incomplete readback

2026-12-30 UTC · #67 and #68 · V4.1 running stock 1.6, review commit
`2fcb455`, Windows, directly connected Treedix over SWD. No target
writes, debugger resets or halts. Two independent 256 KiB reads before
shutdown matched both accepted 915 captures and the reconstruction
from pristine stock and 911–915. Reset history was `0x1c000000`.
Offline decoding verified the commit markers and CRCs on settings
pages 0 and 1 and journal pages 8 and 12. The other 51 store pages
were blank.

On each of two supervised cycles the operator safely removed the
debugger, powered both boards down for at least 30 seconds and restored
GW power before reconnecting the debugger. Both starts reported
`0x0c000000`, the expected identity, locked controller, stock vectors
and clock, and an advancing tick. Both Windows HID reads timed out
during the first full bank transfer. Neither produced a complete dump.
Each fresh recovery session timed out on probe identification before
SWD access, so the shorter paced transfer was never exercised.
Windows still listed the probe without a device problem.

Neither attempt established persistence. Keep these failed attempts
separate from the completed comparison below.

### Independent cold readback after probe recovery

2026-12-30 UTC · #67 and #68 · `c20b5b20204a071b9b10d63f836b9315e791b4f7`.
Same V4.1, stock 1.6, Windows and direct Treedix. The operator kept
the leads unchanged and GW USB and drives disconnected. After extended
idle the exact HID interface still accepted a product name request but
timed out waiting for the reply. This request precedes SWD selection
and has no flash address. The failure therefore extended to probe
communication. The cause of the original stall remains unknown.

After safe removal, the operator disconnected debugger USB and switched
off GW power for at least 30 seconds. GW power returned first, followed
by debugger USB. After two minutes idle, the product, firmware 0259 and
64-byte packet size checks each answered in 1.95–1.97 ms. The private
reader kept the 100 kHz SWD clock and two-second HID timeout. It used
up to eight words per flash request with a 3 ms pause before each,
recording progress every 32 KiB. The first connection allowed the
reviewed interrupted-session debug power state. The second required a
clean connection. Neither issued a target write, halt or reset.

**Passed for completed writes.** Both sessions verified identity, locked
controller, running stock and reset history `0x0c000000`. Both closed
normally. Each 256 KiB capture matched the reconstruction from pristine
stock plus 911–915, both 915 captures and both pre-shutdown reads.
The offline unchanged-image comparison and separate record decode agreed.

| Store page | Cold result |
|---|---|
| 0 | Generation 3, 165 bytes identical to the 911 schema 1 SCSI payload |
| 1 | Generation 2, 227 bytes identical to the 913 schema 2 UFI payload |
| 8 | Critical synthetic controller fault, operation 912, generation 1 |
| 12 | Routine synthetic BOT reset, operation 914, generation 1 |

All four CRCs, commit markers and padding passed. The other 51 store
pages remained erased. Bootloader, application and guard matched the
pristine reference. Dumps and hardware identifiers remain private.

Power cycling, settling time, packet size and pacing changed together.
Use this combination as a readback workaround. It does not isolate the
cause or qualify a change to the write path. Stock boot does not
exercise MountWeazle activation, interrupted updates, journal policy
or retained crash archive recovery.

### ARM continuation from the 915 store

2026-12-30 UTC · #27/#67 MW-LOG-01/02 and #28/#68 MW-CFG-01/02.
The [continuity replay](../../../mountweazle/probes/journal-sram/emulate_continuity.py)
reconstructs all 55 store pages from the synthetic 911–915 decisions.
A private offline comparison against each cold read agreed byte for byte.
The replay requires no dump or hardware. Run the regular
`probe_window.py --emulate --arm-build prod` and `debug` jobs.

Both ARM profiles passed these checks with the actual foreground writer
and modeled NOR. The generation 4 change and subsequent journal writes
exist only in emulation. The board remains at generation 3.

| Boundary | Observed behavior |
|---|---|
| Admission | Stale, invalid and truncated requests left the entire store unchanged. The writer accepted the complete generation 4 UFI candidate and refused a competing request. |
| Erase, half body, full body without marker | Each captured store matched the predicted prefix with an erased suffix. Fresh normal and watchdog boots recovered generation 3 SCSI at all three cuts. |
| Marker present before acknowledgement | Both restart paths recovered generation 4 UFI. The existing attachment still used generation 3 after the write completed. |
| Queue pressure during the update | Each pool received 34 events. The critical pool kept 32 and dropped two. The routine pool suppressed one repeat, kept 31 and dropped two. The counters survived draining. |
| Arbitration | Routine arrived first. Critical page 9 committed before routine page 13 started programming. Both carried generation 2. Record order, time, distinct sequence numbers and untouched pages matched. |
| Crash recovery | The retained report survived until archive verification on critical page 10. A repeated warm handoff caused no duplicate. With empty retained RAM, the cold diagnostic snapshot matched the complete text and rejected a shortened comparison. |

The extra counters and report comparison are private emulator queries.
No USB request or physical grant was added. A watchdog boot proves
selection under quarantine, without authorizing any resumed write.

The production and debug foreground test links used 94,108 and 95,716
flash bytes and 26,640 and 26,768 static SRAM bytes respectively.
Both peaked at 2,108 of 4,096 thread stack bytes during initialization
and 1,016 bytes in the store poll. These are observed emulator peaks.
Both separate device-address replays passed the existing deployment
template digest check with a 1,264-byte maintenance stack peak.

For physical follow-up, separate the read-only startup observer from the
writer. First compare the board's selected generation, settings digest and
attachment with the 915 reference. A later supervised batch or crash
operation needs a reviewed payload and page binding. The existing
single-event commands cannot authorize those writes. Independently verify
the archive before retirement and again after a cold restart. Keep
interruption of a real write outside this rehearsal.

### Consolidated durability qualification from 915

2026-12-30 UTC · #27/#67 and #28/#68 · MW-LOG-01/02, MW-CFG-01/02 and MW-SEC-01.
This is an offline rehearsal and a proposed physical sequence. The last
physical evidence remains operation 915 and its matching cold pair.
Both cold captures, both pre-shutdown captures and all five original
receipts passed a fresh offline comparison against the reconstructed bank.

The [closed plan](qualification_plan.py) restricts the new operations to
these fixtures. The two [separately linked entries](../../../mountweazle/probes/usb-pma/split_durability.rs)
use different pinned vectors, permit locations and image digests. Each
image occupies 24,268 transfer bytes. The original deployment retains its
own digest. Generate new empty-permit files only with
`probe_window.py --emulate --arm-build prod --qualification-output NEW_DIRECTORY`.
An output file supplies no authorization. Keep artifacts and dumps private.

| Session | Approved scope to request | Evidence required before proceeding |
|---|---|---|
| 916 | Observe startup from 915, no flash write | Active generation 3, CRC of the original settings, first storage subclass 0x06, empty crash snapshot and unchanged bank |
| 917 | Critical page 9 at `0x08029000` | Generation 2, 32 ordered events, two drops |
| 918 | Routine page 13 at `0x0802B000` | Generation 2, 31 ordered events, one suppressed repeat and two drops |
| 919 | Critical page 10 at `0x08029800` | Generation 3, fixed synthetic crash text, complete bank reconciliation before retirement |
| 920 | Observe after a shared cold restart, no flash write | Both cold copies match 919, generation 3 SCSI still selected, recovered crash text CRC matches and the observer leaves flash unchanged |

The observer runs the foreground settings selection and reads the selected
descriptor in SRAM. No USB connection or Windows enumeration is involved.
Its page 0 selector identifies the expected active settings slot and grants
no erase or program operation. The batch entry limits each command to one
blank 2 KiB destination and checks the queue counters internally. The host
independently predicts the complete bank from pristine stock and prior
decisions. Only writes advance that prediction. A retained synthetic
report tests the archive path without causing a processor fault. The
foreground continuity replay separately tests simultaneous arbitration.

For each operation the emulator changes the UID, grant, request copy,
payload, generation and address individually. A torn active slot must
stop either observation. For each write, inspect erase, first programmed
halfword and pre-marker snapshots. Stop a separate run at the first
halfword and reject both automatic resumption and a claim of completion.
An erased blank destination is indistinguishable from its preimage.
A partial archive or changed sibling must leave the report pending.
The cold observation must reject a lingering software reset cause.
Reset flags alone cannot establish that the operator removed power.

**Local results on 2026-12-30.** Both production and debug ARM runs
passed the five simulated HID sessions, 30 altered requests, two torn
slot controls, three interrupted runs and the archive sibling fault.
The original device-address template also passed its existing digest
check. Observed stack peaks were 2,280 bytes for the observer and
724 bytes for the writer out of 4,096 bytes, including reset entry.
These probes mask interrupts. Both production exports passed independent
offline comparisons against the planned bank bytes and observer fields.
The host suite passed 142 tests, including slow-probe disconnect before
reset. Physical timing and actual archive recovery remain open.

**Before connecting.** Obtain a new operator confirmation and read-only
preflight approval. Keep the existing direct Treedix setup, GND, SWCLK,
SWDIO and pin 15 to RESET, red insulated and enable, DFU and loopback
jumpers open. Leave GW USB, ribbon and drives disconnected. Check the
probe identity, board identity, stock execution, controller, protection,
reset history and two independent 256 KiB reads. Compare both with 915.
Use the original transfer settings for the throughput check. The paced
readback workaround has no write-path qualification.

The [host](maintenance_physical.py) budgets four full flash reads after
release, the 110 KiB scratch comparison, 40 KiB of guards and ten seconds
of overhead. It conservatively times connection through the initial stock
comparison as one full read. An estimate exceeding the 240-second reserve
stops before reset. The 600-second session limit and final reserve checks
still apply. Earlier full reads took about 48 seconds. Allow roughly
ten minutes per operation, plus preflight and the shared cold check.
A transport timeout stops the run regardless of projected throughput.

**Execution requires separate authorization.** Use a fresh supervised
session, pin reset and exact halted review per row. Check the prior
receipt and stock resumption before advancing. Preserve the decision,
independent before and after reads, completion and timing records.
For 917–919 require the warm reset history. Stop on an unexpected
change, missed deadline or lost packet. Preserve incomplete evidence
and request separate recovery review. Never retry a released grant.

**Cold boundary after verified 919 only.** Close the debugger session,
save PC work, safely eject DAPLINK and its parent and verify release.
Disconnect debugger USB first, wait for LEDs out, switch off GW power
and leave both dark for at least 30 seconds. Restore GW power first.
Check its LED before reconnecting debugger USB. Keep signal wiring
unchanged. Allow two minutes to settle, check the probe and obtain
two independent cold reads against 919 before requesting 920. Do not
interrupt a live erase or program. No elevation is expected.

### Physical durability qualification from 915

2026-12-30 UTC · #27/#67 and #28/#68 · MW-LOG-01/02, MW-CFG-01/02,
MW-SEC-01. Measured on the same V4.1 with stock 1.6, Windows,
direct Treedix 0259 at 100 kHz, independent GW supply and RESET.
No GW USB, floppy ribbon or drives. Revision
`959be7dbfce58b766677aa9e6d0c24e7ec281081` passed the five hosted
workflows and four managed CodeQL analyses. Both 24,268-byte SRAM
templates matched the pinned digests. Private evidence includes the
exact one-use decisions, bank pairs and separate interrupted sessions.

Both stock preflights matched 915 and took 48.17 seconds each.
The first 916 reset catch added the software cause to the existing pin
and power flags (0x0C000000 to 0x1C000000). The host stopped before
proposal, SRAM placement or release. A separately approved recovery
verified 915 three times before a pin reset and twice around stock
resume. A fresh 916 then passed with unchanged warm flags. The active
generation was 3, settings CRC 0x9D2F1EB3, subclass 0x06 and crash
snapshot empty. Both complete banks matched 915. This observes firmware
selection and descriptor generation while detached.

| Operation | Only changed store page | Generation and decoded payload | Erase ticks | Halfwords programmed | Longest program ticks |
|---|---|---|---:|---:|---:|
| 917 | 9 | 2, 32 critical events | 333271 | 297 | 157 |
| 918 | 13 | 2, 31 routine events | 234585 | 288 | 157 |
| 919 | 10 | 3, synthetic crash archive | 234537 | 107 | 157 |

At 18 ticks per microsecond, measured erases took 13.03–18.52 ms
and the maximum program interval was 8.73 microseconds rounded up.
The probe checked two drops per batch and one suppressed routine repeat
internally. Host decoding independently verified every retained event,
its sequence and timestamp. The archive was a fixed synthetic report.
No deliberate supply interruption during a write was attempted.

**917 lost completion reply.** The first status poll observed execution.
A later SWD transfer failed. The original incomplete record stayed
unchanged and the operation was never replayed. Two debug port readings
showed 0xF0000000. A separately approved read-only diagnostic required
that exact stable value, checked MEM-AP identity, then required
0xF0000040 before memory reads. The first CPU status was 0x02030003
with reset catch armed, unchanged warm flags and a locked, idle bank.
The 917 completion report, consumed token and two independent full reads
matched the approved postimage. A separate recovery verified three more
matches before its single pin reset and two around stock resume.

For 918 and 919 the private Windows harness delayed the first status
poll by 100 ms inside the same three-second deadline. Both returned
ordinary completion evidence and passed full stock checks. The timing
change is a candidate mitigation. The transfer failure cause remains
unconfirmed. The committed transfer code still uses the original timing.

**Power removal.** The operator safely removed the debugger, powered
both boards off for at least 30 seconds, then powered GW first and
reconnected the debugger. Following 121 seconds of settling, both
independent 256 KiB reads matched 919 byte for byte. The initial CPU
reset indication was present on the first read. Both cause registers
were 0x0C000000. Independent decoding found both settings slots, both
original journal records, all 63 new events and the exact synthetic
archive, with 48 erased storage pages. Only pages 9, 13 and 10 differed
from 915. Flash persistence passed.

**920 stopped before launch.** The first reset catch after cold
readback again changed 0x0C000000 to 0x1C000000. No proposal, SRAM
placement or release occurred. The separately authorized recovery
matched the complete 919 bank three times before its single pin reset
and twice around stock resume. Stock was running at disconnect from
the debug session. The physical cold foreground observation
remains open. The two occurrences establish reproducibility on this
setup. They do not determine the cause or justify accepting unexpected
flags. Investigate the boundary between the initial halt and the pin
pulse offline before another separately approved trial.

### Cold reset boundary and physical host checks

**2026-12-31 offline review for #67 and #68.** Four running-stock
samples from the two cold read pairs and both post-halt samples for
the first 916 and 920 showed 0x0C000000. Each first catch recorded
DHCSR 0x02030003 and CRM_CTRLSTS 0x1C000000. The other seven captures
(including all three recoveries) already had bit 28 set on entry.
They cannot tell us whether another software reset occurred.

For the V4.1 AT32F403A, the pinned RM 2.06 §§4.2.1 and 4.3.10
distinguish NRST from SWRSTF. System reset can preserve previous
causes. ES0002 revision 2.0.17 page 17 describes an explicit software
reset in a workaround for the low-speed external oscillator. The v1.6
stock sources have no matching reset-cause branch. The host arms
vector catch and uses [DAP_SWJ_Pins](https://arm-software.github.io/CMSIS_5/develop/DAP/html/group__DAP__SWJ__Pins.html)
to control NRST. Its pre-launch debug writes exclude AIRCR. Neither
stopped attempt reached SRAM transfer. The captures bracket the
change between the halted sample and reset catch. They cannot
distinguish probe behavior, reset circuitry and silicon behavior.

The physical launcher now saves CRM_CTRLSTS while running, after
halt, after arming catch and after requesting NRST high before the
pulse. Any changed sample stops the sequence. No memory access occurs
with NRST held low. Keep the first DHCSR sample after release since
reading it consumes the reset indication. Live verification requires
all samples. Offline review still accepts complete older records
that predate the three extra samples. The simulated 919 bank rejects
a warm start and a new software flag at each later boundary before
proposal or upload. No cause clear or broader acceptance is allowed.

The original throughput check ran after halt. It never tripped on
this bench run. Physical sessions now time the running stock check
and apply the 240-second reserve before halt. A simulated 80-second
preflight refused with debug power released, CPU running and no
debug write, pulse or SRAM transfer. The 49.1-second estimate fits.
The session limit remains 600 seconds.

The physical completion poll now waits 100 ms once after release,
inside the existing three-second window. The temporary host used for
918 and 919 recorded 100.39 and 100.36 ms respectively. Both passed.
This reduces possible overlap with reset. The cause of the lost 917
reply remains uncertain. Subsequent running polls retain 10 ms
spacing. An expired wait skips polling and a transport error stops
the session without retry.

Offline checks passed all 146 engineering tests and both ARM profiles.
The rebuilt observer and batch images matched the bench bytes exactly.
Measured emulator stack peaks stayed at 2,280 and 724 bytes respectively.
Replaying the two recorded transitions with the observer image and
reconstructed banks stopped before approval. Keeping 0x0C000000 in
both controls reached review, where the model withheld approval.
Neither control transferred a payload. These checks do not establish
the cause of the physical change.

### Cold reset characterization on the V4.1

**2026-12-31 at 767a9d8, #67 and #68.** Two independent running
stock reads matched the 256 KiB 919 bank in 48.16 and 48.18 s.
The operator safely removed the directly connected Treedix, unplugged
debugger USB first and powered both boards down for at least 30 s.
After GW power, debugger reconnection and two minutes of settling,
two new sessions matched in 48.16 and 48.15 s. The cause register
changed from 0x1C000000 warm to 0x0C000000 cold. Independent decoding
confirmed generation 3 SCSI and generation 2 UFI settings, 32 critical
and 31 routine batch events, the synthetic crash text and 48 erased
storage pages. No GW USB, drives or ribbon were attached.

A separate host diagnostic repeated the full comparison and used the
committed reset checkpoints without a payload. The following samples
are raw CRM_CTRLSTS values (AT32F403A RM 2.06 §4.3.10).

| Boundary | Flags |
| --- | --- |
| Running stock | 0x0C000000 |
| CPU halted | 0x0C000000 |
| Reset vector catch armed | 0x0C000000 |
| First NRST high request returned | 0x1C000000 |

The host stopped before requesting NRST low. It issued only the initial
[SWJ Pins](https://arm-software.github.io/CMSIS_5/develop/DAP/html/group__DAP__SWJ__Pins.html)
high request (command 0x10, output and mask 0x80, wait 10,000 µs).
The fresh diagnostic session preserved first DHCSR 0x02030003,
verified the stock reset PC and SP, reset clock, unchanged warm flags,
locked idle controller and a full 919 match. A reset occurred in the
interval containing the high request. These observations cannot identify
the internal behavior of the Treedix firmware or the electrical waveform.
A high readback cannot exclude a transient. Keep the refusal intact.

The expected sequence was release high, assert low for 50 ms, then
release high. The 10 ms wait field limits stabilization time. The
AT32F403A datasheet 2.04 §5.3.12 identifies an active-low NRST input.
NRSTF was already set at cold startup. It cannot distinguish another
pin assertion. SWRSTF was clear and became set before the intended low.
Do not infer that the requested high level itself generated a software
reset or that the proprietary probe executed a particular instruction.

After separate approval and offline fault tests, a fresh recovery
session matched the complete 919 bank three times before one recovery
pin reset. History stayed 0x1C000000 at the stock reset catch. Two
more full comparisons around resume passed, stock was running and
the debugger session closed. No SRAM payload or flash operation ran.

### Monitor, explicit release and low-first comparison

**2026-12-31, #67 and #68, host revision e974a44.** The private
reset-only harness used the directly connected Treedix 0259 and V4.1
with the same four leads. GW USB and physical drives stayed disconnected.
Both warm reads and two independent 256 KiB reads after each of two
cold cycles matched 919. Each cold cycle included at least 30 s off
and 120 s of settling. Both cold histories began at 0x0C000000.
Each trial repeated the full comparison before halt, armed vector
catch and verified an unchanged halt for 100 ms before any pin command.
No SRAM payload or flash operation ran.

| Trial and command | Pin input | First DHCSR after wait | CRM_CTRLSTS | Result |
| --- | --- | --- | --- | --- |
| A, monitor only | 0x8F | 0x00030003 | 0x0C000000 | Same halted PC |
| A, explicit high | 0x8F | 0x02030003 | 0x1C000000 | Stock vector catch, SWRSTF set |
| B, low first then high | 0x0F then 0x8F | 0x02030003 | 0x0C000000 | Stock vector catch, SWRSTF clear |

[SWJ Pins](https://arm-software.github.io/CMSIS_5/develop/DAP/html/group__DAP__SWJ__Pins.html)
uses bit 7 for NRST. Monitor used output 0x80, select 0 and wait 0.
Explicit high used output and select 0x80 and a 10,000 µs stabilization
timeout. Trial A never commanded low during characterization. Trial B
skipped both earlier commands and selected NRST low for 50 ms before
release in a cleanup path. Both outputs used the same timeout.
There was no SWD traffic during the low hold. The host sampled CPU
status and flags 100 ms after each command or completed pulse.

The verified GW_V41_231112 schematic connects J2 pin 8 to U2 pin 7
with C4 (100 nF) to ground. AT32F403A datasheet 2.04 §5.3.12 table 37
specifies low pulses through 33.3 µs as inactive and from 66.7 µs
as active. The 20 µs figure in RM §4.2.1 figure 4-2 refers to the
pulse generator. The [RM 2.07](https://www.arterychip.com/download/RM/RM_AT32F403A_407_V2.07_EN.pdf#page=59)
also distinguishes pin and software reset. Use the pinned RM 2.06
§4.3.10 for the flags. Neither the returned high level nor C4 rules
out a transient. The comparison identifies a command sequence that
avoided the extra flag on this setup. It cannot identify the probe
firmware action or the electrical waveform.

Both separately approved recoveries verified three full 919 matches
before the recovery reset and two around stock resume. Trial A used
the prior recovery sequence with warm flags. Trial B repeated low
first, caught the stock vector and preserved 0x0C000000 a second
time. These two low-first pulses shared one cold start. Both sessions
closed with stock running. These comparisons used a separate diagnostic launcher.

### Low-first integration and cold archive observation

2026-12-31 UTC · #67 and #68 · Operation 921 passed. Operation 920
remains retired. The shared launcher now checks for a stable halt and
unchanged reset history 100 ms after arming reset catch. It records
`pre-assert.bin` without driving NRST high. Its first output asserts
low for 50 ms. It checks both levels and attempts release even if the
low reply is lost. It preserves the first DHCSR sample after release.

The host tests covered deadlines, lost replies, wrong pin levels and
stale reset evidence. Both ARM profiles passed replay. A packet model
exercised the approval and completion checks before the physical run.

The V4.1 stayed externally powered after trial B and its recovery.
Stock ran between resets. The direct Treedix connection and orange
pin 15 lead stayed in place with GW USB and drives disconnected.
This operation shares trial B's cold start. Two fresh independent
256 KiB reads took 48.17 seconds each and matched 919 and the earlier
cold captures. Reset history stayed at 0x0C000000 while running,
halted, catch armed, immediately before assertion and after the
low-first pulse. The stock vector catch returned DHCSR 0x02030003.

Independent verification bound the halted proposal to 919 and the
reviewed SRAM observer before release. The observer reported generation
3, SCSI subclass 0x06, settings CRC 0x9D2F1EB3 and synthetic crash text
CRC 0xE3B0038B. Both checksums matched the expected contents. This
checks firmware retrieval. It does not exercise a Windows file export
or induce a real crash.

The deliberate software reset then changed history to 0x1C000000.
Guard checks passed. Both pre-launch and both post-observation bank
captures matched 919 in full. Stock resumed and the debugger closed.
No flash operation was issued. The 63 added events, settings, archive
and 48 blank pages were preserved.

### Proposed shared evidence run after separate approvals

Keep drives and physical media out. Group readback and restart evidence
for [#27](https://github.com/Jaegermeiste/mountweazle-firmware/issues/27)
and [#28](https://github.com/Jaegermeiste/mountweazle-firmware/issues/28).
Keep each write independently authorized and bounded. Do not reconnect
USB during detached maintenance. The following are pass conditions,
not instructions to start a trial.

| Evidence | Required observation |
|---|---|
| Before and after each authorized operation | Record board, build, exact page, reset cause, protection, old generation and full private readback digest. Once idle, compare every byte outside that page, verify body, CRC and final marker independently, and record busy intervals and watchdog outcome. No unexpected change, automatic replay or unlock on rejection. |
| Journal and retained fault | Recover known critical and routine records in order. Check batching, priority, counters and archive retirement only after verified persistence. Distinguish a warm retained report from a cold read of an archived record. RAM alone is lost on power removal. |
| Configuration | Reject malformed, incomplete and stale sets without changing active settings. Check a valid replacement stays inactive until startup. Verify restored values at a new local generation. A queued rejected event must return busy without taking ownership. |
| Shared restart | Independently recover both settings slots and both rings from the same baseline. Verify the expected complete settings set and journal history. A watchdog or uncertain reset must inhibit a subsequent write. Retain old and new hashes and cause flags before any retry. |
| Diagnostic integration | Compare active settings, event and crash snapshots with the recovered records. Exercise safe FAT corruption and interrupted regeneration on disposable staging. Verify the repair event, protected files, errors, provenance and CDC fallback. Account for intentional new events separately from preserved history. |

Use the [test plan record](../TEST_PLAN.md) for each row, including
test IDs, operator, exact SHA, toolchain, OS, expected and observed
results, redacted logs and disposition. Keep dumps outside Git. A
failure or unexplained delta stops the run. No speculative recovery
write or automatic retry is part of this plan.

### Local guide and evidence review

2026-12-27 UTC · #69 and #70 · Firmware baseline `5f262c4`, wiki base
`ded6bc0`. The local Understanding-settings, Settings-help and
Settings-backups drafts cover all 17 distinct configuration messages
and eight visibility, presentation and subclass values. The local page
links, Home and sidebar entries resolve and all four SVGs parse.
Draft set SHA-256 (sorted relative paths, each followed by a zero byte
and the binary SHA-256 of the file) is
`a55c06a951857d87dd250f0d344170fb7e368ce1f92eefae9dc0193fd20a1b65`.
The drafts remain unpublished.

For the offline walkthrough, complete the drive A example with schema 2,
unit 0, instance left and a synthetic bench profile (12 ms, range 8–20).
Debug and release host libraries accepted the three defaults (Letterless,
Floppy, SCSI). Across 18 combinations, all 12 valid ones passed and the
six UFI combinations with Generic or Auto returned Unsupported. Both
guide pages now explain this restriction. Missing profile and duplicate
presentation were rejected. Export during an uncommitted edit returned
generation 1 (Generic). After commit, generation 2 selected Floppy.
Verification refused a damaged backup and same-controller restore
refused a different synthetic board ID. Restoring the original backup
at generation 3 selected Generic again.

For each generation, assemble a diagnostic volume using the selected
payload, synthetic boot ID (generation + 6) and fixed version text.
Read the directory entries before and after regeneration. ACTIVE.INI
matched the selected bytes and parsed back to the recovered settings.
REPORTS/SNAPSHOT.BIN matched the boot and generation, VERSION.TXT
matched the fixture and CONFIG.ERR showed the duplicate only in the
first snapshot. The host harness supplied these report inputs. The
test checks the generated files, leaving target collection and
persistence open.

The [host regression](../../../mountweazle/crates/core/tests/settings_walkthrough.rs)
uses the real replacement planner for both the edit and the restore.
Run `cargo test --frozen --test settings_walkthrough` from
`mountweazle/crates/core`. Each transition checks 1,024 prefixes before
the marker and the fully committed result. For each state the test
compares the recovered generation, backup and diagnostic files before
and after regeneration. Reset points model completed halfword writes
in an erased destination. Interrupted erases and supply behavior still
need separate evidence.

At sign-off check the actual build's
defaults, error text and restore behavior, then record the approved wiki
revision.

All 15 M1 rows in [traceability](../TRACEABILITY.csv) occur once in the
table above. To finish the review, tie T-DIAG-02 and T-DIAG-05 to the
selected generation and recovered snapshot, record the #67 and #68
results separately and list untested power-loss cases for #71.

**2026-12-30 recheck at `05fdd9c`.** The wiki base remains `ded6bc0`.
The digest above covers the three drafts and four SVGs. All 17 settings
messages still match. The guide links and SVGs resolve locally, including
navigation from Home and the sidebar. The guide still needs the supported
way to access a letterless volume, apply an edit and perform backup or
restore. The host test cannot supply those user actions. No publication.

### Closure order

The [owner decision](#owner-acceptance) supersedes the planning checklist.
#67 and #68 supplied the evidence for #27 and #28, followed by #26 and
#29. The guide and evidence reviews feed #71 and the exit gate in #11.

## Historical bench plan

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
