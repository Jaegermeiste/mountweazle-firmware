# M1 journal, diagnostic storage and synthetic USB integration

Local engineering evidence on development commit `dba205987696790ccf718b8dabd2bff0e5f2375a`. M1 remains open. ARM GCC 14.2.1 and Rust 1.100.1. The standalone probes use temporary application builds and simulated devices.

## Storage and transport

| Work item | Host evidence | Outstanding qualification |
|---|---|---|
| #27, MW-LOG-01/02, ADR-015 | Filtered critical and routine events enter disjoint page pools. One controller serializes operations. A two-page critical and four-page routine fixture admitted one critical and 128 routine events across alternating sparse and burst workloads. Routine overflow discarded 48. The 32 routine batches required 28 erases, seven per routine page. The critical event survived with zero critical erases. | Collect per-class event rates, batch sizes, drops, erase counts, power-loss patterns and service intervals under representative workloads before selecting physical page counts, offsets or retention claims. |
| #26, MW-DIAG-01–05, ADR-004/011 | A 26-sector FAT12 partition exposes stable generated reports and writable staging. The workspace reserves eight sectors for data plus one FAT and one directory sector. Tests reject protected changes, duplicate names, loops, cross-links and invalid chains. The anonymous two-bank store uses three 2 KiB pages per bank. Each of 6,144 pre-completion programming cuts preserves the prior generation. Corrupt banks trigger regeneration. | Verify actual Windows file operations, host caching and reset behavior, target stack use, persistent placement and physical recovery. |
| #28, MW-CFG-01/02, ADR-012 | Configuration and separate profiles survive a temporary-file rename and assemble through the existing validator from one FAT snapshot. Explicit STATUS submission binds content length, CRC, boot and settings generation to a request ID. Receipts reject stale or duplicate requests. | Qualify end-to-end import on the target and host. The exercised command is read-only. |
| #24/#29, MW-USB-01/02, MW-SCSI-01, MW-SEC-01, ADR-002/004/018 | The shared SCSI planner serves a sparse diagnostic GPT LUN and two optional generated, write-protected 1.44 MB and 720 KB floppy LUNs over one synthetic BOT pair. Fixtures exercise per-LUN sense, write protection, reads, failed staging and residue. | Native class/bulk wiring, command coverage, Windows binding, A:/B:, multi-LUN classification and physical ownership. |
| #25/#27, MW-USB-03/05, ADR-004/015 | The SRAM probe handles default-map EP0 RESET/CTR/SETUP, delayed address assignment, packet-memory access and bounded control transfers. The mixed register harness runs with other endpoints quiescent. Negative link controls reject flash dependencies. | Measure on-chip reset, endpoint toggles, concurrent bulk traffic, latency, watchdog and sustained throughput. |

[Journal workload tests](../../../mountweazle/crates/core/tests/journal_pools.rs) · [FAT fixtures](../../../mountweazle/crates/core/tests/diagnostic_fat.rs) · [Bank fault injection](../../../mountweazle/crates/core/tests/diagnostic_store.rs) · [Transport tests](../../../mountweazle/crates/core/tests/synthetic_scsi.rs) · [Owner retention decision](https://github.com/Jaegermeiste/mountweazle-firmware/issues/27#issuecomment-7726650440)

## Independent image checks

The sparse disk has 8,192 sectors, a protective MBR, primary and backup GPTs, and a Microsoft basic-data partition at 1 MiB. Both policies passed header and table CRC checks, Linux GPT verification and FAT12 identification. The default sets GPT bit 63 to request suppression of automatic drive-letter assignment. The opt-in clears it. Each new file uses fresh GUIDs. These two fixed VHD hashes identify specific fixtures. [UEFI GPT format](https://uefi.org/specs/UEFI/2.11/05_GUID_Partition_Table_Format.html) · [Microsoft GPT attributes](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-partition_information_gpt)

| Local fixture under the ignored session directory | SHA-256 |
|---|---|
| diagnostic-letterless-3/diagnostic.vhd | 2908a372922364d71fad65d73ce0a426538118c7278610ed3f324ef71a918ef3 |
| win15-auto/diagnostic.vhd | 854831b9b290e6295f62bb260d0d0f616aa90f287c548401e4994ee1c68f19a6 |

On 2026-12-15 the elevated, read-only Windows 11 test at 8245828 (build 10.0.26300.0) identified FAT, read STATUS.TXT by volume GUID and detached both fixtures. The default received no letter. The opt-in received G:. Both labels were blank. The previous diagnostic-auto-3 file (db49a58c…) had bit 63 set in both tables and failed the opt-in check. Regenerating with `--auto-letter` and checking both tables produced the corrected image above. Independent Windows Server 2025 runs generated fresh images and observed no letter and E: respectively. USB binding, writable behavior and recovery remain open. [Windows 11 evidence](https://github.com/Jaegermeiste/mountweazle-firmware/issues/26#issuecomment-7743363624) · [Hosted runs](https://github.com/Jaegermeiste/mountweazle-firmware/issues/26#issuecomment-7743151512)

The native PID remains unassigned. [Windows fixture](../../../mountweazle/probes/diagnostic-volume/check_windows.ps1) · [Identifier application](https://github.com/pidcodes/pidcodes.github.com/pull/1457)

## Link measurements and reproduction

| Isolated ARM link | Production | Debug |
|---|---:|---:|
| SRAM execution window | 1,904 B | 1,904 B |
| Window probe static SRAM | 8,688 B | 8,816 B |
| Ordinary release Rust services, flash required against 49,152 B guard | 53,852 B | 55,472 B |
| Size-optimized Rust services with fat LTO, flash used | 37,912 B | 39,528 B |
| Size-optimized retained services, static SRAM used of 32,768 B | 26,936 B | 27,064 B |
| Remaining flash / SRAM | 11,240 / 5,832 B | 9,624 / 5,704 B |

The window alone adds 1,456 B of flash load and 2,416 B of static SRAM versus stock. The combined probe retains seven operational roots and reserves 18,248 B for model state and scratch. The C debug link uses size-optimized Rust. Runtime stack peaks, full integration, physical throughput and flash endurance remain unmeasured. [Combined footprint](../../../mountweazle/probes/diagnostic-volume/footprint.rs)

From the core crate run `cargo fmt -- --check`, `cargo clippy --frozen --all-targets -- -D warnings`, `cargo test --frozen` and its release variant, then `cargo build --frozen --target thumbv7em-none-eabi` in debug and release. Sixty core tests passed in each host profile. From repository root run the following with the pinned tools available.

```sh
PATH="$PWD/.venv/bin:$PATH" python3 -B mountweazle/probes/journal-sram/probe_window.py
python3 -B mountweazle/probes/diagnostic-volume/image.py /tmp/mw-letterless-new
python3 -B mountweazle/probes/diagnostic-volume/image.py /tmp/mw-auto-new --auto-letter
```

The probe also passed two Rust EP0 host tests and the mixed-language synthetic harness. Use fresh output directories for image tests. After identifier approval, the next USB qualification step requires a separately authorized synthetic-media bench run. Field retention sizing additionally requires representative workload measurements.

## Diagnostic volume label and USB presentation

2026-12-21 · #24–26 · MW-DIAG-02/05, T-DIAG-02, ADR-004/011.
The [private USB comparison](STOCK_BENCH.md#diagnostic-removable-bit-comparison)
preceded this label change. Both trials showed a blank Windows label.
Keep fixed media for the diagnostic LUN and removable media for floppies.
The FAT name is independent of GPT letter assignment and USB identity.

The generated FAT12 root now carries one protected `MOUNTWEAZLE` volume
entry matching the existing boot field. Its 11 ASCII bytes use the full
[FAT name allowance](https://manpages.debian.org/bookworm/dosfstools/fatlabel.8.en.html).
The label is regenerated on mount without a separate settings write.
The partition remains 26 sectors. Four of 16 directory entries are
protected, leaving 12 for staging including CONFIG.INI and COMMAND.INI.
Host attempts to rename, delete or duplicate the label are rejected.

Staging banks retain their previous file offsets. A saved root using the
old final slot or containing an extra label returns IncompatibleDirectory
before importing sectors. Preserve such a bank for review. Do not silently
truncate, regenerate or activate it.

Offline verification covered both GPT policies with valid, rejected,
broken-chain and lost-seal fixtures. Linux blkid reported MOUNTWEAZLE in
both label fields on all eight. With the fixed trial GUIDs, comparison of
all 4 MiB found only the inserted directory entry and shifted file entries.
The Windows VHD check now requires the exact name. See the [subsequent Windows
USB trials](STOCK_BENCH.md#diagnostic-usb-reconnection-and-automatic-letters).
macOS display remains unverified.

The ARM emulator and retained-service link comparison against aee91e0
passed. With size optimization s and compact memory helpers, production
flash grew from 43,976 to 44,064 bytes and debug from 45,584 to 45,672
bytes (+88 each). Static SRAM stayed at 19,880 and 20,008 bytes
respectively. The noncompact z debug probe still exceeds the stock
49,152-byte envelope (49,740 to 49,900 bytes) and uses the guarded
growth link. These are linked probes, not deployable releases.

## Hosted Windows label verification

2026-12-21 · #26 · T-DIAG-02. The [Windows VHD job at 38964f0](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50890241059/job/157084340412)
confirmed MOUNTWEAZLE in all eight attachments. Valid, rejected,
broken-chain and lost-seal fixtures each stayed letterless by default
and received E: with automatic assignment enabled. The earlier
[588ccae job](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50889750053/job/157082631647)
gave the same result. Dispatch m0-link.yml explicitly for this coverage.
The push event skips the Windows job. The follow-up commit relocated
the unchanged diagnostic FAT duplicate guard in the coverage review
from line 368 to 399. All six runs on the corrected revision passed.

## Attachment policy and protected metadata

2026-12-21 · #24–28 · MW-DIAG-02/03/04, MW-CFG-01/02 · ADR-004/011/012/018.
Composite::plan_diagnostics freezes the recovered settings generation and
layout before endpoint configuration. Disabled storage selects a 75-byte
CDC-only configuration instead of the 98-byte composite configuration.
Configuration rejects stale recovery intent. Only an acknowledged RECOVER
reply followed by a safe drain permits the temporary override. The saved
disabled policy remains intact. Invalid settings preserve diagnostic
access and expose the recovery result.

Host tests cover fragmented commands, missed acknowledgements, repeated
resets, busy endpoints, invalid identifiers and conflicting generations.
Three simulated slot replacements exercise default, automatic letter,
disabled and back to default. Before marker commit each interrupted
program retains the prior policy. A fresh owner recovers the new layout
after commit. This does not qualify physical flash writes.

The FAT checker tolerates only last-access date differences on generated
regular files and discards them when copying writable entries. Tests
perturb every byte of the four fixed root entries and the REPORTS sector.
See the [live trials](STOCK_BENCH.md#disabled-storage-recovery-and-disposable-windows-saves)
for fixture boundaries and Windows observations.

Against b675a44 the compact s retained-service probes grew by 32 bytes
to 44,096 production and 45,704 debug. Static SRAM stayed at 19,880 and
20,008 bytes. Keeping settings field dispatch and FAT12 link decoding out
of line reduced the noncompact s debug PMA comparison from 49,344 to
49,152 bytes, exactly the stock limit. Compact s debug PMA uses 46,088.
Keep the compact path for further integration. The noncompact z debug
comparison still requires the existing growth link (50,052 bytes).
No linker limit or coverage threshold changed.

## Cold regeneration after FAT corruption

2026-12-21 · #26, #11 · MW-DIAG-04 / T-DIAG-04, ADR-011, MW-SEC-01.
The offline regression suite exercises the production Rust recovery
functions at 0af803b with fresh host objects representing cold starts.
Run from the repository root with Rust 1.100.1:

```sh
cargo test --manifest-path mountweazle/crates/core/Cargo.toml --frozen --test m1_boundaries regeneration
```

| Injected state | Observed result |
|---|---|
| Valid seal, broken CONFIG.INI chain (free, protected status, loop, cross-link to COMMAND.INI, unterminated, protected directory, reserved, bad or premature end), or a separate orphan allocation | All ten mounts returned RebuiltDirectory(1) and emitted DirectoryRebuilt once. |
| Generation 2 sealed with a loop, generation 1 still readable | RebuiltDirectory(2). The previous command stayed absent. |
| Newer FAT damaged after sealing | Selected the valid generation 1 bank and recovered the exact 513-byte staged file. |
| Both FAT checksums invalid | RebuiltAfterLoss with one StagingLost event. The model explicitly supplied erased staging banks for the next save. |

Each rebuild matched all 26 sectors of a newly generated volume, cleared
CONFIG.INI and COMMAND.INI, then survived a verified replacement and second
cold mount. Independent settings generation 42 and event page generation 19
remained byte-identical. The parser recovered the configured drive, and
ACTIVE.INI and EVENTS.LOG matched the original settings and decoded history.
Host sector writes reached only disposable staging. Recovery emitted a
runtime event and performed no command submission.

All three tests passed in debug, release and Valgrind 3.26.0. Memcheck
reported zero errors and no definite or indirect leaks. The single 64-byte
possible loss in Rust thread initialization matched a one-test control.
The full suite recorded 371 test executions and 99.43% core line coverage.
Only tests and evidence changed, so firmware budgets remain unchanged.
These checks model independent stores and reset. Physical erase isolation,
power interruption, persistent event delivery and Windows remount after
corruption remain unqualified. Keep #26 open.

## Interrupted regeneration and replacement

2026-12-21 · #26 / #11, MW-DIAG-04, T-DIAG-04, ADR-011, MW-SEC-01.
Host extension to the regeneration suite above, based on d607dd7.
A sealed generation 2 with a FAT loop superseded readable generation 1
containing a staged command. The harness rebuilt the volume and simulated
writing generation 3 into the inactive generation 1 bank, erasing its
seal page first. It recreated the mount after each of three page erases,
6,142 body bytes and two marker bytes (6,147 checks). The torn marker
failed independent readback. Only the final byte made generation 3
selectable. Every preceding mount rebuilt from generation 2.

Every restart compared all 26 sectors with the clean volume, including
settings and event history, and checked both input files were empty.
The independent records matched their original committed bytes. These
byte boundaries model interruptions, without claiming actual erase order,
programming granularity or brownout behavior on silicon. All four focused
tests passed. The full host run passed 373 test executions, with 99.43%
core line coverage. No shipping firmware or linker settings changed.

## Frozen editor replay

2026-12-21 · #26 / #28 · MW-DIAG-03/04, MW-SEC-01, ADR-011.
The host-only diagnostic_partition example at 6341f38 plus this change
accepts the editor scenario. Supply the same synthetic GPT identifiers
and letter policy as the original valid image. Feed exactly ten 512-byte
partition-relative sectors in order (1, 2, 8 through 15) from a frozen
fixture on stdin. Never select a physical disk. The output is a synthetic
4 MiB image on stdout. Reproduce the automated cases with:

```sh
cd mountweazle/crates/core
cargo test --frozen --example diagnostic_partition
cargo test --frozen --test diagnostic_fat
```

The replay checks protected sectors before import, normalizes the frozen
copy, verifies a replacement bank before and after its commit marker,
mounts generation 2 into fresh memory and validates the separate config
and profile. The [Notepad capture](STOCK_BENCH.md#explorer-and-notepad-cold-replay)
produced a 5 ms candidate. Against the original 4 MiB image only the
edited digit and ten timestamp bytes differed. The final local replay
matched the Windows-tested recovered image byte for byte (SHA-256
`6e71a09bd6d9b87d70fc00c3792ee848baac50f044f2df07fc4209c6ad73c599`).

The fixture admits CONFIG.INI, BENCH.INI and COMMAND.INI as staged files.
It never dispatches a command. Scratch writes are bounded during editing.
Unknown live entries reject sealing. The only subdirectory exception
matches the observed terminal Windows directory, its two dot entries,
IndexerVolumeGuid and WPSettings.dat, including short aliases, long names,
checksums, attributes, sizes and three distinct single-cluster chains.
After temporarily excluding those allocations the remaining chains must
validate. On failure the original links and directory remain intact.
On success the helper clears unused clusters, deleted names, trailing
directory bytes and file slack. Nothing is discarded on a live mount.
The helper currently runs only on the isolated replay path.

The Linux host suite passed 381 test executions with 99.45% core line
coverage. Regressions include protected writes, malformed names, shared
clusters, invalid parents, unknown files and noncontiguous file tails.
These cases do not establish general FAT or editor compatibility.

### Metadata compatibility experiments

Keep placeholders experimental. Compare an empty prebuilt directory,
matching synthetic children and bounded disposable writes against this
baseline. Record host retries, write errors, free clusters, rename/save,
safe eject and hashes. A zero-length file cannot represent a directory.
Windows [does not honor the read-only attribute for directories](https://learn.microsoft.com/en-us/windows/desktop/FileIO/file-attribute-constants).
Controller protection must account for mixed updates within one sector.
Collect disposable captures before adding rules for Thumbs.db,
[Finder metadata](https://support.apple.com/en-lamr/102064) or
[desktop trash](https://specifications.freedesktop.org/trash/latest/).
Do not silently discard unknown user files or generalize this behavior
to floppy data.

## Protected multi-sector writes in RAM

2026-12-23 UTC · #24/#26 · MW-DIAG-03, ADR-004/011 · local work on
`081e1de6bfaafe4d050a26333036f77a7689205e`. Partial T-DIAG-03 evidence.

The shared [disk adapter](../../../mountweazle/crates/core/src/diagnostic_disk.rs)
accepts absolute disk byte offsets. Before arming a nonempty data phase,
`Layout::write_start` checks sector alignment, arithmetic and both ends
of the GPT partition range. The host BOT harness keeps the original
offset until the complete payload arrives. `Layout::write_ram` then
borrows that payload, validates every sector under exclusive volume
ownership and applies the batch without allocating a second buffer.
Callers must still bound their receive buffer and verify the durable
checkpoint before reporting persistent success.

The [disk tests](../../../mountweazle/crates/core/tests/diagnostic_disk.rs)
cover a protected report after a writable sector, truncated input,
overflow, both partition edges and a valid two-sector replacement.
The [BOT replay](../../../mountweazle/crates/core/tests/synthetic_scsi.rs)
resets before each of 16 packets in a two-sector replacement. At every
cut the mounted data and both simulated banks matched the previous
commit. A fresh complete write then replaced both sectors.

Run `bash mountweazle/quality/rust.sh check` with the project formatter
environment. This is host evidence. The split ARM diagnostic interface
remains read-only. A bounded receive buffer, reset handling in the ARM
adapter and live editor qualification remain open. No new static buffer,
flash operation or physical disk access is required by this change.

## Bounded ARM diagnostic staging

2026-12-23 UTC · #24/#25/#26 · MW-DIAG-03, MW-USB-03, ADR-004/011.
Partial T-DIAG-03 evidence on development base
`ac6ad1d076f163f572d141b587f4795eb2663d09`. Synthetic Thumb execution only.

The [link matrix](../../../mountweazle/probes/journal-sram/probe_window.py)
adds a separate SCSI build with `split_probe`, `split_ram` and `split_diag`.
The existing read-only builds and writable-floppy control keep diagnostics
write-protected. In the new build, MODE SENSE(6/10) advertises writable
diagnostics. Only a complete, validated WRITE(10) of one or two sectors
can change RAM. Larger requests fail before data OUT. A host may submit
larger writes, so this limit needs live qualification before deployment.

The [adapter](../../../mountweazle/probes/usb-pma/split_scratch.rs)
uses a 1,024-byte payload, disk offset and alignment padding in upper SRAM.
Each admitted transfer starts at byte zero. Class and bus resets retire
the transport, so residual bytes cannot be published by the next command.
A protected tail fails the entire request with full residue. A complete
RAM change survives loss of its status acknowledgement. This says nothing
about flash durability, power loss or activation of settings.

### Emulator results

Run `python3 -Bu mountweazle/probes/journal-sram/probe_window.py --emulate`
in the pinned emulator environment with `MW_STACK_REPORT` set to a fresh
output directory. The [replay](../../../mountweazle/probes/journal-sram/emulate_split.py)
passed on production and debug links.

- The foreground replay rejected GPT and partition crossings, excessive
  lengths and direction mismatches. It checked 0-, 1- and 63-byte short
  final packets, sense, residue and rejection of a protected second sector.
- Sixteen bus and sixteen diagnostic class resets coincident with OUT
  preserved the previous two sectors. Concurrent floppy and diagnostic
  writes retained distinct data across a reset before status acknowledgement
  while the host held a CDC reply.
- Modeled IRQ20 and endpoint registers drove a two-sector file write,
  FAT12 allocation, temporary file save, rename to CONFIG.INI and readback.
  Generated report access dates were accepted and discarded. These
  synthetic file bytes exercise storage only. No settings were applied.

| Measurement in bytes | Production | Debug |
|---|---:|---:|
| Published writable floppy link at ac6ad1d | 85,184 | 86,792 |
| Writable floppy control with shared changes | 86,008 | 87,616 |
| Diagnostic RAM link | 87,056 | 88,664 |
| Free in 128 KiB growth link | 44,016 | 42,408 |
| Lower static RAM | 21,128 | 21,256 |
| Upper buffer use of 32,768 | 31,976 | 31,976 |
| Startup stack peak of 4,096 | 1,776 | 1,776 |
| Integrated service stack peak of 4,096 | 1,012 | 1,012 |

The initial report-directory echo required 18,438 modeled instructions.
Validate the whole batch once under an exclusive borrow, preserve fixed
directory bounds through inlining and normalize permitted access dates
only in scratch entries. The measured maximum across the final IRQ and
service replay was 7,985 of 8,192 instructions in both builds. The 207
instruction margin applies only to the exercised inputs. The emulator
measured eight bytes of handler stack excluding hardware exception frames.
No elapsed hardware timing or worst-case execution bound is implied.

The rebuilt baseline used the same compiler, stock input and link options.
The diagnostic build adds 1,872 linked bytes over the published writable
floppy link, including 1,048 beyond the new control. Upper SRAM increases
by 1,032 bytes, leaving 792. Lower static RAM is unchanged. The dormant
8 KiB service stays separate. No additional heap, PMA, endpoints, IRQs,
DMA channels, timers or persistent pages are allocated. The independent
48 KiB debug PMA comparison has only 80 bytes free, down from 224.
A local comparison using fixed-size slot parameters without forced
inlining left 168 bytes but required 9,522 instructions on the production
report echo and failed the service gate. Keep the passing implementation.

## Guarded ARM staging on Windows

Private SRAM build from `718115f` for #24, #25 and #26, with the test
USB identity and instrumentation. The 89,756-byte image left 8,548 bytes
in the 96 KiB loader window. The upper buffer occupied 31,976 bytes of
32 KiB before guards. The 21 loader checks and an emulated two-sector
create, rename, reset and readback passed before SWD upload. Full image
readback matched and the idle heartbeat advanced with no USB events.

Windows saw A: and B:, COM5 and a separate fixed 4 MiB GPT device
with a letterless 26-sector MOUNTWEAZLE FAT12 partition. All 13 generated
files matched. The host created EDIT.TMP by volume GUID, flushed 598 bytes,
read them back and renamed the file BENCH.INI. The trace included a
1,024-byte WRITE(10). The host rechecked the file and original hashes
before exposing only this volume through a temporary session mapping.

Notepad changed only `head_settle_ms=4` to `head_settle_ms=5`. All 598
bytes matched the expected result. The host removed the session mapping
before safe eject. After a five-second USB disconnect with the board
externally powered, both floppy letters, COM5 and the letterless volume
returned. The edited file and all 13 originals matched by volume GUID.
Reset indications advanced from two to four across the two connections.
The heartbeat advanced and stack and buffer guards remained intact.

Each first eject returned 23. Windows logged SearchIndexer.exe and each
normal retry succeeded with Search still running. No elevation, forced
dismount or repair was needed. This proves retention across a powered
USB reconnect only. No settings were activated. Corruption and
regeneration on the integrated build still need a fresh RAM fixture.

The running image matched in full before reset. Stock vectors, running
core, disabled debug and a separate stock preflight passed. Physical drives
remained disconnected and no flash was written.

## Integrated FAT repair on USB reset

MW-DIAG-04 / T-DIAG-04, #26, ADR-004 and ADR-011. Development base
`4985ec8`. Only the writable diagnostic probe invokes this check after
both transports drain and before reconfiguration. It reconstructs the
FAT12 header and the links for status, active settings and generated
reports from immutable snapshot lengths. A changed table triggers
`DiagnosticRestored`. The repair and full rebuild share one definition
of the generated links.

MW-SEC-01 boundary review. The caller supplies no address, path or
replacement link. Packed writes preserve adjacent staging nibbles.
A bus reset can arrive between directory and allocation writes. Preserve
the editor's eight clusters and directory, even if temporarily incomplete.
Reject invalid chains during candidate validation. Destructive regeneration
remains a separate decision at recovery of a frozen bank. This check
does not validate arbitrary directory damage or restore overwritten
editor data. No new commands, stored pages, heap, endpoints or interrupts.

* Host unit test flipped all 12 bits individually in each of 17 protected
  entries. All 204 cases restored the table, preserved staging and had
  no work on the next check. Existing cold recovery and interrupted
  publication tests remain distinct.
* `probe_window.py --emulate` ran the production and debug Thumb links.
  The emulator located the unique FAT in the split RAM reservation,
  changed four bytes and read the damage through BOT before reset.
  After reset the FAT, root and two staged sectors matched. The measured
  peak remained 7,985 instructions including IRQ service against 8,192.
  Stack peaks were 1,776 bytes at startup and 1,012 in service against
  4,096. The 31,976-byte upper buffer did not grow.
* Production and debug diagnostic growth links used 87,228 and 88,836
  bytes respectively. The separate 48 KiB debug PMA comparison has
  20 bytes free. This is a comparison link, not release headroom.
* The private guarded V4.1 build used 90,168 of 98,304 bytes. A local
  fault hook ran only in this test image after drain. It changed the
  media descriptor and cleared links 2, 3, 6, 15 and 22. Each reset had
  to report a repair followed by a clean second check before serving
  USB. The host cannot invoke the hook in repository builds. A separate
  clean control supplied all 26 reference sectors. The private emulator
  replay matched these sectors, passed 73 resets and retained the renamed
  two-sector file in a separate editor replay.
  A further replay interrupted a two-sector metadata write before each
  of the 16 OUT packets. Every reset injected the same damage. The
  previous complete 26-sector image survived every cut.

On Windows 11, the isolated board reported two resets on first connection
and four total after a powered physical USB reconnect. The fixture could
only enumerate after the repair and clean second pass on every reset.
Windows returned A:, B:, COM5 and the fixed letterless diagnostic volume.
All 13 reference hashes matched, including a 35-byte synthetic ACTIVE.INI
and a 33-byte synthetic EVENTS.LOG. Creating, flushing and renaming a
598-byte file by volume GUID added BENCH.INI. Host verification output
for all 14 files was identical before and after reconnect. Both initial
ejects returned 23 with SearchIndexer.exe events. Both normal retries
succeeded with no elevation or service change.

This covers the SRAM recovery subtask. The active settings and log are
independent test snapshots. Proving flash retention, activation and
power-fail behavior still depends on #27 and #28. The event is emitted to
the runtime logger, separate from the frozen EVENTS.LOG. This run did
not verify durable event delivery.

The running SRAM image matched in full before reset. Stock vectors,
running core, disabled debug and a second stock preflight passed.
No flash writes or physical drive access occurred. The private USB
identity remained confined to the isolated trial.
