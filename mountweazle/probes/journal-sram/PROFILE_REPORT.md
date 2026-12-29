# Compare ARM replay profiles

[M2 task #80](https://github.com/Jaegermeiste/mountweazle-firmware/issues/80)
uses the existing production and debug reports. The host reads the files
after the replay. It adds no target code, hooks or performance thresholds.

Download the two successful runs' `m0-link-evidence` artifacts into separate
directories. From the repository root, compare the snapshots.

```sh
probe=mountweazle/probes/journal-sram
python3 -B "$probe/profile_report.py" compare before/profile-report.json after/profile-report.json
```

Each change lists the build and workload, metric, old value, new value and
signed difference (after minus before). Stack use and capacity are in
bytes. Instruction maxima measure work observed during the replay.
They do not predict wall time. A zero handler count does not prove that
the hardware interrupt stack was unused. Unknown IRQ peaks stay in the
`unknown` list, even if the other snapshot contains a measurement.

## Existing artifacts

For older runs with only `m1-stacks`, supply the producing commit, tool
versions and workload identity from the run records. Use the same workload
ID only after checking the replay inputs and measurement rules. Save the
output outside the source directory.

```sh
python3 -B "$probe/profile_report.py" capture m1-stacks \
    --revision "$SOURCE_COMMIT" --toolchain "$BUILD_TOOLS" \
    --workload "$REPLAY_ID" > profile-report.json
```

CI hashes the emulator scripts, profile collector and replay launcher.
Changes to those files require a fresh baseline. External fixtures and
build flags outside those files still need review. The tool rejects
different workload and toolchain identities, missing cases and changed
metric sets. Run `python3 -B "$probe/test_profile_report.py"` for host
checks without hardware.

## Check trace fidelity before interpreting hot paths

M2 [#79](https://github.com/Jaegermeiste/mountweazle-firmware/issues/79)
lives on `profiler-dev`. The linkage workflow uses the same pinned Arm tools
and source revision across the jobs.

* `arm-replay (prod)` and `arm-replay (debug)` run independently, each
  with nine cases, a 20-minute replay limit and the original instruction
  budgets. A failure leaves the other job running. Inspect `m1-arm-prod`
  or `m1-arm-debug` for logs and available reports, retained for seven days.
* `at32f4` requires both jobs to succeed. It checks the source revision,
  toolchain and workload identities, validates all cases and interrupt
  models, then combines the logs in production/debug order. The existing
  `m0-link-evidence` artifact contains the full 18-case report and link proof.
* `profiler` runs in parallel on profiler branch pushes and manual linkage
  runs. It builds the read-only SCSI and shared-store links for each
  build and runs the two USB timelines and six paired journal trials.
  Inspect `profiler-evidence` for the log and traces, including partial
  evidence on failure. A successful profiler job alone cannot qualify M1.

For a local replay, use the isolated Unicorn environment from the
linkage workflow. By default `--emulate` still runs both builds. Add
`--arm-build prod` or `--arm-build debug` to reproduce a single matrix
job. Give each build its own output directories. Only a complete combined
run qualifies for comparisons. The trace output directory must be new.

```sh
probe=mountweazle/probes/journal-sram
out=$(mktemp -d)
MW_STACK_REPORT="$out/m1-stacks" MW_IRQ_REPORT="$out/m1-irq" \
    "$emu/bin/python" -Bu "$probe/probe_window.py" --emulate

"$emu/bin/python" -B "$probe/test_profile_trace.py"
"$emu/bin/python" -Bu "$probe/probe_window.py" --profile-only "$out/m2-traces"
python3 -B "$probe/profile_evidence.py" --traces-only "$out/m2-traces"
```

Use the capture command above with the exact revision and toolchain.
The linkage workflow hashes the launcher, emulator, stack collector,
trace and event modules to identify the workload. Check the complete
stack and interrupt set after capture.

```sh
python3 -B "$probe/profile_evidence.py" --stacks-only "$out/profile-report.json" "$out/m1-irq"
```

### Read a replay summary

For the split CI artifacts, point the commands at the two extracted
directories from a single workflow run. Each command checks its input
before printing costs. Neither command needs Unicorn or a connected device.

```sh
python3 -B "$probe/profile_evidence.py" --summary --traces-only profiler-evidence/m2-traces
python3 -B "$probe/profile_evidence.py" --summary --stacks-only \
    m0-link-evidence/profile-report.json m0-link-evidence/m1-irq
```

Use `--legacy-traces` with the first command only for older USB files
without a build field or service summary. It identifies builds by
filename and counts only complete sequences in the retained window.
Current evidence requires the matching build and full IRQ coverage.

Each USB sample requires consecutive IRQ, publication and foreground
markers on the same endpoint. A missing marker, reset or endpoint
change breaks the sequence. Before dropping any events the recorder
updates totals, minima and maxima for the handler, service and combined
work, using one accumulator per endpoint and three recent events.
The combined maximum comes from one observed sequence. Adding the two
component maxima could mix different calls. All costs count emulated
instructions. No USB wire time or host scheduling delay is included.

For each journal operation the top three symbols are ranked by exclusive
instruction share. Inspect the printed flags before interpreting the
ranking. Compiler-generated functions can serve several callers. Stack
headroom covers only workloads with observed handler bodies, and
minimum free space on each stack can come from different cases.

### Paired execution · #81

For each production and debug link, the critical append, routine append
and injected program failure run twice on fresh emulated CPUs. Both runs
keep the memory model, watchdog, stack checks and existing instruction
budgets. Only the second enables extra block, instruction and narrow
memory hooks. Both must match on the return register, terminal general
and control registers, modeled controller state, ordered peripheral and
store writes, entire emulated store and all writable mappings. An
unexpected difference fails the run even when the returned result agrees.

Use only rows marked `matched`. A failed traced run retains its last 16
instruction addresses, terminal PC, operation, build and status. A failed
control stops before tracing and may have only a terminal PC. Compared
memory, register values, write data and USB payloads stay out of JSON.
The tests change each equality check independently and inject an invalid
Thumb instruction.

### Hot paths and the optional M2 checkout · #82

The independent drive replay consumes a trusted local M2 simulation
checkout with its locked Cargo dependencies. It builds temporary Thumb
ELFs for Unicorn. There is no device loader or hardware initialization.
Run from the profiler worktree, using a different empty folder for each
invocation. This requires the Thumb target and GNU Arm binutils.

```sh
"$emu/bin/python" -B "$probe/profile_drive.py" ../mountweazle-m2-drive-simulation "$out/drives"
```

Check `manifest.json` for completion, source revision, local edits,
observer identity, compiler, emulator and image hashes. The cases cover
double stepping at the last legal cylinder and one beyond it, plus
128 duplicate wakeups and a late seek callback on each drive. Each late
callback must produce one step, reschedule from the observed time and
leave writing disabled.

* Blocks count Unicorn block entries. Functions use sized symbols from
  the linked ELF. Exclusive counts charge the current function. Inclusive
  counts also charge callees. Linked calls use Thumb BL or BLX register
  and the expected return PC. A tail transfer may enter a routine without
  increasing its call count. Inlining follows the generated instructions.
* `tail-or-unresolved` flags an unlinked transition, `unknown-symbol` a
  gap in the symbol map and `partial` a failure or unfinished chain,
  including modeled reset stops. Treat these stacks as estimates.
  `truncated` means a top-64 table omitted rows. The depth cap is 64.
* Traffic counts bytes observed in selected ranges. Journal traces use
  timer, status and watchdog registers. Drive traces measure writes to
  the top 4 KiB of the synthetic stack. `--stack-access off` keeps call
  and block tracing. The `read` and `both` modes are negative controls.
  A failed comparison remains a failure. Never use it for optimization.

### Stack interpretation · #83

The interrupt files preserve handler call counts and the largest observed
handler body separately from stack capacities and guards. No observed
call leaves the body unknown. For a basic exception the model adds 32
bytes and allows a further four bytes for alignment. It charges the
first frame to the interrupted thread and subsequent frames to the
interrupt stack. Depth two repeats the measured body as a scenario.
It does not establish nesting eligibility, floating-point stacking or
actual hardware peaks. The nested fixture executes Thumb pushes and pops
around host-inserted frames and checks both guard regions. Existing
guard corruption and instruction budget tests still run.

### USB and wait attribution · #84

The SCSI exercise records 32-bit instruction counts, wraps, sequence
numbers and loss. The window keeps the first 64 and last 192 events.
A sequence jump marks omitted observations. Do not infer a latency
across that jump. The IRQ publication marker is the return of the
handler. Foreground completion is the return of the service call.
Endpoint zero setup records only request type and request code. Bus
reset, class reset and attachment are separate events. The fixture
deliberately injects repeated resets. No PC restart is inferred.

For a future independent capture, match a distinctive ordered sequence
of attach, bus reset, setup request pairs and endpoint completions on
both sides. Reject ambiguous matches. Keep host and wire timestamps
in their original clock domains. The replay has no measured host time.

Journal phases partition observed instructions among compute, flash
busy and watchdog waiting. A stop before instruction dispatch consumes
no instruction. Model-supplied flash microseconds and accelerated
watchdog counter units are separate values. Never add either to the
instruction total. Host durations measure only the emulator invocation.
They cannot establish MCU speed, electrical timing or PGO benefit.

## Explore a recording locally

Open `replay.html` from `profiler-evidence` in a browser. All scripts,
styles and data are embedded. No server or network access is needed.
To include stack utilization and drive workloads, extract the matching
`m0-link-evidence` artifact and generate a new file. Use the complete
output directory of `profile_drive.py` for `--drives`. Both switches are
optional. The output path must be new.

```sh
python3 -B "$probe/profile_view.py" profiler-evidence/m2-traces local-replay.html \
    --stacks m0-link-evidence --drives "$out/drives"
```

* **Call paths.** Choose a build and search for a symbol. Select a bar
  or a tree row to zoom. Selecting it again moves up one level. Call
  sites use the address of the linking instruction. The tree separates
  recursive frames and distinct call sites under each parent. Unresolved
  transitions preserve their return context but are never labeled calls.
  The trace holds up to 2,048 paths. Additional exclusive instructions
  go into the unattributed total. Tiny frames remain searchable.
* **Memory & stacks.** Choose a workload independently of the call view.
  Each selected region has up to 64 bins per monitored direction. The
  color scale is relative to that row. Select a cell for exact addresses
  and bytes. These counters reuse the existing narrow hooks and include
  activity omitted from the 64-row symbol rankings. Stack bars show
  measured thread peaks and separate two-deep model estimates. Missing
  observations stay unknown. Check the indicated source revisions before
  combining conclusions from separate artifacts.
* **USB timeline.** Filter by endpoint and event. Start and End select
  the retained windows. Select a marker or table row to center a zoom,
  then pan with the slider. Overlapping markers have individual rows.
  Hatching indicates observations that were dropped. Instruction counts
  include wrap correction and are local to the emulated sequence.

### Parent comparison on profiler-dev · #80

After the ordinary ARM replay, the push workflow looks up the first
parent SHA in successful push runs of this workflow on the same branch.
It reads just `profile-report.json` from the retained archive, checks
the embedded SHA and compares all 18 cases. See the job summary and
`profile-delta.json` for signed changes and unknowns. Growth in stack
or instruction maxima warrants review. Capacity changes have their
own label. There are no new performance thresholds. Missing evidence
or changed workload or toolchain produces an explicit no-comparison
result. Invalid evidence and changed metric sets fail validation.
The first push after changing the observer establishes a baseline.

### Conditional load diagnostic · #81

Run `"$emu/bin/python" -B "$probe/profile_hook_check.py"` or inspect
`hook-check.json` in the profiler artifact. Eight bytes of Thumb code
set Z, execute an IT EQ or NOP, load a word from the stack and return.
Each trial starts on a new Cortex-M4 emulator. The only callback is
empty. On Unicorn 2.1.4, both matching read modes changed the terminal
IT bits in xPSR for the conditional load. The NOP, nonmatching read
and write controls agreed with their unhooked reference. This isolates
an observer effect without explaining every emulator failure. A clean
result on a future version still requires paired workload validation.
Do not mask xPSR or enable stack reads by default.

### Local attribution · #82

The working tree based on `ee956cf53ac9e184142d34d7041038554f58b751`
recorded all 347,140 entries to `OUTLINED_FUNCTION_27` in the production
routine replay under `record::crc32_update`. Their combined exclusive
cost was 2,603,975 of 3,009,310 instructions (86.53%). Do not add the
helper cost again to the caller's inclusive total. This describes the
synthetic full-ring operation, without implying a target timing or
a change to integrity checks. Compiler-generated names can change
between builds.

### AT32F403A CRC comparison · #79 and #82

#### Board build and rollback

Select the AT32F403A explicitly when building the MountWeazle core for
GW V4.1. The CPU target alone does not identify the register map.

```sh
cd mountweazle/crates/core
cargo build --frozen --release --target thumbv7em-none-eabi --features at32f403a
```

The split foreground build selects this Cargo feature by default for
read-only, writable, diagnostic staging and shared-store variants. The
link checks for the actual `at32_crc::compute` symbol in each image.
The [register adapter](../../crates/at32-crc/src/lib.rs) is a local
dependency. Core retains `forbid(unsafe_code)`. The separate stock C
build, portable size controls and host tests keep their existing paths.

For rollback, omit the board feature and rebuild. For the replay use
`--no-hardware-crc` with `--emulate` or `--profile-only`. Neither path
changes the on-disk CRC format. From the repository root use separate output
directories and identify the CRC backend when naming a workload. A change
of backend is an intentional experiment, so keep it out of automatic
like-for-like regression comparisons.

```sh
probe=mountweazle/probes/journal-sram
out=$(mktemp -d)
"$emu/bin/python" -B "$probe/test_arm_crc.py"
"$emu/bin/python" -Bu "$probe/probe_window.py" --profile-only "$out/software" --no-hardware-crc
"$emu/bin/python" -Bu "$probe/probe_window.py" --profile-only "$out/peripheral" --hardware-crc
MW_STACK_REPORT="$out/stacks" MW_IRQ_REPORT="$out/irq" \
    "$emu/bin/python" -Bu "$probe/probe_window.py" --emulate --hardware-crc
```

The pinned AT32F403A/407/407A reference manual 2.06 (page 47,
§4.3.6 and chapter 10) distinguishes the general CRC peripheral from
the flash sector checker. The local manual and ES0002 2.0.17 B/C hashes
matched the reference manifest. The errata's SPI CRC discussion concerns
a different block.

For every whole checksum, including empty and unaligned slices,
`record::checksum` attempts the peripheral. This covers settings, backups
and journal records. The foreground enables the clock, sets the ISO-HDLC
polynomial and all-ones seed, and reverses each little-endian word with
RBIT. Zero to three trailing bytes go through byte writes to DATA in
address order, each bit-reversed (RM §10.3). The caller complements the
reversed result after clock release. No padding enters the checksum.

Exception context, a busy clock or a failed enable readback selects a
table-free software loop. Incremental CRC in retained crash handling,
diagnostic GPT assembly and status submission uses that loop directly.
Crash capture can interrupt an active checksum without disturbing it.
The image requires one privileged foreground owner of
CRC and AHB clock changes. The [startup assignment](../../../src/mcu/at32f4/stm32.c)
precedes foreground service. The [USB clock writes](../../../src/usb/hw_at32f4.c)
are specific to AT32F415. Recheck ownership before enabling DMA, another
clock writer or a second foreground owner. Detached flash-busy code
must stay independent of the adapter and its clock.

The Unicorn model checks clock gating, register widths and initialization,
and performs independent MSB-first polynomial division. It models only
the operations used here. The standalone Thumb test checks 325 checksum inputs
against host CRC-32, including unaligned slices, retained clock bits,
busy-unit, unavailable-clock and exception fallbacks. The local comparison on `ba19c19`
gave the same instruction counts in production and debug.

| Replay | Software | Peripheral | Reduction |
| --- | ---: | ---: | ---: |
| Critical journal | 699,131 | 396,609 | 43.27% |
| Routine journal | 3,009,310 | 671,640 | 77.68% |
| Watchdog fault | 2,832,359 | 494,689 | 82.53% |

Modeled flash writes, flash time and watchdog waits agreed across
backends. The shared-store growth link used 92,912 bytes of flash in
production and 94,520 in debug, each 160 fewer than its control. Static
SRAM was unchanged at 24,120 and 24,248 bytes respectively. These are
whole-link measurements. Unicorn does not charge silicon bus wait
states or CRC latency. Verify clock ownership, checksum equivalence and
DWT cycle counts on the actual MCU before considering a default change.

## CPU controls and remaining board evidence

The working tree based on `49b1e82` adds isolated AT32F403A controls.
They have no device access from the host. The image is outside the SWD
loader allowlist. No fault, peripheral or protection change is enabled in
stock firmware. Keep synthetic results separate from silicon evidence.

| Parent and task | Local evidence | Remaining check |
| --- | --- | --- |
| #79 → #87 DWT discovery | Absent, stopped, running, wrap and restoration controls | Review isolated control. #89 owns silicon measurements. |
| #79 → #88 bit-band gate | CRC parity and unrelated clock changes during a transfer | Review alias ownership. Check actual peripheral response in #89. |
| #33 → #89 CRC timing | Both execution orders, input validation and a bounded batch | Accepted on target. See the #89 batch below. |
| #27 → #67 → #90 supply admission | Journal and settings refusal before unlock, also blocking #68 | Qualify the supply monitor, settling time and voltage margin. |
| #32 → #91 MPU guards | Ownership, region programming, modeled boundaries and fault entry | Test real protection, stacking faults, reset and post-reset evidence. |
| #32 → #92 clock failure | Readiness, pending-source rejection, NMI acknowledgement and reset request | Qualify oscillator selection, safe outputs and actual recovery. |

### Reproduce without a probe

Use the CI emulator environment and the pinned Arm compiler. The tests
compile disposable images, run Thumb code, then discard the images.

```sh
probe=mountweazle/probes/journal-sram
"$emu/bin/python" -B "$probe/test_arm_crc.py"
"$emu/bin/python" -B "$probe/test_cpu_probe.py"
```

Run the full replay above with `--hardware-crc` and `--no-hardware-crc`, using
fresh report directories. The alias at 0x42420298 selects only bit 6
of CRM_AHBEN. It prevents a stale whole-word restore from clobbering
other clock changes. It cannot arbitrate two owners of the CRC unit.
The peripheral model rejects unexpected alias widths and values.

The isolated boot owner must provide a settled voltage monitor. The
private maintenance path checks the power clock, enable, threshold,
low-voltage flag and clock-failure flag during planning, claim and before
each controller unlock. The highest threshold is a simulation choice.
It cannot guarantee enough energy to finish an active pulse. Hardware
startup and settling remain unqualified. Each build exercises eight
late faults at three boundaries for settings replacement, both journal
pools, first installation and recovery. The 120 checks require the
controller to remain locked, no later key, launch or watchdog feed, and
all storage bytes unchanged from injection until watchdog expiry.

### One shared bench setup after separate approval

Keep the board USB data cable and drives disconnected. Use the direct
debugger and independent power. No target access, wiring, elevation or
flash writes are part of the offline runs. Before any target execution,
reconfirm wiring and recovery, review vector placement and peripheral
ownership, and qualify the exact image separately. Do not reuse the
old loader digest. Group these checks in order, resetting between controls.

1. Read device capabilities and confirm clocks and stock recovery. The
   timing entry owns the foreground with interrupts masked. It tests a
   running counter without resetting it, or restores a borrowed disabled
   counter. Check the DWT capability bits before interpreting results.
2. Time the paired CRC functions on synthetic bytes. The timing-only
   vector leaves the MPU and clock detector alone. Read 8 bytes at
   0x20025900 and 1,920 at 0x20026000 after completion. Validate both
   captures with `python3 cycle_report.py header.bin samples.bin`. Keep
   the image digest, MCU revision, clock settings and debugger state with
   the capture. The six observations per length and alignment alternate
   order. Report overhead separately. SRAM timings alone do not predict
   a flash-resident build. A failed batch has no usable timing result.
3. Verify monitor configuration and normal supply readings without
   enabling flash writes. Any controlled supply variation needs a
   separately reviewed procedure and appropriate equipment.
4. Leave deliberate faults until last. The separate fault entry needs
   an exclusive MPU, private vectors and an available external crystal.
   It uses two 64-byte no-access, execute-never regions. No software
   paint reader may access these guards. An emergency stack below the
   IRQ guard avoids depending on a valid exception frame. Verify reset
   recovery independently before any fault test. The emulator injects
   exception entry explicitly. It does not simulate automatic stacking,
   actual HEXT failover or physical reset. Never remove the crystal.
   Real clock loss and integration with actuator shutdown remain separate.

The isolated control linked to 2,160 bytes locally. Data, results and
stacks have separate SRAM reservations. Neither its interrupt handlers nor
its emergency stack are included in the normal foreground budget. Full
shared-store links with CRC enabled used 93,016 / 94,624 bytes of flash
and 24,184 / 24,312 bytes of static SRAM (production / debug). The
observed shared-store thread peak remained 2,108 bytes.

Sources checked against the pinned manifest for AT32F403A: RM 2.06
§1.1.2, §3.7, §4.1.4, §4.3 and chapter 10, DS 2.04 pp. 12–13 and 38,
ES0002 2.0.17 B/C, Arm DUI 0553B §4.5 and firmware library 2.2.3
CMSIS core_cm4.h (DWT and CoreDebug). No hardware qualification claimed.

## Local comparison · 2026-12-27

The #79 observer on the working tree based on
`ce96af4d35321b11fc8fac97b1c558b183cf7f06` used Unicorn 2.1.4 and
rustc 1.100.1 with clean M2 source
`c6c2afe9d4f3c1a2b11c15f1d685d1a163bcb018`. The drive workload
fingerprint was `713ba57d2ca48de14bebe28145e0929833d92d1a01ad3916d8ddeb03f703b4fd`.
Five runs of all eight cases with stack writes enabled matched their
controls. Instruction counts, attribution and byte counts repeated
exactly. With stack hooks off all eight comparisons also matched.

| Motion case, per drive | Instructions | Stack bytes written | Median host slowdown, drives 0 / 1 |
| --- | ---: | ---: | ---: |
| Release | 12,196 | 11,289 | 5.88× / 5.71× |
| Debug | 127,327 | 77,953 | 10.56× / 9.81× |

The instruction and timing figures come from the original experiment.
The byte column uses the subsequent address-bin replay of the same M2
images. The initial debug figure of 75,942 summed only the 64 largest
traffic rows and excluded 2,011 bytes. The release figure is unchanged.
Bytes count repeated writes, including reuse of the same addresses.
They do not measure the peak stack footprint.
The motion traces contain unresolved transfers and truncated rankings.
Use the totals for this workload and treat individual caller rankings
as estimates. The slowdown compares traced and control invocation times
on one host. Keep detailed tracing optional.

On the same release motion image, enabling stack reads alone produced
an invalid read after 3,983 observed instructions. Enabling both reads
and writes reached the end but failed register comparison. Neither
result is usable for profiling. Treat changes to observer ranges as a
new experiment requiring fresh comparisons.

## GW V4.1 consolidated bench record · 2026-12-29 UTC

Direct Treedix over SWD with hardware reset. External supply, GW USB and floppy bus disconnected. No flash programming. Base commits 680f56d, e758a92 and c6c2afe. Private test controls only.

| Issue | Observed result |
|---|---|
| #67, #68 | Stock hardware pulse reproduced SELECT fault. One sticky error clear restored the connection. Parked SRAM reset caught the stock boot vector and expected MSP. |
| #87, #88, #89 | Cycle counter active. Atomic CRC clock path returned to initial clock setting. 96 CRC-32 samples verified. |
| #90 | All 16 nominal supply readings clear. Watchdog marker and fresh reset flag observed. No threshold sweep or flash transaction. |
| #91 | Foreground and interrupt guard faults at 0x200267C0 and 0x200277C0. Invalid stacking produced MemManage status 0x10. |
| #92 | Clock detector armed. Software NMI returned via reset. Actual clock loss remains open. |

### CRC-32/ISO-HDLC on SRAM code and synthetic input

Medians in cycles after subtracting the 14-cycle sampling cost. Six pairs at each size and offset. The smallest tested size was 64 bytes.

| Bytes | Software aligned | Peripheral aligned | Software offset 1 | Peripheral offset 1 |
|---:|---:|---:|---:|---:|
| 64 | 1756 | 451 | 1756 | 563 |
| 65 | 1783 | 481 | 1783 | 593 |
| 66 | 1810 | 511 | 1810 | 623 |
| 67 | 1837 | 541 | 1837 | 653 |
| 128 | 3484 | 739 | 3484 | 963 |
| 512 | 13852 | 2467 | 13852 | 3363 |
| 2042 | 55162 | 9403 | 55162 | 12973 |
| 2048 | 55324 | 9379 | 55324 | 12963 |

### Exception during the session

The original WFI control returned repeated SRAM words and an invalid density reading while asleep. Hardware reset restored the original contents and a separate cleanup cleared debugger enable. The stock AHB configuration (RM 2.06 p. 68, SRAMEN) disables the SRAM clock in sleep. The awake comparison succeeded after replacing terminal WFI instructions with NOP. Treat this as evidence for awake capture only. Review the same issue before future low-power measurements.

All eight awake controls independently passed their subsequent full 256 KiB comparisons against both stock archives. These private controls establish isolated hardware behavior. Integrated release firmware, actual voltage and clock loss, physical writes and crash durability require separate evidence.

### Acceptance and reproduction limits

The published source baseline is e758a920d5955542cb92d5d3342661db7dbe3170.
The private controls differ from the published emulator fixtures. Their
terminal loops stayed awake for SWD readback. The initial sleeping capture
is excluded. The 14 ARM tests in test_cpu_probe.py and test_arm_crc.py
passed again at review. [#87](https://github.com/Jaegermeiste/mountweazle-firmware/issues/87)
and [#88](https://github.com/Jaegermeiste/mountweazle-firmware/issues/88)
meet their offline criteria. Concurrent unrelated gate changes were
injected in emulation. Silicon evidence covers the isolated clock path.

For [#89](https://github.com/Jaegermeiste/mountweazle-firmware/issues/89),
cycle_report.py checked the complete header, all checksums and both
execution orders. The aligned 512-byte speedup was 5.61×. The measured
range satisfied #89. No size threshold is required.

### [#93](https://github.com/Jaegermeiste/mountweazle-firmware/issues/93) · all-length ARM replay

The revised timing control accepts short inputs. The ARM tests check
the actual DATA transfer widths at four alignments against host zlib,
including a result read for the empty input. They also verify retained
capture and recovery with the clock idle and busy.

| Shared-store link | Previous accelerator | All lengths | Static SRAM |
| --- | ---: | ---: | ---: |
| Production | 93,016 B | 92,976 B | 24,184 B |
| Debug | 94,624 B | 94,584 B | 24,312 B |

The new link saves 40 bytes against the previous accelerator and 200
bytes against the software-only link (93,176 / 94,784 bytes). Production
and debug gave identical instruction counts. Modeled flash writes,
flash times and watchdog waits agreed between backends.

| Replay | Software instructions | AT32 instructions | Reduction | Calls to `at32_crc::compute` |
| --- | ---: | ---: | ---: | ---: |
| Critical | 699,457 | 396,693 | 43.29% | 11 |
| Routine | 3,010,080 | 670,540 | 77.72% | 85 |
| Watchdog | 2,832,925 | 493,385 | 82.58% | 85 |

Extending acceleration to incremental updates increased the previous
image by 24 bytes in a separate comparison. The earlier batch used software tails. Its cycle counts apply only to that batch.

Private awake image identities for comparison only. These hashes grant
no permission to load an image.

| Control | Bytes | SHA-256 |
|---|---:|---|
| timing | 2160 | `236081fa010b1018d843af460fa33f634355fd17d7dde58ac510642ff319d5cb` |
| park | 780 | `c6a03981afcdcc55d16e0c3d3801996221d7120dcf7aaf78b4fd7986931f615b` |
| supply | 1008 | `b5f88f3f4f240d3cd0f03cbcca43f2a0d533cb388efac02fd8b49b75595491fe` |
| watchdog | 1076 | `d0468a21b19d8929b190e8da440b90a6e472978585db6c3352d91645422cc084` |
| thread | 1100 | `73fda6177eee0df705a2c5a6f62c06fcf40b575d36573ca44f24dd0baee322a3` |
| irq | 1124 | `c3960843212073aa262b5aa428600877846f94fa2b2d440cdac37375ebf0baa1` |
| stacking | 1112 | `2708918bb5a0a6858ad18a4ef0fcb9ff46a67c64df3c3eeddaf9b8aff067c696` |
| nmi | 928 | `778ce21e7c4eb89a22c7f5dd203b8ea9e184347502cc7bba91dcdf70832455ee` |

### #93 · short inputs on GW V4.1 · 2026-12-29

The private 2,040-byte SRAM fixture used the CRC implementation at
`44fb32e` on mask code 2. The awake timing loop ran one pass over
0–7 and 64–67 bytes, offsets 0–3, software first and hardware first.
The deterministic input followed the existing timing pattern. All
96 pairs agreed with host zlib. The exact image in emulation issued
544 word writes, 144 byte writes and 96 CRC result reads.

Net median cycles across eight observations per length, subtracting
17 cycles per sample. The software column uses the compact bitwise
fallback. The previous batch measured a lookup table.

| Bytes | Software | Peripheral |
| ---: | ---: | ---: |
| 0 | 28 | 148 |
| 1 | 246 | 169 |
| 2 | 464 | 190 |
| 3 | 682 | 211 |
| 4 | 900 | 172.5 |
| 5 | 1118 | 193.5 |
| 6 | 1336 | 214.5 |
| 7 | 1554 | 235.5 |
| 64 | 13980 | 540 |
| 65 | 14198 | 561 |
| 66 | 14416 | 582 |
| 67 | 14634 | 603 |

The peripheral won all 88 nonempty comparisons. Empty input pays the
setup cost. Dispatch stays independent of length. Image readback,
guards, clock and debug restoration passed. Full 256 KiB comparisons
against both archived stock reads passed before launch and after reset.
No flash or option writes.

Private timing image SHA-256
`d88563adf1c896fbe307528f8b03dc2630c0ea206ae1a876de66eda2006e1911`.

### #93 · Cargo integration on profiler-dev

Rebuilding the private timing control with the board feature produced
the same 2,040 bytes and SHA-256 as the GW trial above. No new board
run was needed. The on-target result covers the timing control. The
following measurements cover the integrated ARM links in emulation.

| Foreground | Production flash | Debug flash | Saving per build vs software | Static SRAM, production / debug |
| --- | ---: | ---: | ---: | ---: |
| Read-only | 85,796 B | 87,404 B | 120 B | 27,320 / 27,448 B |
| Writable floppies | 87,148 B | 88,756 B | 124 B | 21,152 / 21,280 B |
| Diagnostic staging | 88,116 B | 89,724 B | 100 B | 21,152 / 21,280 B |
| Shared store | 92,976 B | 94,584 B | 200 B | 24,184 / 24,312 B |

Static SRAM was unchanged. The largest foreground stack observation
across 18 cases was 2,108 of 4,096 bytes. IRQ depth remains modeled.
Both backends passed two USB timelines and six paired workloads each.
Production and debug repeated the #93 instruction counts above with
identical modeled writes, flash times and watchdog waits.

The ARM compatibility test consumes host-generated settings records
from both schemas at four payload lengths. It compares exported MWBK
bytes against an independent host encoder, checks imports for v1 and
v2, and rejects damaged record and backup checksums. Each call must
read the peripheral result and release its clock.
