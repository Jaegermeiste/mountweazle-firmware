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

## V1 capacity sensitivity and simulated banks · 2026-12-15

**Measured at a73253b.** The [hosted run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49699353650)
passed Windows diagnostics and AT32F4, with both additional CI runs green.
The compact s production/debug SHA-256 values match the composite entry in
[STATUS](../STATUS.md). Each profile exercised 9,636 memory and 218 PMA
calls including both stock fast paths. The sizing harness retains selected
services alongside stock code. It includes some measurement scaffolding and
omits final integration. Compact helpers still need timing qualification.

**Estimate, issues #11 and #27, MW-ENG-03/06, MW-REL-02, ADR-015.**
Treat exhaustion of the stock application slot by V1 as likely. Even compact
production uses 40,748 of 49,152 bytes (82.9%), debug 42,356 (86.2%).
Existing helpers leave only 5,340/3,732 B. Finishing M1, M2 ownership,
POST and scheduling, M3 codecs and cache, M4 verification and formatting,
M5 live maintenance and M8 fixes all share the remaining margin. Legacy code
already present must not be counted twice. Host tests and documentation add
no target bytes. The [roadmap](../ROADMAP.md) does not supply linked sizes
for future modules. F1 is separate. Re-link after each integration and
measure both incremental cost and simultaneous retained services.

**Calculated** with `.venv/bin/python -B docs/mountweazle/engineering/forecast_flash.py`
from the root. [Offline model](forecast_flash.py) checks 16,382 aligned
lengths through the first unrepresentable one. The scenarios below are
net growth after optimization, not assigned milestone budgets.

| Net growth | Production margin B | Debug margin B |
|---|---:|---:|
| 4 KiB | 4,308 | 2,700 |
| 8 KiB | 212 | -1,396 |
| 16 KiB | -7,980 | -9,588 |
| 32 KiB | -24,364 | -25,972 |

**Documented constraints.** The [linker](../../../src/target.ld.S) and
[packer](../../../scripts/mk_update.py) cap AT32 applications at 48 KiB.
The unsigned 16-bit catalogue length includes eight footer bytes.
Rounding (65,535 − 8) down to four-byte alignment gives 65,524 B raw.
This is a format ceiling only. At that length the erase ends at 0x08014000,
seven pages into the [current persistence region](FLASH_UPDATE_ENVELOPE.md).
The [bootloader source](../../../src/fw_update.c) accepts a 32-bit command
length and checks physical bounds. That does not enforce a storage boundary
or qualify the installed bootloader for an alternative transfer.

**Historical proposal.** Keep the approved layout and stock recovery unchanged.
Evaluate a separate offline package and host preflight for the marked
256 KiB CCT7 before fixing journal addresses. A hypothetical 128 KiB slot
leaves 110 KiB after the 16 KiB bootloader and 2 KiB guard. The corresponding
96/160 KiB options leave 142/78 KiB. All exceed a single stock UPD entry.
Compare against measured journal and critical-log workloads, enforce exact
density and page boundaries, and test interruption, verified settings
restoration, rollback and stock interoperability. No slot change, feature
removal, hardware operation or custom update approval is implied.

**Local tests on a73253b, #24/#25, MW-USB-01/03, T-USB-01/03, ADR-003/004.**
The [host bridge](../../../mountweazle/probes/usb-pma/recovery.rs) links
the actual C packet copies and register planner to the Rust composite owner.
Configuration C uses fake AT32F403A PMA, USB 2.0 §§9.1/9.4 and BOT 1.0
§§5–6. Verified cached USB2, BOT and CDC digests. Bad RX counts and a
swapped TX address fail closed. READ CAPACITY data and CSW use independent
ACKs. Reset before and after a simulated ACK in either phase rejects stale
staging and completions across reconfiguration. RX input assumes a stopped
bank. IRQ ordering, hardware activity and Windows USB binding remain open.

Repeat the composite checks in STATUS and the workflow-toolchain
`probe_window.py --emulate` run. All 96 core tests per profile, Rust
formatting, strict Clippy, both Thumb builds, three bridge tests, three
EP0 tests, mixed harness and twelve sizing links passed. The two compact
hashes remain identical to hosted. These additions are host-only with zero
target resource delta. No firmware or persistent layout was changed.

## Offline update alternatives and M1 journal sizing · 2026-12-15

Base `c369e49c4176a4f3505f9787a7a7d11dc561dd02`, issues #11/#27/#45.
MW-REL-02, MW-ENG-03/06, MW-LOG-02, MW-CFG-01, ADR-003/015.
Partial T-REL-02 and T-ENG-03/06 evidence. [Hosted CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49716497539)
passed Windows diagnostics, the three simulated bank tests and both compact
Thumb runs with the previously recorded hashes. The work below is local.

### Historical layout comparison

The owner subsequently [approved 128 KiB growth and upper 110 KiB persistence](FLASH_UPDATE_ENVELOPE.md#approved-m1-growth-envelope). The table below records the earlier alternatives.

**Calculated** for the marked V4.1 AT32F403ACCT7, assuming 256 KiB flash,
16 KiB bootloader, application at 0x08004000 and one 2 KiB guard after
each nominal slot. Ends are exclusive. Production margins use the new
40,724 B compact sizing link. At the time only the first row was approved.

| Slot | Raw limit B | Transfer B | Erase end | Store start | Store KiB | Margin B |
|---|---:|---:|---|---|---:|---:|
| 48 KiB | 49,152 | 49,160 | 0x08010800 | 0x08010800 | 190 | 8,428 |
| 64 KiB | 65,524 | 65,532 | 0x08014000 | 0x08014800 | 174 | 24,800 |
| 128 KiB | 131,072 | 131,080 | 0x08024800 | 0x08024800 | 110 | 90,348 |

**Original recommendation.** Keep the 48 KiB guard enforced today.
Evaluate placing all long-lived stores in the top 110 KiB from the first
native deployment, even if initial applications use a conventional catalogue
with a 65,524 B cap. This avoids moving the stores again if 128 KiB is
needed. It gives up 64 KiB of potential storage relative to the smaller
candidate. Do not silently reinterpret an existing layout. At maximum size
the two candidate erases intersect 7 and 40 pages respectively of the
[approved storage envelope](FLASH_UPDATE_ENVELOPE.md). Require positive
density and variant evidence, compatible layout metadata, migration and
verified backup or separately confirmed loss before changing it. The board
marking is planning input. The installed silicon and loader remain unqualified.

### Package and recovery experiment

**Documented.** Compare `git diff c839984 e6396e9 -- src/fw_update.c`.
Only the mode-switch delay differs. Both revisions accept a 32-bit length,
erase on preparation, program sequentially and check the final CRC16. Both
use a non-erased first stack word to permit ordinary application handoff
without checking the complete image on startup. See [source](../../../src/fw_update.c).
The [packer](../../../scripts/mk_update.py) and [linker](../../../src/target.ld.S)
still enforce 48 KiB. Neither a second catalogue entry nor another update
command appends a fragment. The parser selects the first match and every
update starts at the same base.

**Measured offline.** [RAM-only tests](test_update_layouts.py) used Ubuntu
greaseweazle 1.23+dfsg-1build1, tools/update.py SHA-256
`4b820f579045e035e935adbbe817d031fb00234dde9a1ab7a79e88401bf2e7bd`,
usb.py `7badc129544f51ed1792a56e03040956bbea02438da7748bb9b5b457574c9fdc`.
The real parser accepted the synthetic maximum small GWUP entry. Four
additional raw bytes overflow the catalogue length. A distinct test frame
(MWT0, slot size, density, 32-bit payload length, standard transfer footer)
was rejected by the stock parser as intended. A trusted fixture digest,
geometry, boundary, type, version, size and CRC were checked separately.
Only the extracted bytes reached the installed command encoder with a mock
serial object. Both lengths and success/failure ACKs survived. A simulated
short write with an artificial success ACK also returned success. A future
host must check byte counts, deadlines, final result and reidentified version
independently. A digest alone does not authenticate a publisher.

The model checked 49,149 aligned lengths across both candidates, page erases,
halfword prefixes, rejected geometry and corruption, CRC failure cleanup
and shorter rollback. A partial first word can already pass the boot check.
Shorter rollback leaves stale trailing pages. Never infer a clean tail,
resume an interrupted transfer automatically or rely on normal startup for
recovery. Require separately authorized forced-loader recovery evidence,
stock rollback and readback before a real trial. These experiments use
non-executable patterns, no device handles and no distributable image.

### Journal pressure and stack

**Measured host simulation.** [Journal rotation](../../../mountweazle/crates/core/tests/journal_pools.rs)
used two settings pages, two three-page diagnostic banks, two critical
pages and all remaining pages for routine events. This is an upper-bound
scenario with no other stores. Each run submitted one critical fault and
128 routine batches, either one or ten arrivals per batch. Seven of ten
fit per burst, so 384 events dropped at ingress per burst run regardless
of flash size. The critical record survived every run.

| Slot | Routine pages | Sparse / burst events retained | Routine erases per run |
|---|---:|---:|---:|
| 48 KiB | 85 | 85 / 595 | 43 |
| 64 KiB | 77 | 77 / 539 | 51 |
| 128 KiB | 45 | 45 / 315 | 83 |

The old scheduler put every page reference on the stack. The shared scan
borrows one page at a time, tracks the first blank during validation and
retains frozen-batch and generation checks. A torn first rotation skips dirty
pages and fails closed without a blank. The backend must stay coherent and
idle during the scan. Time still scales with page count. No field lifetime
or USB latency follows from the synthetic workload.

**Measured Thumb assembly.** The [frame probe](journal_frames.py) uses a
frozen release library and final s, fat LTO, one codegen unit. The journal
root frame including register saves at 4/45/77/85 routine pages changed
from 120/448/704/768 B to 160 B each. The small case costs 40 B more.
This excludes callees and interrupts. An intermediate scan used 144 B but
added 312 B flash. Sharing both ring paths saved 24 B versus published
with unchanged static SRAM. Final s with PMA copies used 43,788/45,396 B
with existing helpers or 40,724/42,332 B compact. Lower static SRAM stayed
19,264/19,392 B and upper storage 8,192 B. No change to endpoints, DMA,
timers, stack reservations, bootloader, linker, flash allocation or PID.

**Reproduce from root** with Rust 1.100.1, workflow Arm GNU 14.2.Rel1 and
the existing virtual environment. For the old frame comparison copy the
probe into the same relative path in a disposable archive of c369e49.

```sh
.venv/bin/python -B -m unittest discover -s docs/mountweazle/engineering -p 'test_*py'
RUSTUP_TOOLCHAIN=stable python3 -B docs/mountweazle/engineering/journal_frames.py
```

Repeat the core commands in [STATUS](../STATUS.md) and the workflow's
`probe_window.py --emulate` command. Exit zero for 13 Python tests, 98 Rust
tests per profile, formatting, strict Clippy, both Thumb builds, 12 sizing
links and both helper simulations (9,636 memory and 218 PMA calls each).
Ordinary untuned links still exceed 48 KiB and were rejected as expected.
Compact production/debug SHA-256 values were
`a164b1d297866fda256ddf2db5540209f71b59ed3466ff601e81324f3769886d`
and `cc346b34a70d7c3c9da6c0d2c2954c84f0954839be3940d93676aab1529f668d`.
No hardware, firmware update, physical media or Windows binding test ran.

## Shared controller simulation

2026-12-23 UTC · #27 and #28 · Host simulation on the V4.1 page map.
Reproduce from the repository root with the following command.

```sh
cargo test --frozen --manifest-path mountweazle/crates/core/Cargo.toml \
  --test journal_pools --test persistence -- --nocapture
```

One simulated NOR device serves two settings pages and 45 journal pages.
Canaries cover six staging and two receipt pages. The test saves an edit
at round 24 and restores a same-controller backup at round 72 as a new
generation. Each of 96 rounds starts with one routine event and drains
before the next round. Twelve critical faults arrive over the run, two
immediately after settings erase starts. One extra routine event arrives
per tick during erase, body and marker operations.

| Queue entries per ring | Thumb pool bytes | Routine drops at 1 tick per operation | 3 ticks | 6 ticks |
|---:|---:|---:|---:|---:|
| 8 | 4,648 | 0 | 6 | 24 |
| 16 | 5,032 | 0 | 0 | 8 |
| 32 | 5,800 | 0 | 0 | 0 |

Each row ran at each delay with critical/routine splits of 2/43, 4/41
and 8/37. All 12 critical events committed in every run. Maximum critical
wait was 9, 15 and 24 simulation ticks respectively across the three
delays. The split affected retention and wear. It did not change drops.
Erase counts differed by at most one within each ring.

For the next replay use 4/41 with depth 32. For 12 critical batches and
96 routine batches this keeps four critical batches and 41 routine batches
with at most two erases per page starting from blank NOR. The 2/43 split
requires five on critical pages. The 8/37 split trades four more routine
pages for critical history. Field rates and sustained backlog still need
evaluation. Thumb sizes measure only
`size_of::<JournalPools<4, 41, DEPTH, 2048>>()` on thumbv7em-none-eabi.
The application must budget active settings bytes and scratch space separately.

At 4/41, depth 16 and delay 3, recovery checks every byte prefix of each
settings operation for both saves, including completion before callback.
That gives 2 × (2,049 + 2,047 + 3) = 8,198 checks. The previous generation
wins until the complete marker is present. Generation four restores the
original values. The RAM snapshot API checks the committed pair and
reparses a caller-owned copy so later flash reuse cannot change the active
profile. Foreground integration, actual flash timing and physical power
interruption remain open.

## ARM foreground settings and journal ownership

2026-12-24 UTC · #27 and #28 · MW-LOG-02, MW-CFG-01/02, ADR-012/015.
Local emulator work on `1c9db61`. Reproduce with the host tests above and
`python3 -Bu mountweazle/probes/journal-sram/probe_window.py --emulate`
in the emulator environment. Set `MW_STACK_REPORT` to retain the stack profiles.

The extra `split_store` Thumb link gives the split USB foreground one
controller and the actual CDC logger with 4 critical pages, 41 routine
pages and 32 queue entries per ring. One scheduler call can launch at
most one operation or observe a completion. A settings transaction
reserves the device through the final slot check. New events can still
queue. Writes pause between commands when the window closes. A terminal
failure quarantines the controller for this boot. No hard IRQ polls NOR.

The emulator supplies 55 simulated storage pages outside the RAM budget
and submits an INI for revalidation through a private mailbox. The test starts
with SCSI generation 1, rejects bad and stale input and queues a critical
fault and a routine reset during a save. Both USB storage channels answer
INQUIRY while the body is outstanding. The second slot stays uncommitted
until the marker lands. A competing save is refused while the journal
owns the device. Independent Python checks cover both settings images,
journal signatures, checksums and markers at pages 8 and 12, and all
untouched pages. The RAM settings checksum and generation remain unchanged.

A new CPU instance with only the saved NOR bytes loads UFI generation 2
into RAM and exercises the UFI path. Empty storage exercises CDC fallback.
UFI is an emulator comparison. The Windows default remains SCSI.
Host tests cover repeated saves, busy and closed windows, plus refusal,
terminal failure, corruption, timeout, clock reversal and short readback
at each of the three phases. The second save targets the alternate slot.

| Retained ARM profile | Image bytes / 131,072 | Lower RAM bytes / 32,768 | Upper split buffers / 32,768 | Peak thread / 4,096 |
|---|---:|---:|---:|---:|
| Production | 86,992 | 22,376 | 14,368 | 2,052 |
| Debug | 88,600 | 22,504 | 14,368 | 2,052 |

Both profiles retain the separate 8,192-byte upper arena lease and the
128 KiB stream reservation. Compared with the read-only split control
the production image grew by 1,720 bytes. The split buffers moved to upper SRAM
and include four 2,048-byte pages for the active copy, prepared write,
journal scratch and simulated transfer. The largest observed storage
turn used 1,112 stack bytes and 460,644 Thumb instructions. Instructions
are not elapsed time. This fixture begins with erased rings. Measure
full-ring scans and bound maintenance latency before enabling writes
alongside live USB. The writable diagnostic editor fixture is separate.
Real controller access, editor submission, rollback and physical
power-loss qualification remain open.

## Full-ring foreground latency

2026-12-24 UTC · #27 · MW-LOG-02 · ADR-015. Use the same emulator command
as above. The workflow retains `prod-store-full.json` and
`debug-store-full.json` alongside the empty-ring runs.

On `6ccbf41` the foreground validated the entire ring, prepared a new
image and submitted the first operation before returning to USB.
An instrumented production replay with valid 2,048-byte pages took
697,104 Thumb instructions for the four-page critical ring and 5,843,882
for the 41-page routine ring. The previous empty-ring maximum of 460,644
was a settings measurement. It did not exercise this cost.

The split controller keeps ownership across turns. Discovery now reads
at most one page per turn. Only the cursor and generation checks persist.
Batch preparation gets a separate turn after every page passes. Existing
launch and completion turns then advance the controller. A closed window
pauses discovery. A critical arrival can interrupt routine discovery.
Routine discovery starts again from page zero after the critical batch.
Once preparation completes, the chosen batch owns the controller through
readback. Snapshot callers without a stable cross-turn lease still scan
synchronously. Crash archival and snapshot export are outside this budget.

The full-ring fixture seeds generations 1–4 and 1–41 and checks that
rotation replaces only the oldest pages with generations 5 and 42.
The logger admits one critical and 31 routine events, including 30
additional arrivals one synthetic minute apart. A 32-entry queue reserves
one place for a critical fault. The replay checks both payload lengths,
checksums, markers and every other page. Both USB storage channels must
answer INQUIRY between successive journal turns. Host tests also cover
a late conflicting generation, critical preemption and closed windows.

| Work | Empty rings | Full rings |
|---|---:|---:|
| Page inspections | 45 | 45 |
| Batch preparations | 2 | 2 |
| Launch and completion turns | 8 | 12 |
| Total journal turns | 55 | 59 |
| Peak Thumb instructions per journal turn | 140,206 | 140,894 |

With one event in each queue, the full-ring replay peaked at 140,192
instructions. With the routine queue at its admission limit the maximum
rose to 140,894, still 97.6% below the original single-event routine peak.
These comparisons measure the longest individual turn. The foreground
still performs all 45 page checks. Settings peaked separately at 460,646
instructions. The storage entry used at most 1,064 thread stack bytes.
The production and debug store links used 87,096 and 88,704 image bytes
and 22,400 and 22,528 lower SRAM bytes respectively, an increase of
104 image bytes and 24 lower SRAM bytes each over the prior store links.
The smallest passing 48 KiB debug comparison retained 84 bytes of headroom.

The regression ceiling of 160,000 Thumb instructions per journal turn
allows one page checksum plus bookkeeping. It would catch a return to
two full checksums per turn. The fixed turn counts assume open windows,
the modeled completion schedule and no new critical preemption or retries.
Sustained critical arrivals can delay routine completion. These measurements
do not bound hardware busy times, IRQ latency or the entire foreground loop.

## Settings validation and readback

2026-12-24 UTC · #28. The full-ring ARM replay seeds both settings slots
with identical valid generation-one records. Both the active SCSI settings
and proposed UFI settings occupy all 2,030 payload bytes with LF padding.
The emulator checks the unchanged active copy, exact prepared bytes,
commit marker, generation and CRC. Stale submissions also exercise long
spaces, short comments, repeated USB section headers and tab-padded CRLF.
The shorter case retains the reboot and deferred activation checks.

| Executed Thumb instructions | 50fb3d5 production | Revised production and debug |
|---|---:|---:|
| Startup with two full settings copies | 2,089,500 | 417,595 |
| Accepted submission, short input and one copy | 460,646 | 114,668 |
| Marker completion, short input | 444,884 | 116,438 |
| Accepted submission, full input and two copies | 2,562,291 | 302,645 |
| Marker completion, full input | 1,092,005 | 188,384 |
| Peak full-ring journal turn | 140,894 | 32,618 |

The old code exceeded the two-million-instruction emulator stop on the
new startup case. A separate archived baseline used an eight-million
observation window to finish counting. The checked-in stop stays at two
million. The regression limits are 350,000 for mailbox submission, 220,000
for other settings turns and 40,000 for journal turns. These limits cover
the listed workloads. They do not prove worst-case execution time for
every INI or measure physical flash latency.

The writer validates incoming mailbox bytes once under current board limits.
The parser checks UTF-8 across the whole bundle before scanning ASCII line
boundaries. Only substantive lines need a string view. CRC-32 uses a
64-byte compile-time table. Both slot recovery and independent readback
checks remain in place. CRC callers still require accessible code and
constant data, so keep them outside flash-busy execution.

The store links grew by 160 bytes to 87,256 and 88,864 bytes. Lower SRAM
was unchanged at 22,400 and 22,528 bytes. The observed store poll stack
fell from 1,064 to 936 bytes. The tightest passing 48 KiB comparison had
200 bytes free. The integrated store still requires the separate growth link.

## Editor activation and rollback under interruption

2026-12-24 UTC · #28 · T-CFG-01 and part of T-CFG-02. Local work based on
`1f4cdac`. [Writer::prepare_change](../../../mountweazle/crates/core/src/settings_writer.rs)
takes an explicit request and the expected active generation. Staging a
file, reconnecting USB or recovering a bank never invokes this entry point.
The caller must hold exclusive access and supply idle workspace. Preparation
copies the accepted set into the writer's reserved page. The caller can
then release all editor buffers before the first erase. Keep the current
attachment frozen until a fresh startup chooses a committed set.

The [shared NOR test](../../../mountweazle/crates/core/tests/support/shared_store.rs)
writes CONFIG.INI and a temporary profile on the synthetic FAT12 volume,
renames the profile to P.INI and checkpoints the directory. Both banks,
both settings slots, receipts and journal pages use one checked layout.
The editor changes head settling from 4 to 5 ms. An independent copy of
the original same-controller backup supplies the rollback bytes even if
the inactive settings page has already been erased.

| Request | Before complete marker | After complete marker, including a lost callback |
|---|---|---|
| Accept directory revision 2 | Generation 17, 4 ms | Generation 18, 5 ms |
| Restore generation 17 backup | Generation 18, 5 ms | Generation 19, 4 ms |

Each direction reconstructs the complete configuration at 2,049 erase
prefixes, 2,047 body prefixes and three marker prefixes. These 8,198
observations include both ends of each operation. The prefix model does
not predict arbitrary cell damage. Unrelated pages must remain identical.

MW-SEC-01 review covered untrusted files, backup identity and write
ownership. Malformed profiles, missing dependencies, partial seals, stale
directory revisions and stale active generations fail before launch.
A second request cannot displace pending work. A damaged backup or one
from a different controller cannot authorize rollback. CRC detects corruption
and the controller identifier checks provenance. Neither authenticates the
operator. The trusted caller must authorize each request.

The [ARM replay](../../../mountweazle/probes/journal-sram/emulate_store.py)
separately tests startup selection. It takes the short SCSI and UFI records
from the ARM writer, then models a generation-three SCSI rollback with an
independent Python encoder. For each direction a fresh CPU boots after
0, 1,024, 2,046, 2,047 and 2,048 bytes. It checks the selected generation,
payload checksum, both storage interfaces, intact guards and unchanged NOR.
These ten boots per build share the store-scsi stack report.

The host test covers the editor request and backup parser. The ARM test
covers recovery from the resulting record format. Wiring an authorized
maintenance request into the target, budgeting its scratch lifetime and
measuring its combined validation cost remain part of durable integration.
No production flash writes, physical power cuts or live activation were tested.

## Interrupted journal recovery and startup archival

Local changes based on `1156848` · #27 · T-LOG-02. The host shared NOR
test reconstructs a fresh owner after nine erase and nine program prefixes
in each full ring. Each of the 36 cases checks the next destination and
generation, including the completed marker before notification. Only the
selected page may change. Queued RAM events do not survive a cold restart.

The split ARM emulator separately seeds a simulated first-fault mailbox
and a full four-page critical ring. In each build it restarts after zero,
half and full erase and after 1,024, 2,046, 2,047 and 2,048 programmed bytes.
Before the final marker the owner must finish the archive and reject
competing settings work. After a durable marker it verifies the existing
copy without writing a duplicate. Only verification permits retirement.
An independent Python envelope, CRC and full 55-page comparison check the
result. Both storage interfaces answer afterward.

The exclusive startup scan peaked at 285,481 Thumb instructions with a
320,000 regression ceiling. It checks all four critical pages for duplicates
and placement. Keep it outside ordinary foreground polling. The journal
write turns remained within 40,000. Production and debug store links
used 88,584 and 90,192 bytes respectively with 22,600 and 22,728 lower
SRAM bytes. The simulated mailbox adds 200 bytes. The store links use
the growth allowance. No change to the stock 48 KiB ceiling.

MW-SEC-01 review covered flash ownership, retained evidence and injected
requests. The test-only command is private to the emulator. Only the
emulator supplies the retained bytes. This does not qualify reset retention,
flash-busy execution, endurance, physical timing or hardware write access.

## Dual INI reader and explicit migration

The first dual-reader build exceeded the stock validation comparison.
Sharing decimal parsing for physical unit and settle time, with a checked
conversion to u16 for milliseconds, kept all required comparisons inside
their existing limits. Tightest stock links used 49,104 bytes in production
and 49,108 in debug, leaving 48 and 44 bytes. The exploratory debug links
that already required the growth comparison continue to do so.

The integrated store images use 88,716 and 90,324 bytes, up 132 bytes each.
Lower SRAM stayed at 22,600 and 22,728 bytes. All 18 emulator profiles
passed. The full store peaked at 2,044 bytes during initialization and
952 bytes in the store poll against the 4,096-byte thread stack. The
[conversion preview](M1_SCHEMA_2.md) runs separately from that poll.
The images exercise both readers, including changes between schemas
across simulated resets. These sizes exclude the host-invoked preview
helper. Measure it separately if linked into an on-device maintenance path.

## Shared halfword programming for settings and both journal rings

2026-12-24 UTC · #27 and #28 · MW-LOG-02, MW-CFG-01/02 and MW-SEC-01.
Base `19ffb2a`. The [no_std controller](../../../mountweazle/crates/core/src/durable.rs)
now sits between the existing transaction owners and the storage medium.
The [split ARM fixture](../../../mountweazle/probes/usb-pma/split_store.rs)
owns one controller for settings and both log rings. Its medium is synthetic
NOR in emulator memory. There is no new path to MCU flash registers.

The settings writer and journal scheduler still choose the inactive copy or
oldest eligible page, verify generations and record integrity, and retain
exclusive transaction ownership through final readback. A borrowed view
exposes only its logical pages. The adapter checks the record class,
length, erased marker and both ring lengths. A 2/3 allocation cannot be
opened as 3/2. The adapter cannot select staging, receipt or unused pages.
A pending operation blocks reads and competing launches. No endpoint can
specify a physical address.

1. Erase one selected page when required and verify the result.
2. Freeze the prepared image into the existing transfer buffer. Inspect
   one aligned halfword per granted turn. Skip erased values, park on a
   closed window and stop before the final two bytes.
3. Verify the body. Compare the full image again before programming the
   marker. A completed marker may survive loss of its acknowledgement.
   Only verified readback acknowledges the generation or retires events.

A deadline or backwards clock allows observation only. The private ARM
fixture counts one synthetic tick per turn. Its previous eight-tick
deadline assumed a whole page in one step. The fixture now uses 1,025
ticks for 1,023 body steps and one possible parked turn before expiration.
Production timeouts must come from measured elapsed time. The existing
per-turn instruction ceilings remain in force.

### Recovery and timing evidence

The [host cases](../../../mountweazle/crates/core/tests/durable.rs) reconstruct
a new owner after an unacknowledged settings marker and each of 1,024
journal body prefixes. The new settings and prior journal remain readable.
The uncommitted page stays invisible. Other cases inject failures at the
first halfword, inside a body and at the marker. They exercise contention,
wrong record classes, closed windows, quarantine, split mismatch and
unused-page isolation.

The [ARM replay](../../../mountweazle/probes/journal-sram/emulate_store.py)
checks independently generated settings bytes after 1, 512 and 1,023
steps, pauses after the first write, and checks the marker before
acknowledgement. Journal drain takes 2,099 turns on empty rings and
2,103 on full rings, including both bodies. In the full run both storage
interfaces answer during discovery, across operation boundaries and
periodically during programming. The earlier 55/59-turn comparison used
whole-page writes. Turn counts are neither milliseconds nor erase counts.

Both full-store builds peaked at 37,488 Thumb instructions per journal
turn, 302,734 for settings submission, 188,466 for settings progress and
285,347 for the exclusive archive scan. All 18 stack profiles passed.
The store poll used 944 thread stack bytes. The integrated growth links
used 89,404 production and 91,012 debug image bytes (+688 each), with
22,600 and 22,728 lower SRAM bytes unchanged. The tightest passing 48 KiB
comparisons have 24 and 12 bytes free. Keep both limits enforced.

### Before hardware qualification

The remaining target work is the SRAM implementation of the medium
primitives. Each must retain control until the physical busy flag clears,
including after timeout, and surface latched errors before returning.
Verify exact board and layout, RAM placement of all busy-window dependencies,
interrupt ownership, endpoint responsiveness and watchdog behavior.
Measure the longest erase and halfword program, then budget the complete
transaction and time spent waiting for safe windows. Keep writes disabled
until the recovery plan, independent backups and target test are approved.
No physical retention, endurance or power-loss result is inferred here.

## Detached SRAM busy window

2026-12-24 UTC · #27 and #28 · MW-LOG-02, MW-CFG-01/02 and MW-SEC-01.
Base `5ddf61f2484b41d9429f5f187765da3cd9193d33`, pinned stock
`e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. Run
`mountweazle/probes/journal-sram/probe_window.py --emulate` in the ARM
test environment. Only the two synthetic store links include the additional
routine. The Rust medium continues to use simulated NOR. This separate entry
exercises the wait that a future medium primitive would need.

The caller must already have exclusive ownership, detached USB, idle DMA,
a copied window and a running 24-bit SysTick. The trial masks configurable
interrupts and switches VTOR to the aligned SRAM table before inspecting
status. NMI and HardFault retain the SRAM trap. The emulator checks their
vector addresses. It does not inject exceptions. A unique NOP marks where
the emulator begins supplying controller samples. There is no unlock,
erase, program or status acknowledgement. The memory write hook allows
only stack and vector-base writes.

| Condition | Required result |
|---|---|
| Zero budget, stale completion or stale error | Reject before launch |
| Already busy | Wait for idle and reject without launch |
| Clean end of operation | Success strictly before both limits |
| Error during polling, even transient | Latch failure through idle |
| Missing completion | Reject even if busy clears |
| Tick deadline, including exact equality, or exhausted sample budget | Fail even on late completion |
| Busy stays set | Remain in SRAM with mask and vectors held |

Both original PRIMASK states are exercised with application flash unmapped.
The checks include SysTick wrap and a stopped counter. Each returning trace
must finish within 256 Thumb instructions and 128 stack bytes. The stuck
trace stops observation after 2,048 instructions. Those are regression
limits for these traces. They provide no physical timing bound. Sample the
counter at least once per wrap. Keep controller and time limits independent.

Both production and debug passed 15 cases per initial interrupt mask.
The three-sample success trace took 84 instructions with interrupts
initially masked. Store images grew by 172 bytes to 89,576 and 91,184
bytes respectively. Lower SRAM grew by 192 bytes after alignment to
22,792 and 22,920 of 32,768 bytes. The original 48 KiB links exclude
the new entry. Neither image was installed.

### Recovery boundary

The pinned stock watchdog runs inside `floppy_process` in
`src/floppy.c`. It cannot run during a stuck wait. Before enabling a
physical primitive, qualify independent recovery during flash busy, verify
the reset path and preserve the previous committed page. A fault or missed
deadline must prevent the next programming step. Check idle and read back
the intended range before advancing. Never use this masked loop to service
a mounted disk. Live USB requires a separately qualified service path or
deferred persistence until detachment. No watchdog, target or USB state
changes are authorized by this test.

## Detached ownership and independent watchdog recovery

2026-12-24 UTC · #27 and #28 · MW-LOG-02, MW-CFG-01/02 and MW-SEC-01.
Development base `8a3c74b021475d522b415d5452510f64efe2d74c`, stock
`e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. Run
`mountweazle/probes/journal-sram/probe_window.py --emulate` in the
ARM environment. This supersedes the stuck-trace stopping rule above.

### Admission and fault containment

The private SRAM entry takes one maintenance operation per boot. With
configurable interrupts masked, it requires an explicit USB detach,
drained DMA, stopped Flux activity and exactly one settings or journal
owner. The emulator supplies those facts. USB silence alone cannot grant
ownership. The entry independently rejects enabled USB or DMA clocks,
prior watchdog resets, a consumed grant, incomplete watchdog register
updates or unexpected divider or reload values. Rejection does not
arm the watchdog. The harness tries all 32 low-bit combinations and a
reserved high bit under both initial interrupt masks.

For an accepted grant the code installs SRAM vectors and starts WDT
before reading flash status. The command is confined to the emulated
store link. No polling path feeds WDT, switches off protection or
issues a flash command. A stale flash state consumes the attempt.
Returning to the emulator does not stop WDT or release the grant.
This experiment cannot be used to program a whole record one reset
at a time. A real maintenance session needs a transaction owner,
verified progress before each refresh and an explicit session exit.

### Clock and reset evidence

Checked SHA-256 against [the pinned inventory](reference-manifest.json)
for the AT32F403ACCT7. Artery RM 2.06 sections 4.3.10 and 16.1–16.5
cover reset causes, command and status registers, debug pause and WDT
clocking. DS 2.04 table 30 gives 30–60 kHz by characterization. The
2.2.3 firmware library CRM and WDT headers corroborate bit positions.
Reviewed ES0002 2.0.17 for B/C applicability. Confirm the actual silicon
revision, user system data and debug pause behavior before any board work.

The reset divider of four and reload of 4095 give 16,384 LICK pulses,
about 273–546 ms over that range. This estimate is for planning only.
The emulator advances four independent pulses per Thumb instruction
as a fault injection, without converting instructions to physical time.
The model assumes the WDT starts as commanded. It checks expiry with
busy stuck at entry and after launch, with SysTick frozen. Expiry
stops the virtual CPU and supplies WDTRSTF to a fresh CPU and SRAM
image using a synthetic interruption snapshot. It does not model reset
electrical behavior, flash availability during reset or a halted core.

### Recovery policy

The Rust store samples watchdog history at startup. Either watchdog
cause quarantines writes for this boot. Settings selection remains
available. Clearing the modeled history and resetting USB cannot
reenable settings submission, either journal pool or startup archival.
The emulator traps any write to synthetic NOR during watchdog replay.
The retained crash report stays pending for a separately authorized
recovery. No interrupted command is automatically replayed.

Before physical qualification, verify the bootloader preserves reset
cause and retained evidence, demonstrate a safe reset with the flash
controller busy, and bound startup, erase, program and readback times.
A failed watchdog or repeated recovery boot requires an independent
external recovery path. Keep active USB and physical writes disabled
in this maintenance experiment.

### Replay results and budgets

Both store links passed the admission and watchdog matrix with PRIMASK
initially set and clear. The three-sample success case with interrupts
already masked took 113 Thumb instructions. The separate startup replay
uses ten settings interruption images and seven critical archive images
per build, once normally and once with the watchdog cause. It checks
recovered generation and payload checksum, retained evidence and both
USB storage responses. The USB check uses the synthetic completion path,
without mixing in the register-level configuration sequence.

| Store link | Image / 131,072 B | Lower SRAM / 32,768 B |
|---|---:|---:|
| Production | 89,712 | 22,864 |
| Debug | 91,320 | 22,992 |
| Increase per link | 136 | 72 |

The one-operation trial is separate from the Rust simulated NOR writer.
Only the reset cause crosses into the startup replay. No hardware,
physical timing, persistent writes or reset retention are qualified.

All 18 stack profiles passed. In both full-store builds startup grew
from 2,044 to 2,052 of 4,096 thread stack bytes and from 417,670 to
417,680 instructions. The storage poll stayed at 944 bytes. Journal
progress remained at 37,488 instructions against the 40,000 ceiling.
The archive scan remained at 285,347. No DMA channel, USB endpoint or
persistent page was added.

## Detached maintenance transaction

2026-12-24 UTC · #27 and #28 · MW-LOG-02, MW-CFG-01/02 and MW-SEC-01.
Base `d24feab02d8507c8808dad22a4b809859fd5276a`, pinned stock
`e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. Reproduce with
`mountweazle/probes/journal-sram/probe_window.py --emulate` in the
ARM test environment. Only the synthetic store links retain this entry.
This extends the single-operation test above. The ordinary split USB
fixture keeps its original simulated medium and does not arm WDT.

### Transaction boundary

1. The private boot entry receives disjoint synthetic pages, permanent
   buffers, a logger slot and a trusted task mailbox. It opens the Rust
   store without attaching USB. It checks the task against the exclusive
   grant and rejects prior watchdog history. Settings must pass parsing
   and generation checks before arming. Journal tasks inject one critical
   or routine test event. No host command selects a physical address.
2. The SRAM claim masks interrupts, rechecks clock gates and WDT state,
   installs the vector table and starts the independent watchdog once.
   A refused claim returns without mutation. Once armed, only a reset
   terminates the session. The earlier single-operation control still
   exercises restoration of PRIMASK and VTOR separately.
3. The settings writer and journal pools select their destination through
   the shared controller. One owner holds the grant across discovery,
   erase, body, commit marker and final verification. The turn ceiling
   includes a complete journal scan and a full page of programming.
   A synthetic mutation precedes the emulated busy period. A real issuer
   would need to launch the operation from SRAM.
4. Only a completed, error-free operation with fresh volatile readback
   earns a WDT reload. Check every byte after erase and both bytes after
   each programmed halfword. Skipped erased pairs, polling, ring scans
   and a stuck wait never refresh WDT. The emulator models acknowledgement
   of completion. The Rust writer separately checks the whole body before
   committing and verifies the record after the marker.
5. Settings require confirmed commit. A journal must drain and report
   one committed event in its requested pool. The SRAM exit checks idle
   status and requests a system reset with barriers. Failure, turn
   exhaustion or a lost reset request leaves interrupts masked and stops
   servicing WDT. Neither path returns to the original USB foreground.

Verified the pinned Arm Cortex-M4 Devices Generic User Guide DUI 0553B,
page 4-16 and table 4-17, against the [reference inventory](reference-manifest.json).
The AIRCR write follows the pinned stock `src/cortex.c` reset request
without console output. WDT setup and refresh follow the AT32F403ACCT7
references in the preceding section. Actual reset routing and watchdog
timing remain unqualified.

### Interruption replay

The harness runs on a new CPU per case. It checks that only the selected
synthetic page changes, the program offsets advance, and every refresh
follows the expected readback. While busy, execution stays inside the
copied window. The independent clock model advances one pulse per 128
instructions and accelerates during terminal waits. Those test ratios
do not establish a hardware timing margin. Unicorn 2.1.4 looped in the
journal iterator with a global memory-read hook. Restricting read hooks
to the controller status and destination page let the same binary finish.
Keep instruction, destination and non-target page checks independent.

| Injected condition | Expected result |
|---|---|
| Wrong owner, stale generation or prior WDT cause | Refuse before arming |
| Clean settings save, critical append or routine append | Verify destination and request reset |
| Erase mismatch, program error, stuck busy, wrong halfword or missing marker | No credit for the failed step, watchdog recovery |
| Body damaged during marker programming | Marker alone cannot authorize reset, recover prior settings |
| Verified save but software reset ignored | WDT expires, new settings remain valid and writes stay quarantined |

Fresh boot checks use the actual resulting settings pages, including
the previous copy. Watchdog boots exercise the write trap and repeated
USB resets. Success and lost-reset cases must both select generation two.
A rejected or torn replacement cannot displace generation one.

### Transaction measurements

Production and debug each passed 16 detached cases and eight fresh
settings boots from the resulting images. The program-error flag case
injects the status on the first operation. Separate corruption cases
cover the programmed body and marker. The existing interruption matrix
still runs independently.

| Store fixture | Production | Debug | Increase per build |
|---|---:|---:|---:|
| Application load / 131,072 B | 90,636 | 92,244 | 924 |
| Lower SRAM / 32,768 B | 23,128 | 23,256 | 264 |
| Split startup stack / 4,096 B | 2,108 | 2,108 | 56 |
| Store poll stack / 4,096 B | 1,000 | 1,000 | 56 |
| Detached transaction stack / 4,096 B | 1,232 | 1,232 | New entry |

The longest successful transaction used 1,729,202 emulated Thumb
instructions across all its turns. The ordinary journal turn peaked at
37,533 of 40,000 instructions, up 45. The private growth link retains
the new code. The pinned 48 KiB comparisons still have minimum margins
of 24 production and 12 debug bytes. No extra persistent page, endpoint
or DMA channel is reserved.

The next gate is an independently reviewed target issuer, including
status acknowledgement, startup reset cause, erase and program timing
and a recovery plan. No target flash writes, physical watchdog reset or
power interruption were performed.

## AT32 command and timing replay

2026-12-24 UTC · #27 and #28 · MW-SEC-01, MW-LOG-02, MW-CFG-01 and MW-CFG-02.
Base `894b99b018b5165767f654b8f6c24f5e487d9fee`, stock comparison
`e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. This supersedes the
synthetic mutation and completion model above for detached maintenance.
The attached USB simulation and single-operation control remain separate.

The Rust owner passes an exclusive page or halfword to code in SRAM.
The emulator maps registers at `0x60020000` and synthetic storage at
`0x60000000`. It leaves the physical flash controller unmapped. The
sector address register receives a numeric selector based on
`0x08024800`, the start of the final 55 pages on this 256 KiB layout.
No firmware pointer writes to that target. Settings may use pages 0–1,
journal records 8–52. The guard, staging and receipts are excluded.

The entry checks the series, density, page size, clock, SysTick source
and reload, lock and clean status before accepting the detached grant.
Each operation requires the two keys and unlock readback. One aligned
sector erase selects the page. Programming proceeds in increasing
halfword order from erased values. While busy, execution stays in SRAM
with interrupts masked. On idle the issuer locks the controller,
acknowledges terminal flags by writing ones and checks the cleared
status. Readback of the entire erase or the programmed pair gates
the next watchdog refresh. Rust verifies the record independently.

### Timing budget

Pinned AT32F403A datasheet 2.04 tables 16 and 30 give design maxima
for flash and the 30–60 kHz low-speed internal clock range. These are
planning limits. The emulator supplies elapsed times and cannot measure
silicon latency.

| Operation | Specified maximum | Reject at |
|---|---:|---:|
| Sector erase | 500 ms | 550 ms |
| Halfword program | 200 µs | 250 µs |
| Erase plus 1,024 programs, excluding software | 704.8 ms | 806 ms summed limits |

At reload 4095 the reset divider of 4 allows only 273–546 ms.
The maintenance path starts under that divider, selects 16 with a
bounded synchronization wait, checks readback and reloads once to
adopt the new interval of 1.092–2.185 s. Thereafter only verified
operations earn a refresh. Deadlines use the stock SYSCLK/8 downcounter
at 144 or 216 MHz. At the faster clock 550 ms consumes 14,850,000
ticks, below one 24-bit wrap. A poll ceiling covers a stopped counter.
A deadline failure never permits execution to leave SRAM while busy.
The independent watchdog covers a stuck controller or ignored reset.

Reference basis in the pinned manifest includes the AT32F403A/407/407A
reference manual 2.06 §§5.2.1–3, 5.7.2–6 and 16.3–5, errata ES0002
2.0.17 §§1.8.2 and 1.8.4 and stock `src/cortex.c`,
`inc/mcu/stm32/common.h` and `src/mcu/at32f4/stm32.c`.
Keep vector fetches and all busy-path data in SRAM. Sample identity
and size before erase and check the applicable silicon revision.

### Recovery gate before any physical experiment

1. Obtain separate approval for the exact board, write range and
   recovery procedure. Confirm the part revision, reset cause capture,
   power stability, disconnected drives and independent debugger access.
   Recheck both external stock backups against a fresh read and the
   expected bootloader, application, guard and storage boundaries.
2. Independently review the target register bindings and linked SRAM
   call graph. Verify the destination is disposable and the previous
   committed record stays outside it. Stop on any mismatch. The current
   emulator addresses are unsuitable for a board.
3. Before interruption trials, measure oscillator, erase, program and
   verification intervals and confirm watchdog reset and write quarantine
   on the target. Require a separate decision for power interruption.
4. After any unexpected reset, keep USB detached and writes inhibited.
   Capture reset flags and compare the entire readback against the
   baseline. Accept only a complete previous or new record. On a reset
   loop stop the trial. Preserve the failed reconnect trace.
   Follow the [recovery decision](#recovery-decision) below. Preserve
   evidence before clearing quarantine, erasing or restoring anything.

### Offline evidence

Target variant AT32F403ACCT7. Run `probe_window.py --emulate` with
`MW_STACK_REPORT` set and `bash mountweazle/quality/rust.sh check`.
The host gate passed 39 formatter checks and 533 test executions.
The maintenance replay covers 28 cases per build, including rejection
before mutation, failed unlock, failed flag clearing, protection and
program errors, downcounter wrap, exact deadline failures, corrupt
readback, stuck busy and missed reset. It compares all bytes outside
the selected page. The timing model charges the watchdog for synthetic
busy time and uses an instruction counter for progress elsewhere.
It does not simulate oscillator startup, real bus latency or brownout.

| Store probe | Production | Debug | Increase per build |
|---|---:|---:|---:|
| Application load / 131,072 B | 91,092 | 92,700 | 456 |
| Lower SRAM / 32,768 B | 23,520 | 23,648 | 392 |
| Startup stack / 4,096 B | 2,108 | 2,108 | 0 |
| Store poll stack / 4,096 B | 1,000 | 1,000 | 0 |
| Maintenance stack / 4,096 B | 1,232 | 1,232 | 0 |

All 18 ARM profiles passed. The deepest maintenance path still runs
through settings recovery and validation. The private entry masks IRQs
during the transaction and keeps the separate 1,024-byte handler stack.
The longest successful transaction used 1,730,366 Thumb instructions.
The journal turn stayed at 37,533 of 40,000. Both builds passed ten cold
and ten watchdog recovery boots each. No extra persistent pages, DMA
channels or endpoints are needed. Physical testing remains outstanding.

## Controller and recovery review

2026-12-24 UTC · #27 and #28 · MW-SEC-01, MW-LOG-02, MW-CFG-01/02
and MW-REL-02. Reviewed `d750d6f209846c6df0b17ff20f0e8776537cb2fa`
against stock `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`.
**Hold physical writes.** This is a separate source and reference
review of the emulator design. It supplies neither a second engineer's
sign-off nor evidence of actual flash behavior.

### Register cross-check

Compared the compiled Cortex-M4 headers with the memory map, register
descriptions and vendor library independently of the Python controller
model. Rechecked SHA-256 against the pinned manifest for RM 2.06,
AT32F403A DS 2.04, ES0002 2.0.17, Cortex-M4 DUI 0553B and Artery
library 2.2.3. Use RM §§4.3.10, 5.1–5.2, 5.7 and 16.3–16.5,
the timing and errata sections above, and the library device header,
flash, watchdog and debug drivers for the AT32F403ACCT7.

| Check | Independent result |
|---|---|
| Bank 1 at 0x40022000 | Unlock +04, status +0C, control +10, address +14, USD +1C, EPPS +20 (hex). Lock bit 7, start 6, sector erase 1 and program 0 agree. |
| Completion | Busy bit 0 must clear. Require done bit 5 without protection bit 4 or program error bit 2. Clear only terminal flags with write-one-to-clear. Address register is write-only. |
| Watchdog at 0x40003000 | Command, divider, reload and status offsets 0, 4, 8, 12. Divider code 2 selects 16. The command sequence and timeout arithmetic agree. |
| CRM at 0x40021000 | DMA gates +14, USB gate +1C and reset flags +24 (hex). Bits 29 and 30 retain watchdog history until cleared. Capture the full cause before clearing anything. |
| Cortex-M4 | SysTick at 0xE000E010. VTOR and AIRCR at 0xE000ED08 and 0xE000ED0C. Reset request 0x05FA0004 matches the stock path. |

The RM permits writing the address then setting both erase bits.
Artery's `flash_sector_erase` and stock `fpec_page_erase` select erase
mode first, then write the address and start. The two sequences differ.
The modeled sequence follows the RM. Before a target build, reconcile
the sequence and explicit mode clearing against silicon evidence.
Verify lock and clean idle after the operation. An incorrect unlock key
can cause a bus fault and lock until reset. The modeled missing unlock
acknowledgement does not exercise that exception.

### Admission findings

1. **Bind the exact page.** The C probe checks the owner class and
   monotone offsets. The Rust fixture passes synthetic mutable slices
   and constant geometry. A physical adapter needs an independently
   checked page index, actual device geometry and a read-only view for
   verification. Derive the destination from the validated inactive
   slot or next ring page before unlock. Refuse an active slot, wrong
   pool, overflow, an out-of-range address or a second erase. Avoid
   treating memory-mapped flash as a mutable Rust array. In upstream
   headers `FLASH_BASE` means controller registers. In the vendor
   device header it means the start of main flash.
2. **Check protection without changing it.** RM §5.1 EPP3 bit 7
   (EPPS bit 31) protects sectors 62 and above as one group. The store
   starts at sector 73. This group includes application sectors 62–71
   and guard sector 72. Hardware cannot enforce this boundary alone.
   Reject protection, USD errors, access protection or an unexpected
   SRAM option. Never change options to obtain access. Stock
   `floppy_mcu_init` can program options if SRAM differs from 224 KiB.
   Keep that branch unreachable during qualification.
3. **Prove watchdog and isolation state.** Reset-looking divider and
   reload values cannot prove the watchdog is stopped. Check the
   automatic-start option, debugger watchdog pause and prior boot
   ownership. Require a fresh detached boot and measured clock state.
   Verify the actual interrupt, DMA, USB and drive state independently
   of the mailbox. Check the linked SRAM exception handlers, literal
   pools and stacks, including fault during unlock. Sample revision
   from ES0002 p. 1 before erase, not from DEBUG_IDCODE alone.
   Keep UID and size reads outside the busy interval. Test reset
   history through a real boot before allowing subsequent writes.

For the current 4/41 journal split the following end-exclusive ranges
come from independently counting 128 sectors of 2,048 bytes.

| Use | Sector numbers | Address range |
|---|---:|---|
| Settings | 73–74 | 0x08024800–0x08025800 |
| Excluded staging | 75–80 | 0x08025800–0x08028800 |
| Critical journal | 81–84 | 0x08028800–0x0802A800 |
| Routine journal | 85–125 | 0x0802A800–0x0803F000 |
| Excluded receipts | 126–127 | 0x0803F000–0x08040000 |

### Recovery decision

* **Unexpected outcome with debug access.** Keep drives and GW data
  disconnected. Stop further maintenance. Preserve reset cause, status
  and the pre-trial baseline before another reset if possible. Wait for
  known idle before reading main flash. Compare every byte outside the
  approved page, then verify generation, checksum and marker. An
  unexpected difference or indeterminate controller state ends the trial.
  Do not replay an interrupted command.
* **Reset loop.** Ground, clock and data alone cannot drive NRST.
  The [separate reset lead](M1_BENCH_READINESS.md#direct-stock-reset-trial)
  allowed identification under reset on stock. The
  [bounded reconnect](M1_BENCH_READINESS.md#offline-swd-reconnect-policy)
  has only been replayed offline. It cannot halt a runaway application
  or restore a damaged bootloader. A software reset requires working
  debug access. The [forced entry rehearsal](STOCK_BENCH.md#stock-16-forced-recovery-rehearsal-on-v41)
  established stock TXO–RXI bootloader entry across a power cycle with
  debugger and drives disconnected. This can bypass a bad application
  only while the bootloader and its configuration remain intact.
  Power cycling loses volatile evidence. Plan it separately with the
  owner. A proven reset-capable recovery path is required before
  deliberately testing failures that could prevent normal attachment.
* **Restore decision.** Stock `src/fw_update.c` checks available flash
  and erases by transfer length. It has no MountWeazle store boundary.
  Check the [erase envelope](FLASH_UPDATE_ENVELOPE.md) independently.
  The two historical main-flash backups match official 1.6, but exclude
  option bytes, system ROM and SRAM. An application-only rollback cannot
  restore a changed store. A full dump restore would overwrite it.
  Preserve a fresh pre-trial image and any failure evidence. Require
  separate approval for any restore, power-cut experiment or programming.
  If forced entry fails, stop for a separately reviewed recovery plan.

Offline checks used `arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb
-fsyntax-only` with static assertions on the stock AT32 register headers,
the three synthetic `test_stock_backups.py` tests, and
`check_flash_envelope.boundaries()`. All five Rust `flash_layout` tests
and the independent address check for all 55 pages passed as well.
No device access,
physical backup revalidation, restoration or reset occurred. No code,
memory, stack or user workflow changes from this review. Next exercise
the admission and reset-fault cases offline before seeking hardware approval.

## Detached maintenance admission

2026-12-24 UTC · #27 and #28 · MW-SEC-01, MW-LOG-02, MW-CFG-01/02
and MW-REL-02. Base `b1d55a29674624e8035b4f6859b041ab6e8e5ca3`,
stock comparison `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`.
The [controller review](#controller-and-recovery-review) and its pinned
references apply to the V4.1 AT32F403ACCT7. Emulator only.

### What the probe now checks

1. Before watchdog startup, the private Rust entry reads both settings
   generations or scans just the requested ring. The settings request
   requires an active record and chooses the opposite slot. Equal,
   identical copies preserve the first. The journal uses the same
   validated generation-order planner as the core. The writer still
   derives its own destination during normal processing. This adds
   a second scan to detached startup and shares the selection algorithm.
   It protects against redirection between planning and issuance.
2. SRAM code checks the command against the grant and exact pool
   bounds before latching a page number. Each erase or program address
   must match that page before a key write. A second erase, backwards
   program offset or non-erased halfword remains invalid. The emulator
   leaves the physical flash registers unmapped.
3. A private trial requires software reset alone. Mixed or unknown causes
   fail closed. This is a fixture restriction. On a board, sticky flags
   must be captured and reconciled across boots before deciding what to
   admit. No path clears the flags. The probe checks USD errors, access
   protection, upper-sector protection, manual watchdog mode, debugger
   pause, prior ownership, revision B/C and extended SRAM selection.
   It rechecks those observations before each unlock. ES0002 p. 1 and
   §1.8.4 require obtaining revision data outside the erase interval.
4. The emulator supplies revision, option, debug and watchdog ownership
   evidence at a private address outside the modeled register block.
   These fields have no physical binding. They cannot authenticate a boot,
   identify a running watchdog or demonstrate electrical isolation.

### Verification and limits

Run `bash mountweazle/quality/rust.sh check` and the journal probe's
`probe_window.py --emulate` with stack reporting. The host run passed
533 test executions and 39 formatting checks. The private store link
adds 440 bytes of application load and 192 bytes of lower SRAM per
build. No extra persistent pages, endpoints or DMA channels are reserved.

| Resource | Production | Debug |
|---|---:|---:|
| Application load / 131,072 B | 91,532 | 93,140 |
| Lower SRAM / 32,768 B | 23,712 | 23,840 |
| Startup stack / 4,096 B | 2,108 | 2,108 |
| Store poll stack / 4,096 B | 1,000 | 1,000 |
| Maintenance stack / 4,096 B | 1,256 | 1,256 |

All 18 ARM profiles passed. The deepest maintenance chain still goes
through settings validation, with 24 more bytes of peak thread stack.
The separate 1,024-byte handler reservation is unchanged. Both the
production store replay and debug link passed the expanded matrix of
51 cases each. This includes both inactive settings destinations,
out-of-range and wrong-pool requests, redirected erase addresses for
each owner, and loss of protection permission before unlock. A new
watchdog flag after erase stopped the first program before another key
write. Redirecting execution through the installed HardFault vector at
the second key held execution in SRAM until simulated watchdog expiry.
The emulator does not generate the bus fault or model hardware stacking.
Each build also passed ten cold and ten watchdog recovery boots.

The longest successful detached transaction rose from 1,730,366 to
2,995,190 Thumb instructions. The additional full ring scan precedes
watchdog startup. The ordinary journal turn remained at 37,533 of
40,000 instructions. These counts measure the exercised inputs, not
physical timing or a worst-case bound for every possible payload.
Bound the preflight scan separately before relying on it in a live
startup path. Keep the physical write hold until startup evidence,
single-use handoff, independent recovery and hardware timing are proven.

## Single-use maintenance startup

2026-12-24 UTC · #27 and #28 · MW-SEC-01, MW-LOG-02, MW-CFG-01/02
and MW-REL-02. Base `6f658cfc324c4041eb4f11f470b50e375b745bd1`
and stock `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. The
[controller review](#controller-and-recovery-review) covers the pinned
AT32F403ACCT7 references. The changes affect the detached emulator only.

### Handoff and clock limits

* An exclusive caller supplies the mutable mailbox. SRAM code masks
  interrupts, reads and clears the grant with a barrier and records
  the attempt in zero-initialized state. Even a rejected command spends
  this boot's opportunity. Replacing the token after a stale generation
  fails. The token is a scheduling guard, not authentication.
* Decode revision bits 6:4 from a simulated revision byte, including
  unrelated bits on both supported masks, and require EOPB0 with its
  inverse byte. Check watchdog ownership and configuration, clean
  software reset, stopped DMA and USB clocks, protection, geometry,
  SysTick and idle controller state before planning. Recheck at journal
  page boundaries and under the interrupt mask before arming. Retain
  the existing checks before every unlock. No reads from device UID
  addresses or real flash-control writes are introduced.
* The synthetic startup budget is 100 ms from acceptance through the
  final planning sample. This engineering limit fits inside one 24-bit
  SYSCLK/8 wrap at 144 and 216 MHz. It is independent of the operation
  deadlines and watchdog interval. Subtract elapsed ticks across wrap.
  A stopped counter, missed deadline or clock change invalidates planning.
  The reader rejects a failed checkpoint before decoding another page.
  A complete scan visits at most four critical or 41 routine pages.
  Settings inspect two slots and sample again before watchdog startup.
* Finite page counts bound the amount of work even with a broken
  timer. A counter cannot detect a stall spanning an exact full wrap.
  No watchdog is active during this scan. Reconcile sticky reset flags,
  ownership and real startup timing before using a physical adapter.
  Do not assume the per-boot latch or an unverified mailbox survives
  reset. Exercise interruption on both sides of consumption separately.

### Replay checks

The journal replay checks one tick inside and exactly at the deadline,
four cumulative 25 ms intervals, a stopped downcounter and USB clock
activation during a scan. The USB change is rejected at sample three
where it is injected. Initial DMA, USB, mixed reset flags and an invalid
option inverse are also denied. After a stale request the same CPU
retries with corrected data first without and then with a rewritten
grant. Both attempts return rejected with no key, watchdog or media
activity. The ordinary attached store retains its existing path.

Use `bash mountweazle/quality/rust.sh check` and `probe_window.py
--emulate` with `MW_STACK_REPORT`. The host gate passed 533 test
executions and 39 formatting checks. Two additional instruction limits
apply to the linked fixture. They are regression checks over the tested
inputs, independent of injected elapsed time or oscillator accuracy.

| Maximum measured Thumb instructions | Both builds | Regression limit |
|---|---:|---:|
| Entry through watchdog start | 1,334,236 | 1,600,000 |
| One planning page | 30,966 | 40,000 |
| Normal journal turn | 37,533 | 40,000 |

| Private store link | Production | Debug | Change per build |
|---|---:|---:|---:|
| Application load / 131,072 B | 91,856 | 93,464 | +324 |
| Lower SRAM / 32,768 B | 24,056 | 24,184 | +344 |
| Maintenance stack / 4,096 B | 1,248 | 1,248 | −8 |

All 18 ARM profiles passed, including 60 detached cases per build and
ten cold and ten watchdog recovery boots per build. The largest complete
successful transaction reached 3,000,475 instructions. Startup and poll
stack peaks remain 2,108 and 1,000 bytes with a separate 1,024-byte
handler reservation. No additional persistent page, endpoint or DMA
channel is required. An extra production replay checked missing grants
for all three commands, the 216 MHz deadline and a simulated clock
change on sample three. The simulated clock source and watchdog ownership
remain unverified on hardware. No physical operation was performed.

## Interrupted handoff across reset

2026-12-24 UTC · #27 and #28 · MW-SEC-01, MW-LOG-02, MW-CFG-01/02
and MW-REL-02. Base `3ba0f9d88fc652752ff47d3f42e11f21cbbe99f9`,
stock `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`.
Same private emulator, AT32F403ACCT7 assumptions and
[physical write hold](#controller-and-recovery-review).

### Why the second check is needed

Before the processor stores zero into the retained mailbox, reset can
leave a valid grant and command behind. Startup also clears the BSS
variable that records a prior attempt. In a separate production-link
comparison, the previous image reached the first simulated unlock key
for settings and both journal pools given a clean software reset and
those inputs. The comparison stopped at that key. The revised image
returned rejected in all three cases without starting the watchdog.

The original private loader modeled a trusted producer by setting a separate
command word in zero-initialized BSS only for a fresh request. With
interrupts masked, SRAM code consumes that word before clearing the
mailbox grant. Both must match the requested operation. A critical
journal request cannot use a routine command even though they share
a journal grant. Replacing both words after rejection still fails the
per-boot attempt check.

No board code populates the new word. This guard assumes correct BSS
initialization and exclusive producer ownership. It is a scheduling
check, provides no authentication of payload contents, and cannot
detect a producer that wrongly reauthorizes an old command. A future
producer must construct a fresh validated request before arming it.
Never synthesize permission on boot from retained data.
The [subsequent admission checks](M1_BENCH_READINESS.md#private-maintenance-request-admission)
add independent page, generation and exact payload checks to that latch.

### Restart matrix

The emulator forks snapshots from successful compiled transactions,
then creates an independent CPU with new RAM, clean software reset
flags and no fresh command. Only the 55 simulated NOR pages and three
mailbox pages carry over. The checker validates that the command word
lies inside BSS, starts clear and is consumed before the mailbox store.
Each attempt must return rejected before planning or watchdog startup,
leave every NOR byte and the mailbox payload unchanged and clear the grant.

| Snapshot for each of three commands | Retained grant | Settings on ordinary restart |
|---|---|---|
| Immediately before the mailbox clear | Intact | Previous |
| Start of planning | Cleared | Previous |
| Before watchdog start | Cleared | Previous |
| Verified erase | Cleared | Previous |
| First programmed halfword verified | Cleared | Previous |
| Commit marker verified | Cleared | New |

Settings snapshots additionally pass through normal foreground startup
to check generation, payload checksum, USB operation and unchanged NOR.
Journal snapshots establish replay refusal and unchanged bytes.
The [fresh append checks](#journal-continuity-after-interruption) below
cover sequence recovery. These cuts occur between controller operations. They
do not establish behavior during a physical brownout or an in-flight erase.

### Measurements

The host gate (`bash mountweazle/quality/rust.sh check`) passed 533 test
executions and 39 formatting checks. The linked journal replay
(`probe_window.py --emulate` with `MW_STACK_REPORT`) passed 18 profiles.
Both builds passed 79 maintenance cases each, comprising the previous
60, one mismatched command and 18 fresh-CPU refusals. The six settings
snapshots also passed independent foreground recovery in each build.

| Private store link | Production | Debug | Change per build |
|---|---:|---:|---:|
| Application load / 131,072 B | 91,872 | 93,480 | +16 |
| Lower SRAM / 32,768 B | 24,056 | 24,184 | 0 |
| Maintenance stack / 4,096 B | 1,248 | 1,248 | 0 |

The command word occupies four bytes within existing alignment slack.
Startup through watchdog start peaked at 1,334,242 of 1,600,000 Thumb
instructions. The largest planning page remained at 30,966 of 40,000.
The longest successful transaction used 3,000,481 instructions. The
journal poll remained at 37,533 of 40,000. No additional persistent
page, endpoint or DMA channel is needed. No board access occurred.

## Journal continuity after interruption

2026-12-24 UTC · #27 and #28 · MW-SEC-01, MW-LOG-02, MW-CFG-01/02
and MW-REL-02. Base `1b2a26c79901a3b658b68495cabf4691484aa59b`
and stock `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. The
[controller review](#controller-and-recovery-review) identifies the
V4.1 AT32F403ACCT7 references. Only simulated NOR was exercised.

### Why a blank page stopped the next append

After a verified erase and restart, the journal service saw a blank
destination and requested the first program halfword directly. The SRAM
guard had no record of an erase for this boot. It correctly waited for
the watchdog before unlocking the controller. No key or write was issued.

The detached adapter now requests a fresh erase through the ordinary
journal service. Its requirement clears only after the SRAM erase and
blank check return. This costs one extra erase when a prior boot already
erased that page. The service counts it against the erase workload.
The SRAM guard still enforces one admitted page and increasing offsets.
Ordinary backends can still reuse a blank page or finish a matching body.
Host tests cover the blank destination and a matching uncommitted body.

An independent emulator issue masked the watchdog stop. Observing the
target during the conditional Thumb marker load caused an early planning
rejection under Unicorn. The read observer now starts at erase launch.
It still counts every blank-check byte and every programmed pair before
the corresponding watchdog refresh. Address and write hooks stay active
from entry. No CPU flags or firmware results are patched.

### Fresh authorization and journal generations

Start with full critical and routine rings, then interrupt a real linked
transaction in the emulator. First reboot with just the retained mailbox
and require refusal without a NOR change. Compare all 45 journal pages
with the expected snapshot. Boot again with a fresh command and grant.
Synthetic boot IDs distinguish the original records (1), interrupted
event (2) and fresh event (3). IDs label events and confer no authority.

| Cut | First fresh critical slot / generation | First fresh routine slot / generation |
|---|---|---|
| Before grant clear, planning or before watchdog | 0 / 5 | 0 / 42 |
| Verified erase or first verified halfword | 0 / 5 | 0 / 42 |
| Verified commit marker | 1 / 6 | 1 / 43 |

Slots are relative to each ring. Erasing slot zero can lose the oldest
record. A missing marker leaves the next generation available. A valid
marker preserves the interrupted event and advances the destination.
The fresh event starts at sequence one within its own boot. Compare
the complete record including kind, boot ID, sequence, timestamp, padding,
CRC and marker. Require every byte outside the target page to stay
unchanged, including settings and the other ring.

These checks cover interruptions between verified operations. Physical
brownouts, in-flight pulses and real boot identity remain unqualified.

### Replay results

Run `bash mountweazle/quality/rust.sh` in check, coverage, branches and
asan modes. The host runs passed 537 test executions, 39 formatting
checks and 267 AddressSanitizer tests. Coverage reached 99.68% of lines
and 93.95% of branches. The reviewed acknowledgement guard moved to
line 265. The missed-line and branch ceilings stayed unchanged.

With `MW_STACK_REPORT` enabled, run `probe_window.py --emulate`.
Both builds passed 91 maintenance cases each, including 18 stale
refusals and 12 fresh appends. All 18 profiles stayed within budget.

| Private store link | Production | Debug | Change per build |
|---|---:|---:|---:|
| Application load / 131,072 B | 91,832 | 93,440 | −40 |
| Lower SRAM / 32,768 B | 24,056 | 24,184 | 0 |
| Maintenance stack / 4,096 B | 1,248 | 1,248 | 0 |

Measured peaks in Thumb instructions were 1,334,290 of 1,600,000 for
startup, 30,967 of 40,000 for one planning page and 37,534 of 40,000
for a journal poll. The longest successful maintenance run took
2,998,455 instructions. These counts describe the simulated workload.
No board, physical drive or persistent flash was accessed.

## Journal history and generation limits

2026-12-24 UTC · #27 and #28 · MW-LOG-02, MW-SEC-01, MW-REL-02.
Base `3670224f6ade97eddf849ee94fbb74d9850de7c7` and stock
`e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. These tests exercise
the existing linked maintenance entry and host planner. No runtime
code or on-disk format changed.

### Refusal before controller unlock

For each case, boot a new emulated CPU with valid ownership, a fresh
command and the same settings and sibling journal. Change only the
selected ring. Use the four critical pages and 41 routine pages in turn.
For the first four cases, construct committed records with correct CRCs.
Place the contradiction on the last page to catch premature acceptance.

| Last page or ring condition | Reason to refuse |
|---|---|
| Exact copy of the first page | Two slots claim generation one |
| Generation one with a different boot ID | The copies disagree about the event |
| Generation one beyond the ring length | The record belongs in slot zero |
| Generation twice the ring length | Slot alignment agrees, but the surviving generations span more than one ring |
| All pages contain only the first programmed pair | No valid record or blank page establishes a destination |

Check that planning sampled the clock at startup and once per page.
Require a consumed offer and grant, a rejected return, no watchdog
start, no controller key or erase/program launch, a locked controller
and all 55 simulated NOR pages byte-identical.

### Final legal append and the following boot

Start with a rotated, full ring whose newest generation is
`0xFFFFFFFE` in slot zero. The linked writer must put `0xFFFFFFFF`
in slot one. Verify the entire new record and all bytes outside that
page. Carry the resulting NOR into a fresh CPU with a new boot ID and
grant. It must refuse the next append under the same checks above.
This separates accepting the maximum from wrapping through zero.

The ARM entry exposes a common rejection result. Host tests additionally
check the planner's precise `Damaged` and `FullGeneration` errors at all
45 rotations across both ring sizes. They cover a blank oldest slot
before and after the counter reaches its maximum. The compact host pages
exercise ordering while the linked trials use full 2,048-byte pages.

### Verification

The host quality script passed check, coverage, branches and asan modes
with 539 test executions, 39 formatting checks, 268 AddressSanitizer
tests, 99.68% line coverage and 93.95% branch coverage. The 45 rotations
are cases within one test, run in both host profiles.

The linked replay (`probe_window.py --emulate` with `MW_STACK_REPORT`)
passed 18 profiles. Each build ran 105 maintenance cases, including
ten history refusals, two final legal appends and two overflow refusals
in addition to the previous 91. The private store links used 91,832
and 93,440 application bytes and 24,056 and 24,184 lower SRAM bytes
for production and debug respectively. Maintenance stack remained
1,248 of 4,096 bytes. Startup peaked at 1,334,290 of 1,600,000 Thumb
instructions and one planning page at 30,967 of 40,000. No board,
physical flash or media access occurred. These trials do not qualify
real power loss or establish a field procedure for an exhausted ring.

## Journal pool isolation

2026-12-24 UTC · #27 and #28 · MW-LOG-02, MW-SEC-01, MW-CFG-01/02,
ADR-012/015. Base `fd0bc58dfee3749f0d18e8b037bccfcb13c3537e`
and stock `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`.

### Failure and correction

With a conflicting critical history, a queued critical event repeatedly
won selection and failed planning. A routine event could wait forever.
The host regression reproduced a second `Damaged` result when the routine
batch should have started. The private foreground also treated any planner
error as a failed controller and stopped servicing both queues.

* Only `Damaged` and `FullGeneration` during journal planning get the
  local refusal path. The foreground reports rejection. No operation
  has started and the failed queue keeps its event in volatile memory.
* After a critical refusal a waiting routine batch gets priority through
  its scan. The priority exception clears on admission. An active batch
  still owns the controller through readback. With no routine work, a
  later safe window can retry the critical scan.
* The failed event stays in its original pool. It can still be lost
  on reset or contribute to queue pressure. No automatic repair, counter
  reset or transfer between pools occurs.
* A closed window cannot launch writes. Timeout and protection faults
  still quarantine the shared controller. A local refusal does not make
  settings submission safe while journal work remains pending.

### Test cases

Run `bash mountweazle/quality/rust.sh` in check, coverage, branches and
asan modes. The host regression covers both pools, both failure reasons
and both snapshot and incremental scanners. It checks the original event,
a closed window, the healthy record and the complete operation list.
A separate core test corrupts both attempts at body readback in one
pool and checks that its sibling can commit while the failed service
remains volatile. It repeats with the pools reversed.
The host runs passed 543 test executions, 39 formatting checks and 270
AddressSanitizer tests. Line and branch coverage reached 99.68% and 94.07%.
The same reviewed acknowledgement guard moved to line 270.

Run `probe_window.py --emulate` with `MW_STACK_REPORT`. Reuse the pages
from the rejected stale-epoch and exhausted-generation trials above.
For each direction compare an independently authorized detached append
with a foreground owner that encounters both queues on the same boot.

| Refused pool | Healthy pool | Expected first slot in store | Generation |
|---|---|---:|---:|
| Critical | Routine | 12 | 42 |
| Routine | Critical | 8 | 5 |

The detached replay checks the full new page. In the foreground, require
the first refusal with no byte changed, pause with a closed window, queue
the healthy event and wait for the refused queue to surface again. Check
the committed record header, event kind, boot ID, CRC and marker. Compare
every other byte of the 55-page store, the active settings generation and
checksum, both USB storage responses and the RAM guard.

### Results

All 18 ARM profiles passed. Each build ran 109 detached maintenance
cases (the previous 105 plus four healthy sibling grants) and four
same-boot isolation cases. All eight healthy appends per build passed.
The refused pages and active settings stayed unchanged. No physical
board, flash or media was accessed.

The private store links grew by 280 bytes each to 92,112 production
and 93,720 debug bytes of 131,072. Lower SRAM stayed at 24,056 and
24,184 bytes respectively. In the separate 49,152-byte link checks,
the tightest production and debug variants had 64 and 36 bytes free.
The poll and maintenance stack peaks each grew by eight bytes to
1,008 and 1,256 of 4,096 bytes. The journal turn peaked at 37,539 of
40,000 Thumb instructions. All existing limits remain in force.

Monitor the hosted ARM step on the next push. The preceding run at
[fd0bc58](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/51518824387)
used 9 minutes 11 seconds of the 10-minute allowance before these extra cases.

## Crash reports and settings with a compromised journal

2026-12-24 UTC · #27 and #28 · MW-LOG-02, MW-CFG-01/02.
Base `2cd44ec2c2bcc67a003e4d885206b4810d89bf66`. Test changes only.
The firmware under test is unchanged. All pages and resets are simulated.

### Retained report

The ARM fixture reuses each refused history from the isolation tests.
The damaged case contains a conflicting epoch. The exhausted case has
already committed generation `0xffffffff`. Each starts from the same
generation 1 settings. On the second boot the emulator supplies the same
valid mailbox again to check retry and lost acknowledgement behavior.

| Failed pool | First boot | Replay after settings activation |
|---|---|---|
| Critical, either failure | Refuse twice and keep every mailbox byte | Refuse again without changing the store |
| Routine, either failure | Archive and verify critical generation 5 in slot 8 before retirement | Recognize the matching record and retire without another write |

The host regression seeds an existing crash at the critical generation
limit. A consistent ring still returns the saved text. A matching report
can retire, while a different report stays in RAM. A conflicting history
blocks the diagnostic snapshot and retirement even for a matching report.
Repeated refusal emits one runtime `JournalUnavailable` and leaves both
queues idle. No new journal write is scheduled for that warning.

An unsaved report in retained RAM can be lost on power removal. Replaying
the mailbox tests the recovery decision, not electrical retention.

### Settings ownership

A valid settings request returns busy while a rejected journal event
remains queued. In a separate startup with the same damaged pages and
no pending events, the settings writer can reserve the controller.
Archive attempts return busy during this reservation. Compare every
byte of the 55-page store against the expected changes to the alternate
settings slot and, when available, the critical crash slot. Check the
mailbox again after the settings write.

The running generation remains 1 with the original SCSI settings. A new
emulated CPU boots from the resulting pages, selects generation 2 with
the expected UFI settings checksum and serves both synthetic storage
interfaces. This exercises firmware selection in emulation only.

### Reproduction

Use the host and ARM commands in the preceding section. The host checks
passed 545 test executions, 271 AddressSanitizer tests and 39 formatting
tests. Line coverage was 99.68% and branch coverage was 94.14%.

All 18 linked ARM profiles passed. Production and debug each passed
four degraded startup trials and four activation boots. Both measured
285,366 of 320,000 Thumb instructions for the longest archive scan in
the store SCSI profile. The journal turn remained at 37,539 of 40,000.
No measured stack peak changed from the preceding isolation replay.

## Detached supply warnings and 144 MHz admission

2026-12-30 UTC · [#94](https://github.com/Jaegermeiste/mountweazle-firmware/issues/94)
under [#90](https://github.com/Jaegermeiste/mountweazle-firmware/issues/90)
for #67 and #68 · MW-LOG-01, MW-CFG-02 · ADR-012 and ADR-015.

This supersedes the earlier dual-frequency maintenance trials. Only the
private detached transaction uses this gate. Ordinary USB operation and
stock startup are unchanged. The issuer still targets synthetic NOR.

### Clock and monitor ownership

For the V4.1 AT32F403A, DS 2.04 tables 13–16 limit HCLK to 180 MHz
below 3.1 V without SPIM. Even the highest monitor setting can trip
as low as 2.66 V on a falling rail. The check cannot protect 216 MHz.
The boot owner must establish 144 MHz before admission. The transaction
never switches a live clock. It checks the reported frequency, PLL and
crystal ready bits, bypass, the complete clock configuration and automatic
stepping. The accepted profile uses the V4.1 8 MHz crystal, PLL ×18,
AHB /1, APB1 and APB2 /2 and SysTick at HCLK /8 for the deadlines.
Register agreement does not measure actual oscillator frequency.

RM 2.06 §§3.4, 3.7, 4.3 and 8.3 describe the PVM, CRM and EXINT
registers. The emulator supplies a settled monitor and an exclusively
owned line 16 with both edges and interrupt detection enabled. Maintenance
reads the level and pending flag and never clears the flag. Physical startup
still needs to establish this ownership without a competing handler. The
simulation injects status directly and assumes no analog response time.

### Failure handling

A low sample during a busy poll invalidates the result even if the next
sample is clear. Stay in SRAM through busy, relock when idle, then wait
for the independent watchdog. Check the gate again after the unlock
keys, before each watchdog refresh and before normal reset. A recovered
level with an edge still pending also fails. Before arming, invalid
conditions consume the offer and refuse the operation.

The previous code could refresh the watchdog after a warning and request
normal reset after the final marker. The regression checks watchdog expiry,
lock state, key and feed counts, and the entire store against the equivalent
nominal cut. A final marker can already be durable. Recovery must scan
the pages even after a watchdog reset.

### Reproduction and limits

Run each build from the repository root with the pinned emulator Python.

```sh
for build in prod debug; do
    python3 -Bu mountweazle/probes/journal-sram/probe_window.py --emulate --arm-build "$build" || exit 1
done
```

For settings replacement, both journal pools, provisioning and first
installation recovery, inject a one-poll or sustained low during erase,
first program and final program. Inject pending edges separately at final
relock, readback and exit. The final operation number comes from the
successful marker write. A separate injection after the unlock keys
requires a relock without launching any operation.

The checks are discrete observations. They cannot guarantee detection of
a physical pulse between reads or eliminate the interval between a check
and a register write. Before any real write, #90 requires independent
verification of clock and flash timing, monitor settling, edge capture,
warning response and rail hold-up. A 60 mV worst-case static margin above
2.6 V gives no guarantee of energy for an in-flight erase. No physical
voltage variation, firmware programming or target access was performed.

### Local ARM results on the ecbc78b base

Each build passed 30 busy-warning cases, 15 late warning cases, one
warning between unlock and launch, 10 independent fast-clock refusals
and 150 pre-operation gate failures. An additional local replay set
both the reported clock and the PLL to 216 MHz for all five commands,
then changed the PLL alone after unlock, during final verification and
at exit. Both builds refused all five starts and took the watchdog path
in all 15 late changes. The extra comparison used a local harness.

All 18 stack and interrupt profiles passed. Peak measured thread use
was 2,108 of 4,096 bytes and maintenance remained at 1,256 bytes.
The isolated three-sample control took 194 of 256 allowed instructions.
The linked store fixtures added 84 bytes of flash and 128 bytes of
static SRAM relative to ecbc78b. No resource ceilings changed.

| Store fixture | Flash bytes out of 131,072 | Static SRAM bytes out of 32,768 |
|---|---:|---:|
| Production | 93,264 | 26,448 |
| Debug | 94,872 | 26,576 |

### Fixed-supply warning control

On 2026-12-30 UTC, the private 1,688-byte SRAM control used the maintenance
gate from `b1ab04c` on a V4.1 with direct SWD, external power and both
the GW data cable and drives disconnected. The image SHA-256 was
`d3b569b76d812a682a60e18474caec35932f1f91e40946c966d58d72d4b47529`.
Offline checks covered nominal operation, 12 negative cases and 22 loader
scenarios. No flash destination or programming routine was present.

| Observation | Result |
|---|---|
| Monitor enabled at fixed supply | All 16 samples had the low-voltage flag clear. |
| Stock clock configuration 0xa869e40a | Gate refused the 216 MHz profile. |
| Temporary configuration 0xa845e40a | Gate refused a stale 216 MHz report, then accepted 144 MHz. |
| Software trigger with interrupts masked | EXINT16 pending changed from zero to 0x10000 and stayed set across refusal. Live voltage status remained clear. |
| Independent watchdog started before injection and left unserviced | Reset flags changed from 0x0c000000 to 0x2c000000. Stock resumed at VTOR 0x08004000 with the original clock configuration. |
| Full reads before and after | All 262,144 bytes matched both independent stock backups. |

This isolates the admission check and watchdog reset. The fixture deliberately
withheld watchdog refresh. It did not exercise the full transaction during a
flash pulse. Clock values come from register settings. No rail or oscillator
timing was measured. #90 still blocks #67 and #68 pending a separately
reviewed fixture for monitor settling, real trip and release edges, clock
margin and hold-up, including any backfeed through SWD.

### Best-effort brownout handling and interrupted pages

2026-12-30 UTC · #90, #67 and #68 · MW-LOG-01, MW-CFG-02.
This follow-up on `ff35c4d` limits the M1 review to detection and
fault containment. Keep the existing refusal checks. No additional
ADC driver, flash format change or new board dependency is needed.
A physical guarantee through loss of power remains outside the evidence.
The preceding physical qualification plan describes the tests that would
be needed to make that stronger claim.

#### Timed SRAM control

The private 2,024-byte image (SHA-256
`cb76b5771225e9b49e3e776a2ae68d2a62f9de5b9b4681f3cbe95972163b6f70`)
ran once on V4.1 with direct SWD, fixed external power, GW USB and
drives disconnected. The monitor flag was clear before enable, on the
first read after enable and at all 16 later samples. That observation
cannot bound settling time. The AT32F403A DS 2.04 table 54 reference
range of 1.16–1.24 V would introduce about ±110 mV of uncertainty at
3.3 V if interpreted as 1.20 V without calibration. We omitted the ADC.

The control refused the stock 216 MHz profile and stale frequency report.
At the matching 144 MHz profile it measured the existing admission
predicate using the core cycle counter. It then armed the watchdog,
checked admission before each of 32 SRAM additions (sum 496), issued
the EXINT16 software trigger and immediately polled again.

| Interval | Raw cycles | Approximate time at 144 MHz |
|---|---:|---:|
| Back-to-back counter reads | 1 | 0.007 µs |
| Accepted check, range over 32 samples | 176–178 | 1.22–1.24 µs |
| Trigger through barrier and first refusal | 215 | 1.49 µs |
| Second refusal | 178 | 1.24 µs |

No overhead was subtracted. The last two intervals are single observations.
The timing excludes analog detection and time waiting for a polling
opportunity. EXINT16 remained pending with PVMOF clear. The counter
state was restored and deliberate non-service of the watchdog returned
to stock (reset flags 0x0c000000 → 0x2c000000). Before and after, all
262,144 bytes matched both backups. No flash operation ran on hardware.

#### Recovery boundary

The settings writer selects the other slot and checks the page before
and after the final marker. Each journal rotates within its own pool.
The critical archive retires a retained crash only after finding a
verified copy. Volatile pending records can still be lost on power loss.
No extra on-device recovery code was required.

The ARM regression combines three damaged destinations with each of
settings replacement, critical append and routine append. It models
a partial erase leaving the old stamp intact, a torn second body pair
and one bit missing from the new stamp. Each damaged image is deliberately
paired with a stale intact mailbox. Boot must refuse replay without
unlocking. A fresh grant must match the independent page plan and preserve
every other byte. Settings also boot after watchdog reset with the previous
generation and payload checksum. These are synthetic, page-local faults.
They do not prove that a real power failure confines damage to one page.

For M1 acceptance, distinguish the demonstrated best-effort response
from guaranteed operation below the specified voltage. Preserve the
144 MHz restriction, require a valid monitor and independent recovery,
and refuse further work after a detected warning. A warning cannot undo
a completed marker or guarantee completion of an in-flight erase.
Any physical programming remains a separate decision under #67 and #68.

Local checks used the existing #94 production and debug store images,
unchanged by the documentation commit. Each passed the full detached
maintenance generator and all 22 resulting foreground restarts, including
10 with watchdog flags. The nine new damaged images accounted for three
settings restarts in each build. Host checks passed all 41 cases with
`cargo test --offline --locked --test journal_pools --test persistence`
from `mountweazle/crates/core`. The private timing control passed 16
emulated cases and 22 loader checks. Only the emulator regression is
part of the supported test suite. No linked firmware bytes changed.

#### Grouping future SRAM checks

Keep both boards powered together during supervised, compatible trials.
Close the SWD session and verify stock between images. Schedule the
watchdog test last. The current loader refuses a pre-existing watchdog
flag so the new reset can be attributed to the run. An ordinary reset
does not establish a new power-on baseline. RM 2.06 §4.3.10 documents
software clearing via RSTFC. This trial never cleared the flags. Preserve
the evidence and qualify any such change separately before using it.
Reserve physical interventions for cold-start evidence, changes to the
wiring or USB connection under test, recovery, and final shutdown.
