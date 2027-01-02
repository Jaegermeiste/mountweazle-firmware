# Status and evidence ledger

Updated 2027-01-01. Requirements Baseline 1.0 was approved 2026-12-10. The owner accepted the M0 software feasibility gate. The owner [accepted private M1](engineering/M1_BENCH_READINESS.md#owner-acceptance) on 2026-12-31 UTC. M2 drive management is in progress on the simulation branch. The GitHub M0 milestone is closed with all eight items complete. Thirteen open destination issues retain the outstanding qualification work. [Closeout and verification checklists](https://github.com/Jaegermeiste/mountweazle-firmware/issues/2#issuecomment-7712565279) User-reported stock flux reads on GW A/B remain preliminary.

## M0 — Baseline and feasibility

The firmware 1.8 baseline is pinned at `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. Independent stock `prod-at32f4` and `debug-at32f4` builds passed with all five artifact formats and no compiler or linker warnings. See the [stock build record](engineering/M0_STOCK_BUILD.md). Requirements with partial evidence remain open.

The [formal M0 assessment](engineering/M0_EXECUTION.md) records the individual gates, command inventory, recovery artifact and M1 dependencies. Issue #20's mixed C/Rust proof passed for production and debug with +60 B flash and identical static SRAM. Host tests passed. Hosted stock CI passed at `509a781`; the [hosted M0 mixed-link run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49148401548) for development head `7e7ca5a` reproduced the local results for both AT32F4 configurations. The [resource budget](engineering/M0_RESOURCE_BUDGET.md) distinguishes captured board data, measured linker values, peripheral limits and pending experiments.

The installed MCU marking establishes 256 KiB nominal flash. The owner approved the 2 KiB update guard and verified-backup recovery policy with an explicitly confirmed factory reset fallback. The [layout and host checks](engineering/FLASH_UPDATE_ENVELOPE.md#approved-layout-and-host-acceptance) document the tested erase boundaries and settings recovery cases. The hosted M0 workflow passed the recovery, persistence and mixed-link checks at development head `fdd3604`. [Owner acceptance](https://github.com/Jaegermeiste/mountweazle-firmware/issues/10#issuecomment-7710516860) · [Hosted check](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49367443253) Runtime stack, timing, Windows identity and physical recovery remain unqualified. The saved stock capture identifies the development MCU, SRAM and USB personality under firmware 1.6.

## M1 — Transport and early observability

**2026-12-31 UTC · Accepted for private M1.** All 15 test IDs were
reconciled. The owner accepted the preview guide and the separate
Windows, ARM, host and physical durability results. See the
[decision and follow-up issues](engineering/M1_BENCH_READINESS.md#owner-acceptance).
The dated entries below preserve the sequence of tests and earlier
estimates. No M1 bench session or owner decision remains.

2026-12-23 UTC · #26 · [Integrated FAT repair on USB reset](engineering/M1_DIAGNOSTIC_INTEGRATION.md#integrated-fat-repair-on-usb-reset).
The protected FAT repair trial passed across four live resets. The
synthetic settings and log snapshots and a staged edit survived.
All planned #26 SRAM subtasks are complete. Issue acceptance and
durable configuration and journal evidence remain separate.

2026-12-23 UTC · #26 · [Guarded ARM staging on Windows](engineering/M1_DIAGNOSTIC_INTEGRATION.md#guarded-arm-staging-on-windows).
Protected staging and the Notepad save and remount passed together.
All 13 generated files and the edited file matched after USB reconnect.
The temporary session letter was removed before eject. Both normal
retries succeeded. Integrated corruption recovery remains open.

2026-12-23 UTC · #24/#25/#26 · [Bounded ARM diagnostic staging](engineering/M1_DIAGNOSTIC_INTEGRATION.md#bounded-arm-diagnostic-staging).
Both Thumb links passed a RAM-only two-sector editor replay, 32 reset
cuts and concurrent writes with a held CDC reply. The peak modeled IRQ
and service turn used 7,985 of 8,192 instructions. Live qualification
and durable settings remain open.

2026-12-23 UTC · #24/#26 · [Protected diagnostic writes](engineering/M1_DIAGNOSTIC_INTEGRATION.md#protected-multi-sector-writes-in-ram).
The host BOT harness now uses the shared Rust disk adapter. All 16
interrupted two-sector transfers preserved live data and both simulated
banks. The integrated ARM diagnostic interface remains read-only.

2026-12-23 UTC · #24/#25/#26 · [FAT12 metadata and eject trials](engineering/M1_OS_METADATA.md#windows-writable-pair-results).
All four writable cases matched SearchIndexer vetoes and ejected on
normal retry. Write-protected disks ejected on the first request. Keep
FAT12. Hidden marker experiments are diagnostic-only and opt-in.

2026-12-23 UTC · #24/#25 · [Windows safe eject investigation](engineering/M1_SPLIT_USB.md#windows-safe-eject-investigation).
Windows identified SearchIndexer on both synthetic floppy children for
all four recent refusals. Normal retries succeeded with Search running.

2026-12-23 UTC · #24/#25 · [Writable storage under CDC backpressure](engineering/M1_SPLIT_USB.md#writable-storage-under-cdc-backpressure).
The ARM model held the console reply through concurrent floppy writes
and diagnostic reads. Both builds passed ordered reply recovery and
eight reset cuts without publishing partial sectors.
Windows completed 48 synthetic write checks, 128 diagnostic reads and
512 CDC replies. Both final files survived a powered reconnect. The
host trial delayed application reads. The emulator held USB acknowledgements.

2026-12-23 UTC · #24 · [Writable BOT recovery](engineering/M1_SPLIT_USB.md#writable-bot-phase-recovery).
The private SRAM planner now preserves device intent for short, reversed
and missing transfers. ARM tests check CSW status, dual halt, reset
recovery, retained data and partial-sector residue. Live recovery and
physical-media handling remain unverified.

2026-12-23 UTC · #24/#25/#29 · [Status acknowledgement and disposable writes](engineering/M1_SPLIT_USB.md#status-acknowledgement-and-disposable-writes).
The ARM emulator checks pending errors across interrupted status,
late completions and independent synthetic floppy writes. The writable
variant is confined to private SRAM tests. On Windows, both 1,196-byte
files survived a powered reconnect and all 13 diagnostic hashes matched.
The board returned to stock. Production behavior, physical
media and persistence through power loss remain unqualified.

2026-12-23 UTC · #24/#25/#29 · [Instrumented reset investigation](engineering/M1_SPLIT_USB.md#instrumented-windows-reset-investigation).
Windows sent padded REQUEST SENSE on both transparent interfaces.
Narrow compatibility changes reduced observed reset counts from 218
and 108 in stopped runs to 44 then four. Concurrent reads exposed a
separate foreground endpoint selection failure. With the revised poll and
wider read-only CDB handling, two indications per attachment and none
under load. One live resample selected floppy IN. Both workloads passed
(2,560 CDC replies, 640 diagnostic hashes and 3.5 MiB of repeated floppy
reads). Private SRAM only. No flash writes or physical media.

2026-12-23 UTC · #24–29 · [Offline reset and persistence checks](engineering/M1_SPLIT_USB.md#reset-recovery-and-offline-observation).
ARM replay passed with a separate 368 B reset path, preserved log history
and scheduler-based time. Settings rollback and stale completion checks
passed in simulation. The connected trace, integrated acceptance and physical
persistence tests remain open. No change to exit estimates.

2026-12-23 UTC · #24/#25/#29 · [Integrated SRAM execution](engineering/M1_SPLIT_USB.md#integrated-sram-execution).
The 96 KiB control passed. The 85,328 B Rust image booted and both
Windows floppy geometries read correctly. Repeated reset indications
blocked integrated acceptance and concurrent traffic. Keep the timing,
reset and identity tasks open and group the next read-only checks.

2026-12-23 UTC · #24/#25/#27 · [Split stack budgets and memory telemetry](engineering/M1_SPLIT_USB.md#stack-and-memory-monitor).
Four ARM profiles passed locally. Thread peak 2,212 B at startup and
824 B in foreground. Real IRQ nesting, MPU and timing remain unqualified.
This advances the existing timing and observability work, with no change
to the grouped bench estimate or accepted hardware scope.

2026-12-23 UTC · #24/#25/#27 · [Logger initialization and storage control recovery](engineering/M1_SPLIT_USB.md#logger-initialization-and-storage-control-recovery).
Local ARM profiles reduced startup peak to 1,776 B. Control routing
passed with modeled SETUP and status events. Live drain remains open.

2026-12-23 UTC · #24/#25 · [Configured EP0 and deferred IRQ service](engineering/M1_SPLIT_USB.md#configured-ep0-and-deferred-irq-service).
Configured control transactions, active endpoint shutdown and interrupt
handoff passed in emulation. Target interrupt timing and integrated
enumeration remain open. The grouped bench estimate is unchanged.

2026-12-23 UTC · #24/#25 · [Enumeration replay and separate IRQ control](engineering/M1_SPLIT_USB.md#enumeration-replay-and-separate-irq-control).
The integrated emulator covers configuration, address cancellation and
notification ownership. The smaller physical control exposed IRQ20
starvation. The NVIC gate passed the offline matrix and the read-only Windows
control with concurrent CDC and two disks. Empty IRQ entries tracked
traffic and still need investigation. Stock operation was verified by
SWD after safe eject and reset.
Full foreground timing, hardware configuration and reset remain open.

2026-12-23 UTC · #25/#24 · [IRQ20 pending-state comparison](engineering/M1_SPLIT_USB.md#irq20-pending-state-comparison).
The emulator reproduced empty IRQs after a held source. Conditional
clearing preserved late transfers and faults in all 30 schedules.
The alternating SRAM control recorded 13,337 empty entries on the original
path and zero with conditional clearing across 13,696 handled events.
Full Rust timing remains open. No gates closed.

2026-12-23 UTC · #25/#24 · [Rust foreground IRQ20 handoff](engineering/M1_SPLIT_USB.md#rust-foreground-irq20-handoff).
Completed the isolated pending-bit comparison, Rust handoff and concurrent
ARM replay. Those are three steps within the first #25 subtask. The
remaining acceptance check requires bounded startup and measured timing
on the integrated image. Repeating the smaller control cannot close it.

2026-12-23 UTC · #24/#25 · [Protocol review](engineering/M1_SPLIT_USB.md#m1-bot-acceptance-review-and-integrated-timing-method)
and [integrated timing](engineering/M1_SPLIT_USB.md#integrated-timing-and-host-command-observations).
The M1 BOT evidence is ready for gate review. The guarded private image
enabled USB after 15.875 ms of startup work. Two bus resets occurred
during enumeration and none during concurrent reads, CDC or safe eject.
The first #25 subtask now has a measured SRAM baseline. This does not
qualify production startup or certify worst-case timing.

2026-12-23 UTC · #25 · [CDC fallback and Flux protocol isolation](engineering/M1_SPLIT_USB.md#cdc-fallback-and-flux-protocol-isolation).
Both Thumb builds retained a working Mount console after invalid settings.
The pinned Greaseweazle client parsed both stock GET_INFO replies offline.
Live mode handoff remains M5 work.

2026-12-24 UTC · #27 and #28 · [ARM foreground settings and journal ownership](engineering/M1_FLASH_HEADROOM.md#arm-foreground-settings-and-journal-ownership).
Both Thumb profiles retained the current settings while saving and activated
the new generation on a fresh simulated boot. The simulated controller
serialized both rings and settings. No hardware was involved.

2026-12-24 UTC · #27 · [Full-ring journal latency](engineering/M1_FLASH_HEADROOM.md#full-ring-foreground-latency).
The simulated ARM controller checks one page per turn. Both storage
interfaces progressed between journal turns. The instruction budget covers
normal foreground journal work. Physical flash timing remains open.

2026-12-24 UTC · #28 · [Settings latency](engineering/M1_FLASH_HEADROOM.md#settings-validation-and-readback).
The ARM replay now checks maximum-length settings with both copies valid,
including stale requests and final marker readback. The emulator budgets
submission, progress and journal work separately.

2026-12-24 UTC · #28 · [Editor activation and rollback](engineering/M1_FLASH_HEADROOM.md#editor-activation-and-rollback-under-interruption).
The host shared-controller test covers 8,198 simulated interruption points.
The ARM emulator separately checks startup selection at five boundaries
in each direction. Physical durability and target integration remain open.

2026-12-24 UTC · #27 and #28 · [Interrupted journal recovery](engineering/M1_FLASH_HEADROOM.md#interrupted-journal-recovery-and-startup-archival)
covers full rings and retained crash reports in simulation. The
[approved schema 2 reader and converter](engineering/M1_SCHEMA_2.md)
support explicit conversion between both INI versions. The shared writer
now covers 16,396 simulated interruption points across two directions and
two portable backup formats. The owner approved discarding the dormant
drive-letter preference when converting disabled diagnostics.

2026-12-24 UTC · #27 and #28 · [Shared programming adapter](engineering/M1_FLASH_HEADROOM.md#shared-halfword-programming-for-settings-and-both-journal-rings).
The same controller now serves settings and both journal pools in ARM
emulation. Each granted body step handles at most one halfword. The
hardware busy window and physical power-loss qualification remain open.

2026-12-24 UTC · #27 and #28 · [Detached SRAM busy window](engineering/M1_FLASH_HEADROOM.md#detached-sram-busy-window).
The isolated replay checks interrupt masking, vector relocation, controller
errors and deadline handling with application flash unmapped. A stuck
controller still needs independent recovery. The physical driver is disabled.

2026-12-24 UTC · #27 and #28 · [Detached ownership and watchdog recovery](engineering/M1_FLASH_HEADROOM.md#detached-ownership-and-independent-watchdog-recovery).
The ARM probe checks a single detached owner. A modeled watchdog reset
leaves stored settings readable and quarantines persistent writes across
USB resets. The transaction owner, physical watchdog and power-loss
qualification remain open.

2026-12-24 UTC · #27 and #28 · [Detached maintenance transaction](engineering/M1_FLASH_HEADROOM.md#detached-maintenance-transaction).
A single maintenance session now carries a settings or journal record
through verification and controlled reset in emulation. Readback gates
watchdog refresh. Faults retain write quarantine on watchdog startup.
Physical timing, reset behavior and durable power loss remain open.

2026-12-24 UTC · #27 and #28 · [AT32 command and timing replay](engineering/M1_FLASH_HEADROOM.md#at32-command-and-timing-replay).
The detached probe now issues commands to a relocated controller in
emulation. A longer watchdog interval accommodates the specified sector
erase time. Real hardware timing and power-loss recovery remain open.

2026-12-24 UTC · #27 and #28 · [Controller and recovery review](engineering/M1_FLASH_HEADROOM.md#controller-and-recovery-review).
Register layout checks passed. Physical writes remain blocked on a
target adapter with an exact destination check, watchdog and protection
preflight, and a demonstrated recovery route for the intended failure.
The original three-wire connection lacked the separate reset lead.

2026-12-24 UTC · #27 and #28 · [Detached maintenance admission](engineering/M1_FLASH_HEADROOM.md#detached-maintenance-admission).
The offline probe binds one destination before arming the watchdog and
checks the page again before unlock. Protection and reset evidence are
synthetic. The board remains on hold pending a real startup adapter,
timing validation and a demonstrated recovery route.

2026-12-24 UTC · #27 and #28 · [Single-use maintenance startup](engineering/M1_FLASH_HEADROOM.md#single-use-maintenance-startup).
In emulation the first attempt consumes the grant, including rejected
requests. Startup checks clock progress, isolation and protection before
each journal page and before watchdog startup. Physical timing and boot
evidence remain unqualified. No change to the hardware hold.

2026-12-24 UTC · #27 and #28 · [Interrupted handoff across reset](engineering/M1_FLASH_HEADROOM.md#interrupted-handoff-across-reset).
The emulator now requires a fresh per-boot command even when the mailbox
grant survives. It replays settings and both journal pools from six
points in each transaction. Hardware startup and reset remain unqualified.

2026-12-24 UTC · #27 and #28 · [Journal continuity after interruption](engineering/M1_FLASH_HEADROOM.md#journal-continuity-after-interruption).
A new detached journal request must erase its admitted page in the current
boot even if an earlier request left it blank. The emulator checks both
rings and the first fresh event after each of six interruptions. Physical
flash and power-loss qualification remain on hold.

2026-12-24 UTC · #27 and #28 · [Journal history and generation limits](engineering/M1_FLASH_HEADROOM.md#journal-history-and-generation-limits).
Both emulated journal rings accept their final generation and reject
another append. Ambiguous histories stop before controller unlock.
The host planner checks every rotation of the two fixture rings.

2026-12-24 UTC · #27 and #28 · [Journal pool isolation](engineering/M1_FLASH_HEADROOM.md#journal-pool-isolation).
On a history conflict or exhausted generation, retain the event in RAM
and give the healthy queue a turn. Controller faults still stop writes.
The private replay covers both directions with synthetic pages only.

2026-12-24 UTC · #27 and #28 · [Crash reports and settings](engineering/M1_FLASH_HEADROOM.md#crash-reports-and-settings-with-a-compromised-journal).
An unusable critical journal leaves a new crash in RAM. Routine journal
failure still permits critical archival. In the emulator, settings can
commit when the owner is idle and activate on the next boot.

The local #52 drafts cover settings, error recovery and backups with four
illustrations. Review these against the supported build before publication.

2026-12-24 UTC · [#11 exit review for #27 and #28](engineering/M1_BENCH_READINESS.md#m1-exit-review-for-durable-storage).
All 15 M1 tests are mapped. At `8e43e16` the detached adapter could
replace an active settings set but could not provision blank slots. Target persistence,
integrated #26 recovery and owner review remain open. Keep #29 pending
#26 and verify the guide against the supported build before M1 exit.

2026-12-24 UTC · #28 · [First installation in emulation](engineering/M1_BENCH_READINESS.md#provisioning-in-emulation).
The private detached adapter now accepts a separate one-use grant for
generation 1 only when both settings slots are erased. Ordinary replacement
still requires an active set. No board code issues the grant.

2026-12-24 UTC · #28 · [Interrupted first installation](engineering/M1_BENCH_READINESS.md#interrupted-first-installation).
A separate emulator offer can install a newly supplied, validated set in
the blank spare while preserving the first partial page. Two incomplete
pages require independent recovery. Neither is erased automatically.

2026-12-24 UTC · #28 · [Read-only recovery evidence](engineering/M1_BENCH_READINESS.md#read-only-evidence-for-two-unfinished-slots).
The private ARM fixture can export both incomplete settings pages for
offline inspection without replaying the request or exposing data over USB.
Physical qualification and any decision to reinitialize remain separate.

2026-12-24 UTC · #67 and #68 · [Ownership and isolation review](engineering/M1_BENCH_READINESS.md#controller-ownership-and-recovery-review).
A late USB or DMA clock change reached the first simulated key attempt in
18 cases. Rechecking at issue time stopped all 18 in a temporary build.
[Bug #72](https://github.com/Jaegermeiste/mountweazle-firmware/issues/72)
under #67 closed after [hosted verification](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/51653754143)
at `7cc1b7c`. The hardware checks in #67 and #68 remain open.
The [integrated probe](engineering/M1_BENCH_READINESS.md#per-operation-ownership-regression)
passed 90 clock injections and the full ARM replay locally. The original
issuer failed the same 90 checks.
Both historical stock images revalidated. [Isolated bench setup](engineering/M1_BENCH_READINESS.md#isolated-bench-and-reset-path)
and independent reset recovery remain unqualified. No hardware activity.

### M1 remaining work and operator time · 2026-12-24 UTC

[M1 acceptance](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11#issuecomment-8013345116)
closed #24 and #25 for private testing. Production USB identity qualification
can start upon allocation and blocks release under [M8 #66](https://github.com/Jaegermeiste/mountweazle-firmware/issues/66).
The [joint settings and journal simulation](engineering/M1_FLASH_HEADROOM.md#shared-controller-simulation)
completes the initial load comparison for #27.

The final review completed the three remaining tasks. The hardware
evidence and simulation limits are recorded separately in the
[acceptance decision](engineering/M1_BENCH_READINESS.md#owner-acceptance).
[#90](https://github.com/Jaegermeiste/mountweazle-firmware/issues/90) closed for best-effort M1 protection at [`d486a7e`](engineering/M1_FLASH_HEADROOM.md#best-effort-brownout-handling-and-interrupted-pages). Physical brownout behavior remains unmeasured. [#94](https://github.com/Jaegermeiste/mountweazle-firmware/issues/94) closed after hosted verification at `b1ab04c`.

| Work package | Final M1 disposition |
|---|---|
| #24, #25 | Transport, private USB identity and console evidence accepted. |
| #26, #27, #28 | Diagnostic recovery, physical persistence and simulated interruption evidence accepted. |
| #29 | Windows experimental results accepted with the recorded limitations. |
| #52, #11 | Guide preview and evidence review accepted by the owner. |

[Integrated USB evidence](engineering/M1_SPLIT_USB.md)
covers #24 EP0 and reset handling, #25 concurrent console and storage,
and #29 Windows identity on powered reconnect. [Windows staging evidence](engineering/M1_DIAGNOSTIC_INTEGRATION.md#guarded-arm-staging-on-windows)
covers #26 protected staging and the GUI save and remount. The final #26
[RAM repair trial](engineering/M1_DIAGNOSTIC_INTEGRATION.md#integrated-fat-repair-on-usb-reset)
verified generated links across reset. The grouped
[BOT recovery and Windows identity trial](engineering/M1_SPLIT_USB.md#bot-case-2-through-ep0-with-both-storage-interfaces-active)
covered #25 functional reset and resume and #29 powered sleep and restart.
Windows recovered through bus resets. The targeted BOT class reset and
ordered endpoint clears passed in emulation. The subsequent #24 review and #25 timing trial are recorded above.
The #29 record retains the 1.2 MB full-format failure and Windows UFI Code 28.

2026-12-24 UTC · #67 and #68 · [Private boot plan and recovery checks](engineering/M1_BENCH_READINESS.md#private-maintenance-request-admission).
Both builds refused plan substitutions and unsafe reset histories.
Historical recovery copies passed the strict stock baseline. The
[standalone debugger reset output](engineering/M1_BENCH_READINESS.md#standalone-treedix-reset-output)
toggled in SWD mode with the GW disconnected. Target request production remains open.

2026-12-24 UTC · #67 and #68 · [Stock reset and USB power review](engineering/M1_BENCH_READINESS.md#stock-reset-compatibility-and-isolator-preflight).
The EP-0243 was retired after both USB paths failed to establish
reliable debugger access. After a
Windows restart the [direct stock trial](engineering/M1_BENCH_READINESS.md#direct-stock-reset-trial)
identified both debug ports under reset. Recovery required one sticky
error clear. Stock matched both backups before and after the pulse.
No programming or faulty-application recovery was attempted.

2026-12-27 UTC · #67–#70 · The [bounded SWD policy](engineering/M1_BENCH_READINESS.md#offline-swd-reconnect-policy)
passed offline replay. The store checker now covers journal batches and
retained crash reports. The [local guide review](engineering/M1_BENCH_READINESS.md#local-guide-and-evidence-review)
checked options, error wording, links and diagrams. The host walkthrough
verified activation, rollback and regenerated diagnostics across three
settings generations.
The debugger is unplugged and the GW is off.

#### Consolidated SRAM evidence · 2026-12-29 UTC

Direct Treedix SWD on the isolated V4.1 reproduced the post-reset SELECT
fault. One sticky-error clear restored status from 0x60 to 0x40. A sleeping
control produced inconsistent reads. Hardware reset recovered stock and
debug mode was cleared. With awake capture the parked program stopped at
the expected stock reset vector and initial stack pointer. All eight awake
controls returned to stock with full 256 KiB comparisons against both
backups. No flash programming occurred. See [the gate record](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11#issuecomment-8202179265)
and [the supply task](https://github.com/Jaegermeiste/mountweazle-firmware/issues/90).
Keep #26 integration in the #70 review and retain #29 limitations until
that evidence is accepted. Estimates count the shared gate once.

2026-12-30 UTC · #67 and #68 · [Read-only preflight](engineering/M1_BENCH_READINESS.md#read-only-stock-preflight-for-both-stores).
Both live reads matched both backups. Controller idle and locked, guard
and store blank. Stock clock and reset history correctly fall outside
maintenance admission. Physical writes remain unapproved.

2026-12-30 UTC · #67 and #68 · [Startup and page binding](engineering/M1_BENCH_READINESS.md#maintenance-startup-and-exact-page-binding).
Both ARM profiles passed 290 page decisions each. Four post-unlock
changes per build forced relock before erase. A changed plan after
erase blocked programming. The startup offer is still synthetic.

2026-12-30 UTC · #67 and #68 · [Board-address replay](engineering/M1_BENCH_READINESS.md#detached-board-startup-and-bank-1-replay).
Production and debug executed detached startup and five bank 1 transaction
types in emulation. Thirty refusal or failure cases passed per build.
The default permit is empty. Both the linked size and the SRAM shadow
conflict with the existing SRAM loader. Physical qualification stays open.

2026-12-30 UTC · #67 and #68 · [Guarded SRAM maintenance replay](engineering/M1_BENCH_READINESS.md#guarded-maintenance-loader-in-arm-emulation).
The separate 24,268 B image fits alongside all 55 simulated pages.
Both ARM profiles passed five operations, 26 refusals and 48 loader
checks each. Peak stack use was 1,264 B. The existing USB loader and
stock startup remain unchanged. Target qualification stays open.

2026-12-30 UTC · #67 and #68 · [Transfer and recovery review](engineering/M1_BENCH_READINESS.md#physical-sram-transfer-and-stock-recovery-review).
The template overlaps the boot stack. The new SWD path catches reset
before placement and again before releasing stock. It never starts
the SRAM image. The offline probe model checked all 224 KiB of SRAM,
compared all 256 KiB of stock flash and recovered separately from an
interrupted copy. Live placement, recovery and persistence remain open.

2026-12-30 UTC · #67 and #68 · [Live inert placement and stock recovery](engineering/M1_BENCH_READINESS.md#live-inert-placement-and-stock-recovery).
Both controlled resets passed on `c4222fb`. Full SRAM readback and
stock flash comparisons passed in 325.33 seconds. The template never
ran. Durable journal and settings acceptance remains open.

2026-12-30 UTC · #67 and #68 · [Startup and authority review](engineering/M1_BENCH_READINESS.md#maintenance-startup-and-authority-review).
Both ARM profiles refused 63 ineligible reset histories with a synthetic
grant and all three inert handoffs. Verified the clock write sequence
for all five synthetic operations. Next isolate the reset-clock transition
from storage. Physical authorization and durable evidence remain open.

2026-12-30 UTC · #67 and #68 · [Live reset clock to 144 MHz](engineering/M1_BENCH_READINESS.md#live-reset-clock-to-144-mhz).
The isolated SRAM control passed on V4.1. Both resets and full stock
verification passed. Mixed reset flags remained intact. The clock
check closed one shared prerequisite for both target tasks.

2026-12-30 UTC · #67 and #68 · [One-use startup authorization](engineering/M1_BENCH_READINESS.md#one-use-authorization-across-a-supervised-reset).
The private ARM board and SRAM replays completed all five approved
operations and refused 65 and 25 changed or interrupted handoffs per
profile respectively. Live authorization remains blocked by mixed reset
history and the absence of a trusted physical supervisor.

2026-12-30 UTC · #67 and #68 · [Interrupted authorization](engineering/M1_BENCH_READINESS.md#reset-accounting-and-interrupted-authorization).
The offline supervisor records raw reset history and revokes prior
approval on every reset. Host checks covered 64 cause masks and 1,023
first-install cuts. Physical reset accounting and durable results remain
open. The estimates below still reflect those hardware dependencies.

2026-12-30 UTC · #26, #67–#71 · [Consolidated exit review](engineering/M1_BENCH_READINESS.md#decision-for-the-remaining-m1-work).
The shared ARM rehearsal now carries one store through crash archival,
settings rollback, both journals and a cold foreground boot. The host
rebuilds diagnostic files from those bytes. The reset observer cannot
count unseen resets. The [single-operation rehearsal](engineering/M1_BENCH_READINESS.md#single-operation-approval-and-committed-recovery)
binds one approval to one halt. A separate packet model recovers stock
against a reconstructed committed store, preserving the pristine backups.
Physical durability remains an M1 exit requirement for both tasks.

#### Remaining M1 subtasks and operator involvement

**Complete for M1.** #67 and #68 qualified both durable stores.
#69 and #70 covered the guide and evidence. The owner cleared #71
on 2026-12-31 UTC. Remaining M1 tasks, cable changes, power cycles
and elevation prompts are all zero.

The shared bench work is complete. The EP-0243 remains retired.
The following dated evidence preserves earlier gate decisions.

Both [live SRAM trials](engineering/M1_BENCH_READINESS.md#live-journal-and-settings-authorization)
passed on one setup. All ten full flash comparisons matched, stock is
running and both debugger sessions closed. The [integrated bank replay](engineering/M1_BENCH_READINESS.md#integrated-supervised-bank-replay)
passed both full ARM profiles. Each verified five full-image transitions,
stopped an interrupted install and recovered into the spare slot on a
fresh CPU. The [device-address image and host verifier](engineering/M1_BENCH_READINESS.md#device-address-deployment-and-host-verifier)
now have offline evidence. The [independent review](engineering/M1_BENCH_READINESS.md#independent-deployment-review)
matched both templates. The [host safeguards](engineering/M1_BENCH_READINESS.md#release-uncertainty-and-independent-recovery-qualification)
passed offline qualification for uncertain release and halted recovery.
Both ARM profiles passed with the unchanged deployment image.
Operation 911 installed generation 1 on physical settings page 0. Operation 912 appended one synthetic critical event to page 8. Operations 913–915 installed generation 2, appended a routine record and restored the original payload at generation 3. Stock resumed with both slots and both journals intact. Further durability work remains in M1 and needs separate authorization.

2026-12-30 UTC · #67 and #68 · [Shared cold restart](engineering/M1_BENCH_READINESS.md#shared-cold-restart-and-incomplete-readback).
Both pre-shutdown reads matched 915. Two cold boots reached stock but
the debugger timed out during both bank reads.

2026-12-30 UTC · #67 and #68 · [Independent cold readback](engineering/M1_BENCH_READINESS.md#independent-cold-readback-after-probe-recovery).
After another cold cycle, two paced 256 KiB reads matched the warm
pair and 915 exactly. Both settings slots and both synthetic journal
records survived. The HID timeout cause remains open.

2026-12-30 UTC · #67 and #68 · [ARM continuation from 915](engineering/M1_BENCH_READINESS.md#arm-continuation-from-the-915-store).
Both profiles verified settings selection across four interruption points,
critical priority, overflow and repeat counters, and cold retrieval of
a verified crash archive. Physical activation and journal policy remain
open. No additional board operations occurred.

2026-12-30 UTC · #67 and #68 · [Consolidated durability rehearsal](engineering/M1_BENCH_READINESS.md#consolidated-durability-qualification-from-915).
The read-only activation observer and the separate journal batch and
synthetic archive image now cover the proposed 916–920 sequence in ARM
emulation. Hardware qualification remains open. The proposed session
uses three individually approved page writes and one shared cold restart.
No additional physical operations have occurred.

2026-12-30 UTC · #67 and #68 · [Physical durability results](engineering/M1_BENCH_READINESS.md#physical-durability-qualification-from-915).
Warm 916 verified generation 3 SCSI activation. The 917 transfer lost
its completion reply. Separate readback and recovery confirmed the
commit. Both subsequent writes passed. Two cold reads matched the
entire 919 bank, including the 63 new events and synthetic crash text.
The first 916 attempt and 920 stopped at the same unexpected reset
cause change before launch. Stock resumed after independent recovery.
The [host checks](engineering/M1_BENCH_READINESS.md#cold-reset-boundary-and-physical-host-checks)
now reject slow probes before halt, record reset stages and delay
the first completion poll by 100 ms within its existing deadline.
[Cold characterization](engineering/M1_BENCH_READINESS.md#cold-reset-characterization-on-the-v41)
caught a reset after the first NRST high request, before any commanded
low. All five independent recovery comparisons matched 919 and stock
resumed. The [command comparison](engineering/M1_BENCH_READINESS.md#monitor-explicit-release-and-low-first-comparison)
found no reset on monitor alone. Explicit high reproduced the extra
software flag. Two low-first resets on one cold start avoided it.
Both independent recoveries passed.

2026-12-31 UTC · #67 and #68 · [Operation 921](engineering/M1_BENCH_READINESS.md#low-first-integration-and-cold-archive-observation)
used the shared low-first launcher in the same continuously powered
cold session. The observer verified generation 3 SCSI settings and the
synthetic crash archive. Stock resumed with the entire 919 bank intact.

2026-12-23 UTC · #24/#25/#29 · [Split reconnect, concurrent traffic and UFI](engineering/M1_SPLIT_USB.md#split-reconnect-concurrent-traffic-and-ufi--2026-12-23-utc). Windows preserved both SCSI floppy identities and disposable files across reconnect. Concurrent CDC passed. UFI failed driver installation with Code 28 while diagnostics and CDC remained available. Targeted class resets were emulated. Stock restored.

2026-12-23 UTC · #24/#25/#29 · [Live split storage and CDC](engineering/M1_SPLIT_USB.md#live-split-storage-and-cdc--2026-12-23-utc) passed one read-only Windows attachment. Two floppy devices, separate letterless diagnostics and CDC echo worked together. Stock operation was verified after reset. Reconnect and UFI remain open.

2026-12-23 UTC · #24/#25/#27/#28/#29 · [Split register and recovery rehearsal](engineering/M1_SPLIT_USB.md#split-register-and-recovery-rehearsal--2026-12-23-utc) passed in emulation. Delayed settings completions could not advance the journal. The separate read-only Windows image awaits bench qualification.

2026-12-23 UTC · #24/#25/#27/#28/#29 · [Split ARM completion tests](engineering/M1_SPLIT_USB.md#captured-endpoint-completions-and-multi-sector-reads--2026-12-23-utc)
covered concurrent sector boundaries, CDC backpressure and per-role
sense in emulation. Settings and journal recovery passed 8,194 simulated
cut points. The [larger private SRAM control](engineering/STOCK_BENCH.md#guarded-16-kib-window--2026-12-23-utc)
ran isolated and returned to verified stock. Recommend accepting the
[shared identity evidence](engineering/M1_DIRECT_IDENTITY.md#t-usb-02-evidence-disposition--2026-12-23-utc)
separately from split binding. No default or issue state changed.

2026-12-23 UTC · #24–29 — [Split foreground ARM experiment](engineering/M1_SPLIT_USB.md#retained-arm-foreground-loop-2026-12-23-utc)
passed dual synthetic sector reads, independent completion and recovery
in emulation. Host tests cover torn USB settings, journal overload and
independent FAT media bytes. [Offline Windows replay](engineering/M1_DIRECT_IDENTITY.md#offline-replay-of-the-12-mb-format-and-rejected-out-controls)
preserved both observed marker values. The [live SRAM replay](engineering/M1_DIRECT_IDENTITY.md#windows-marker-replay-on-the-private-shared-interface-24-29)
found zeros before overlay storage on the failed 1.2 MB format. Across
a Windows restart all three identities matched and the diagnostic LUN
rejected one A1h OUT request. Both causes remain open. These trials used
the shared interface and synthetic disks only.

#52 · Reviewed [current capabilities](https://github.com/Jaegermeiste/mountweazle-firmware/wiki/What-you-can-do-today)
and [hardware setup](https://github.com/Jaegermeiste/mountweazle-firmware/wiki/Hardware-setup)
at wiki revision `bad6d1c` against development `f0b32da` and the local
experiments. Public instructions remain unchanged. Before acceptance,
walk through the released configuration, CDC recovery and drive visibility
with the selected driver and recovery procedure.

2026-12-22 · #24, #25, #29 — [Split packet bank tests](engineering/M1_SPLIT_USB.md#split-packet-banks-2026-12-22)
passed locally for interleaved floppy, diagnostics and CDC traffic and
isolated diagnostic reset. Retained split execution, timing and Windows
binding remain open. No new hardware evidence.

2026-12-22 · #24 · MW-ENG-07, MW-TST-01. The local formatter audit
reproduced the missed ASC columns at `3ee84fb`. Across 100 project source
files, all 22 explicit Rust values and 115 inactive rows were recognized.
Of 61 explicit C values, 54 are in multiline tables and seven are inline.
The seven rustfmt exclusions cover five enums, the console levels and USB
descriptors. Tests also check the event and condition macros. All 39 layout
tests passed, including repairs of perturbed catalogues. The repeat pass
was byte-identical. Source comparisons found only whitespace changes in
one Rust and four C files. Local Rust, coverage, C sanitizer and emulated
ARM checks passed with unchanged retained-service flash and static SRAM.

2026-12-22 · #24 · MW-ENG-07, MW-TST-01, MW-SEC-01. The
[readability checks](engineering/CODING_STANDARD.md#appropriate-use-of-whitespace)
cover declaration spacing and columns in project-owned code. The analysis
manifest now includes the synthetic floppy overlay and stage32 replay,
which imports the staging module. The six reviewed coverage guards retain
their logic. The local Tree-sitter comparison against the pre-refactor
formatter output passed for all 100 files. A repeat pass produced no edits.
All 31 formatter tests, host quality checks and ARM emulation passed.
All eight diagnostic images matched the saved hashes. This maintenance
work provides no new bench evidence.

2026-12-22 · #24/#26/#29 · [Shared command and storage definitions](engineering/M1_COMMANDS.md#shared-command-and-storage-definitions)
passed host checks and ARM emulation. All eight diagnostic images and the
synthetic checkpoint matched 20325d0. No expansion of writable formats or
change to transport defaults. Live Windows qualification remains open.

2026-12-22 · #24 · [Active sense catalog](engineering/M1_RETAINED_LOGGING.md#active-sense-catalog-and-footprint)
saved 184 flash bytes versus fb0bbc4 with unchanged static SRAM.
[Maintenance review](engineering/M1_COMMANDS.md#maintenance-review-after-fb0bbc4)
identifies command and geometry cleanup before expanding writable formats.

2026-12-22 · #24/#29 · MW-SCSI-01, MW-SCSI-03, T-SCSI-01.
[Shared sense and CDC diagnostics](engineering/M1_RETAINED_LOGGING.md#centralized-scsi-and-ufi-sense)
passed host response checks and ARM emulation. Windows delivery and the
1.2 MB format failure remain open. Transport defaults are unchanged.

2026-12-22 · #24 / #29 · MW-SCSI-01 / T-SCSI-01.
The [RAM command matrix](engineering/M1_COMMANDS.md) covers 19 UFI
opcodes and 21 transparent-profile commands locally. Device integration,
Windows binding and physical verification remain open. UFI is the
preferred future default pending validation. SCSI remains active.

2026-12-22 · #24 / #26 / #28 / #29 · [Split USB prototype](engineering/M1_SPLIT_USB.md).
Host tests passed with two independent BOT channels and SCSI or UFI on
the floppy interface. Windows binding and integrated resource checks
remain open. The existing live evidence covers the shared interface only.

2026-12-22 · #29 · MW-USB-02 / T-USB-02.
[Windows identity series and 1.2 MB format](engineering/M1_DIRECT_IDENTITY.md#windows-12-mb-full-format-and-identity-series)
passed all 12 identity comparisons across reconnect, port cycle, S3
and Windows restart. One OUT rejection needs attribution. Full 1.2 MB
format failed after 160 FORMATs. The 720 KB control stayed identical.
Stock verified. Keep isolated reset and alternate subclass binding open.

2026-12-22 · #29 · MW-USB-02 / T-USB-02.
[Empty drive and 2.88 MB Auto](engineering/M1_DIRECT_IDENTITY.md#auto-on-an-empty-drive-and-ed-media)
on 28c17d4 passed insertion, removal, software port cycle, cable reconnect
and reinsertion. A: used sfloppy and H: used generic disk. All three
identity chains matched. Diagnostics remained letterless. Stock verified.
Keep separate reset, restart, resume and native ED limitations open.

2026-12-22 · #28 / #29 · MW-CFG-01/02 and MW-USB-02.
[Drive presentation](DIAGNOSTICS.md#per-drive-presentation-m1-synthetic-prototype)
is owner-selected per logical drive. Floppy defaults, Generic and attach-time
Auto are covered in the host parser, backup and transparent SCSI model.
Direct ASCII padding checks keep the retained services comparison with PMA
copies at 47,476 B production and 49,084 B debug (previous debug 49,120 B)
of 49,152 B. Static SRAM 19,880 / 20,008 B respectively. These links retain
settings validation and exclude the new synthetic attachment entry point.
[Windows SRAM comparison](engineering/M1_DIRECT_IDENTITY.md#per-drive-presentation-on-windows-11)
on 64daf50 changed 1.2 MB from generic I: to floppy B: under Auto.
360 KB stayed generic H: across both policies. Stock restored after both.
Host-validated settings were embedded. On-device activation remains open.
The published reconnect evidence is in 747a376. T-USB-02 remains open.

2026-12-22 · #29. [Fresh serials and changed-media reconnect](engineering/M1_DIRECT_IDENTITY.md#fresh-fat-identifiers-indexing-and-binding-after-reconnect)
did not reproduce the repair prompt. SearchIndexer vetoed each writable
eject once, then normal retries worked. With changed media Windows
reclassified LUN 0 from generic H: to floppy A: and back. The unchanged
control moved A: to B: and stayed B: with A: free. Keep T-USB-02 open.

2026-12-22 · #29. [Mixed and writable trials](engineering/M1_DIRECT_IDENTITY.md#mixed-device-order-changes-and-writable-fallback)
gave A: to the floppy in either order. Generic H: read 360K → 1.2M
→ 360K, while floppy A: lost file access at 360K. Temporary A/B and
distinct files survived a same-port reconnect with SRAM powered. H/I
restored. Keep the 360K scan warning and SearchIndexer eject vetoes
open. No physical write or automatic role-letter qualification.

2026-12-22 · #29. [Generic fallback](engineering/M1_DIRECT_IDENTITY.md#generic-disk-fallback-and-temporary-windows-letters)
read distinct FAT12 files at H: (360 KB) and I: (2.88 MB). A: and
B: worked after temporary Windows assignment. Original letters restored,
stock reset verified. Automatic A/B and writable fallback remain open.

2026-12-22 · #29. [Multi-format SRAM probes](engineering/M1_DIRECT_IDENTITY.md#read-only-multi-format-results)
gave A: and B: with sfloppy even for an empty drive, 360K or 2.88M
when recognized alternatives or a recognized maximum were present.
Windows rejected current geometry for both 360K and 2.88M (1785).
A recovered after changing from 360K back to 1.2M without reconnecting.
Keep T-USB-02 open. Listed alternatives are synthetic test inputs only.

2026-12-22 · #29. [Read-only 5.25-inch pair](engineering/M1_DIRECT_IDENTITY.md#windows-525-inch-pair-observations)
repeated after one port cycle. Windows bound 1.2M as a floppy at A:
with correct geometry but 3.5-inch type 17. The 360K device appeared
at H: as a generic removable disk. T-USB-02 remains open. Diagnostics
stayed letterless. Stock verified after disconnect.

2026-12-22 · #29. [Occupied A: and B:](engineering/M1_DIRECT_IDENTITY.md#occupied-a-and-b-on-windows)
remained assigned to two read-only VHDs. Windows used H: and I: for the
synthetic floppies on both enumerations. Diagnostics remained letterless.
Stock verified, VHDs detached. Restart and resume remain open.

2026-12-22 · #29, #26. [Three read-only SRAM LUNs](engineering/M1_DIRECT_IDENTITY.md#three-luns-with-letterless-diagnostics)
passed on Windows 11 before and after one port cycle. A: and B: retained
their identities. MOUNTWEAZLE stayed letterless with all 14 file hashes
verified twice. Stock restored. See the occupied-letter follow-up above.

2026-12-22 · #24, #26, #29. [Corrected dual replay](engineering/M1_DIRECT_IDENTITY.md#dual-capacity-trace-and-corrected-replay)
accepted the matching B LUN echo. All 83 capacity requests succeeded.
Both complete images and binding chains matched after one port cycle.
Stock restored. [Offline scratch replay](engineering/STOCK_BENCH.md#low-space-diagnostic-capture-replay)
recovered a candidate with active settings unchanged. M1 remains open.

2026-12-22 · #24, #29. [Dual SRAM full formats](engineering/M1_DIRECT_IDENTITY.md#dual-synthetic-full-formats-and-port-cycle)
passed on Windows A: and B: with independent file verification. Both
images and child identities survived one port cycle. The initial
READ CAPACITY(10) failure led to the follow-up above. The
controller returned to stock. M1 remains open.

2026-12-22 · #24, #29. [Windows full format](engineering/M1_DIRECT_IDENTITY.md#live-windows-full-format)
passed on one disposable 1.44 MB synthetic floppy following the earlier
[quick format and failed full attempt](engineering/M1_DIRECT_IDENTITY.md#writable-synthetic-floppy-and-host-restart).
Both FATs and a 17-cluster file were independently verified. Stock restored.
Host reset cause unresolved. T-USB-02 remains open.

2026-12-22 · #24–29. [Live synthetic drive](engineering/M1_DIRECT_IDENTITY.md#first-live-transparent-scsi-control)
tests mapped A: and B: through Microsoft sfloppy alongside H: diagnostics
and COM5 before and after a Windows software port cycle. [Bench evidence](engineering/STOCK_BENCH.md#single-port-reconnect-and-low-space-staging)
covers low-space staging, exact-pattern offline recovery, CDC traffic
and a private FOLLOW TRACE run. No release, real media, durable journal
or formatting gate is established by these experiments.

2026-12-22 · #26/#28. [Metadata replay](engineering/M1_OS_METADATA.md#child-order-replay)
accepted 9 of 20 saved states. [Expanded staging](engineering/M1_SPARSE_VOLUME.md#fragmented-and-replacement-saves)
recovered all twelve complete synthetic edits. Incomplete replacements
were rejected. Local evidence only. Live recovery and persistence remain open.

2026-12-21 · #26 · [Expanded Rust staging](engineering/STOCK_BENCH.md#expanded-rust-staging-over-synthetic-usb). The private SRAM device passed Windows hidden asset, long-name save, powered reconnect and offline cold replay checks. Stock operation was independently verified after reset. Persistent recovery and release qualification remain open.

2026-12-21 · #26 · [32-entry root and controller icon](engineering/M1_SPARSE_VOLUME.md#expanded-root-and-controller-icon). Twelve detached synthetic captures passed host projection into Rust staging. Indexed board selected for evaluation. Firmware and Windows USB qualification remain open.

2026-12-21 · #26 · [Sparse staging and Shell icons](engineering/M1_SPARSE_VOLUME.md). Four expanded Windows VHDs retained a 4 KiB temporary file alongside indexing. Overlay replay only. Firmware layout, letter policy and acceptance gates unchanged.

2026-12-21 · #26 · [Windows metadata comparison](engineering/M1_OS_METADATA.md). Twenty VHD mounts passed the profile check. The frozen Rust editor replay accepted 7 of 20 snapshots, including all four unseeded controls. Additional metadata layouts and low-space editor saves remain open.
2026-12-21 · #26/#28. [Explorer and Notepad](engineering/STOCK_BENCH.md#explorer-and-notepad-cold-replay) and [host Rust replay](engineering/M1_DIAGNOSTIC_INTEGRATION.md#frozen-editor-replay) preserved the edited RAM profile through a separate read-only Windows mount. The active profile was unchanged. Autonomous device recovery remains open.

2026-12-21 · #26/#11 · T-DIAG-04. [Interrupted replacement](engineering/M1_DIAGNOSTIC_INTEGRATION.md#interrupted-regeneration-and-replacement) passed 6,147 simulated restarts. [SRAM FAT repair](engineering/STOCK_BENCH.md#synthetic-fat-repair-and-windows-remount) passed two Windows mounts after four injected self-loops. Integrated persistent recovery remains open.

2026-12-21 · #26/#11. [T-DIAG-04 host regeneration](engineering/M1_DIAGNOSTIC_INTEGRATION.md#cold-regeneration-after-fat-corruption) passed for sealed FAT damage, fallback and total staging loss. Independent settings and telemetry survived. Physical persistence and Windows recovery remain open.

2026-12-21 · #11/#24–28. [Disabled-LUN recovery and Windows saves](engineering/STOCK_BENCH.md#disabled-storage-recovery-and-disposable-windows-saves) passed in private SRAM fixtures. All three T-DIAG-02 behaviors have single-host evidence. [Policy persistence](engineering/M1_DIAGNOSTIC_INTEGRATION.md#attachment-policy-and-protected-metadata) passed simulated slot interruptions. Integrated firmware, GUI editor, corruption recovery and physical durability remain open.

2026-12-21 · #11/#24–26. [Windows USB reconnect](engineering/STOCK_BENCH.md#diagnostic-usb-reconnection-and-automatic-letters) passed for the read-only diagnostic fixture. MOUNTWEAZLE stayed letterless by default and received H: twice with opt-in. All eight hosted VHD cases passed. T-DIAG-02 remains open for integrated configuration and disabled-LUN recovery.

2026-12-21 · #26. The protected [MOUNTWEAZLE label](engineering/M1_DIAGNOSTIC_INTEGRATION.md#diagnostic-volume-label-and-usb-presentation) passed eight offline image checks. The later Windows trials above cover display on the isolated fixture.

2026-12-21 · #24–26. [Controlled USB comparison](engineering/STOCK_BENCH.md#diagnostic-removable-bit-comparison) reproduced H: with removable media and no letter with fixed media. Both passed all 14 file checks and safe eject. Retain the shared planner’s fixed diagnostic LUN and removable floppies. T-DIAG-02 remains open for integrated qualification.

2026-12-21 · #11/#24–26. [Live synthetic USB storage](engineering/STOCK_BENCH.md#read-only-synthetic-msc-over-usb) passed read-only Windows checks for 14 files and 13 CDC echoes. Windows assigned H: despite GPT bit 63. See the fixed-media comparison and reconnect results above (T-DIAG-02). Stock state verified after eject. Production identity, transport recovery, writable configuration and multi-LUN behavior remain open.

2026-12-21 · #25. [Disconnected USB endpoint rehearsal](engineering/STOCK_BENCH.md#disconnected-usb-endpoint-rehearsal) passed C → E → C with 464/720/464 logical bytes used. The PID request and live USB qualification remain open.

2026-12-21 · #11/#25. [Isolated SWD validation](engineering/STOCK_BENCH.md#qualified-sram-handoff-and-packet-memory) passed thread entry, upper 64 KiB SRAM, CPU access to 512/1,280 bytes of USB packet memory and return to stock. Live USB transfers and host qualification remain open.

Issue #24 starts with a bounded command block wrapper decoder in the [host-testable Rust core](../../mountweazle/crates/core/src/bot.rs). It checks framing and wrapper fields, preserves the opaque tag, and borrows the declared CDB slice. The follow-up below adds software phase ordering and reset recovery. Subclass semantics, SCSI dispatch and endpoint I/O remain pending. This increment adds no linked firmware or hardware behavior. MW-USB-01, MW-SCSI-01, MW-SEC-01; ADR-004/018. The pinned USB MSC BOT 1.0 reference, sections 5.1 and 6.2, supplied the field and framing rules. [Reference library](REFERENCES.md)

At base `fdd3604`, four host tests cover short/long frames, bad signature, little-endian transfer lengths, zero-length direction, opaque tags, CDB padding, all flags and command lengths, and all LUN encodings for each supported maximum. From `mountweazle/crates/core`, run `cargo test --locked --offline`, `cargo fmt -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo build --locked --release --target thumbv7em-none-eabi`. The pinned Rust 1.100.1 host tests, lint/format checks and ARM library build passed. The decoder was published in `dfcda48`.

At base `dfcda48`, the [transport state machine](../../mountweazle/crates/core/src/transport.rs) and [host tests](../../mountweazle/crates/core/tests/phase_order.rs) model BOT 1.0 sections 5.3 and 6. A command remains active through confirmed CSW transmission. Early data termination uses endpoint HALT and clearance before status. Phase errors require reset recovery. The model counts relevant IN bytes and processed OUT bytes for residue, rejects premature successful completion, and discards command state on class reset. Recovery requires clear-HALT on IN followed by OUT. The endpoint adapter must quiesce pending transfers before reset and serialize completions; cancellation on the physical controller remains unverified.

All eight host tests passed, including the thirteen host/device intent cases, interrupted data in both directions, CSW bytes and reset ordering. The same format, Clippy and target build commands above passed with Rust 1.100.1. A target object containing a byte array sized by `size_of::<Transport>()` measured 20 bytes with `arm-none-eabi-nm -S --radix=d`. The production firmware has no linked instance. The phase ordering, reset recovery and PR checks were published at `a33e8aa`. [Hosted run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49372965312)

The [synthetic SCSI integration tests](../../mountweazle/crates/core/tests/synthetic_scsi.rs) at development base `a33e8aa` drive one volatile direct-access scratch LUN through two RAM endpoint slots. The fixture implements TEST UNIT READY, standard INQUIRY, fixed-format REQUEST SENSE, READ CAPACITY(10) and bounded READ/WRITE(10). Each endpoint holds at most one 64-byte packet. Unconsumed data and CSWs apply backpressure; class reset cancels both slots. The scratch medium and staged replacement each occupy 1,024 bytes of host memory. A partial OUT never commits the staged replacement. The fixture lives exclusively under Cargo integration tests and adds zero production firmware bytes.

Rust 1.100.1 passed six new integration tests and all eight prior tests, format, Clippy and the ARM release library build. The new transcripts cover command failure/sense, last-block access, neighboring-block preservation, partial OUT and reset, direction mismatch, packet-slot backpressure and cancellation of a queued CSW. Reproduce with `cargo test --frozen --test synthetic_scsi` in `mountweazle/crates/core`. Only the core library is cross-compiled. Actual endpoint completions, multi-LUN behavior, diagnostic FAT, Windows binding and physical media remain separate work.

### M1 software evidence on development base `b4dff03`

The 98-byte experimental configuration groups diagnostic ACM interfaces 0/1 and one transparent-SCSI BOT interface 2. A descriptor walk checked class bindings, endpoint types and maximum packets against [candidate C](engineering/USB_PMA.md). Calculated usage is 464 of 512 PMA bytes including BTABLE and both EP0 banks. RAM tests covered BOT GET MAX LUN, class reset with a queued CSW, and independent ACM control-line and line-coding requests. Runtime PMA placement, notification scheduling, actual enumeration and host binding are open. The owner chose to leave the native identity unassigned pending review of the [identifier request](engineering/USB_IDENTIFIER_REQUEST.md). MW-USB-01/03/05 and ADR-004 apply.

The initial event dictionary distinguishes USB lifecycle, BOT reset, controller fault and journal failure. The bounded queue reserves one fault slot; two 18-byte events fit in the tested 64-byte record. Loss counters saturate. A journal failure can reach runtime diagnostics without recursively requesting persistence. An integrity envelope with store ID, version, generation, CRC and final commit marker isolates event batches and opaque settings/profile sets. Tests exercised 65 programming-prefix cuts, 512 individual bit flips, readback selection and conflicting equal generations. Semantic profile validation, format migration, rotation/wear, physical readback and restore remain open. This is local evidence for MW-LOG-01/02 and MW-CFG-01/02 under ADR-012/015.

Rust 1.100.1 passed all 22 host tests in both debug and release, formatting, all-target Clippy with warnings denied, and debug/release library builds for `thumbv7em-none-eabi`. Repeat with the frozen Cargo commands above in both profiles. Target object symbols sized by Rust layout measured 20 bytes for BOT state, 8 for the diagnostic port, 24 per in-memory event, 3 per filter and 208 for the eight-entry queue. Firmware has no linked instances. Device stack, timing and wear remain unmeasured. Three hosted jobs passed for the published M0 closeout SHA. [Hosted stock and mixed build](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49383858271)

### Candidate settings and profile validation

Development base `f2b122c`. The [validator](../../mountweazle/crates/core/src/settings.rs) parses an immutable schema-1 INI snapshot and resolves named mechanism profiles before exposing a candidate. This M1 subset supports drive A/B unit bindings, distinct instance IDs, profile references, and profile or per-drive head-settle times. The test bundle embeds named profile sections so a replacement includes the definitions it references. Timings are checked against caller-supplied per-unit limits. The [host fixtures](../../mountweazle/crates/core/tests/settings.rs) use synthetic limits. Unknown settings produce an explicit unsupported error in this subset. Production file assembly, broader schema, migration, activation boundaries and physical persistence remain open under MW-CFG-01/02 and ADR-005/012.

The experiment bounds input at 2,030 bytes and eight profile definitions. A validated candidate view occupies 56 bytes on thumbv7em and borrows its source. These are prototype bounds; the parser has no linked production instance. The tests rejected missing profiles, conflicting units or instances, malformed INI, unsupported schema, unavailable units and unsafe overrides before modifying the candidate slot. Recovery across all 257 byte-prefix cuts of a 256-byte replacement exposed exactly one complete generation. A committed, correctly checksummed payload containing a missing reference produced an explicit recovery error. Across the crate all 26 tests passed in debug and release; formatting, all-target Clippy with warnings denied and both ARM library builds passed. Reproduce from the crate with the frozen Cargo commands above and `cargo test --frozen --release`. Board timing, parser stack high-water and power-loss behavior on silicon remain unmeasured.

### Separate-file snapshots, backup compatibility and rotation

Local M1 work on `5a43049`, issues 28 and 27, MW-CFG-01/02, MW-LOG-02, ADR-012/015. The [snapshot API](../../mountweazle/crates/core/src/snapshot.rs) consumes CONFIG.INI and separate named profile bodies pinned by the directory reader to one immutable revision. It rejects mixed revisions, colliding FAT names, section injection, overflow and missing dependencies. Scratch is disposable until validation succeeds. A future FAT reader must actually hold the directory and all file extents stable across reads; a matching file timestamp does not establish coherence. The tested maximum assembled candidate is bounded by the existing 2,030-byte payload budget.

The settings-only MWBK v1 experiment wraps the validated active MWCF payload with a 12-byte opaque source key, source generation, format version, length and CRC. Backup verification rereads an off-device file and compares all bytes against the intended source export. Import validates destination limits and exposes source provenance separately from the destination commit generation. A prior-format MWCF v1 reference slot with independently calculated CRC 0x205ac4bb exported successfully. Raw flash slots and the M0 synthetic recovery-test tuple are rejected as portable backup files. CRC checks accidental corruption; authenticity would require a separate trust model. [Backup and directory tests](../../mountweazle/crates/core/tests/snapshot.rs)

The [persistence planner](../../mountweazle/crates/core/src/persistence.rs) checks expected active generation, rejects ambiguous or unusable settings, and verifies readback before and after the commit marker. Settings replacement passed all 161 prefix cuts in a 160-byte fixture. In a separate event-ring experiment, 64 commits distributed exactly 16 to each of four 64-byte pages. All 4,160 programmed-prefix cuts retained the last committed generation or its complete successor. Damaged ring order and generation exhaustion failed closed. The caller must provide distinct erase domains, serialize through readback and retire queued events only after confirmation. Actual wear, erase latency, fault-reserve sizing and on-device flash behavior still require evidence. [Rotation tests](../../mountweazle/crates/core/tests/persistence.rs)

**Measured.** Rust 1.100.1 passed 33 tests in each host profile, formatting, all-target Clippy with warnings denied, and debug/release thumbv7em library builds. Five M0 recovery and two persistence regressions passed. Reproduce with the frozen Cargo checks above, including the release test suite, and the Python tests in [the approved layout](engineering/FLASH_UPDATE_ENVELOPE.md#approved-layout-and-host-acceptance). Target-sized symbols measured 16 bytes for a file view, 24 for a profile view, 72 for the import view and 16 for a write plan, excluding caller-owned scratch. The maximum backup is 2,058 bytes (2,030 payload plus 28 overhead). Independent stock production and debug application binaries matched the [M0 hashes](engineering/M0_STOCK_SHA256SUMS.txt); the experiments have no linked device instances.

**Options reviewed before the owner decision below.** The AT32 header exposes a 96-bit hardware identifier. Stock firmware uses its three words in the legacy USB serial. The compatibility fixture verified that two source IDs with identical settings and generation produce distinguishable backups, even though either candidate can pass destination compatibility checks. Choosing the shipped source key therefore affects what every exported file reveals and whether same-board recovery can recognize a board after complete erase. Recommend the first 96 bits of a versioned, MountWeazle-backup-specific SHA-256 digest of the hardware ID with a specified byte order. This preserves recognition after erase and avoids embedding the raw serial; the result remains linkable across backups. Alternatives are the raw identifier (direct correlation with legacy USB) or a locally generated random ID (rotation possible; requires a separate continuity policy after erase). The format uses synthetic keys pending this decision. The choice does not allocate a USB identifier. [AT32 definition](../../inc/mcu/at32/f4.h) · [Legacy serial formatting](../../src/usb/core.c)

### Approved backup controller identity and simulated erase

The owner approved a MountWeazle-specific digest for settings backup provenance (issue 28, MW-CFG-02, ADR-012/015). Local implementation on `ad73144` writes MWBK v2. The source field is the first 12 digest bytes, in order, of SHA-256 over the ASCII domain `MountWeazle/backup-origin/v1`, one NUL byte, then three 32-bit factory UID words in increasing register address order, each serialized little-endian. The output is stable and linkable across exports. It supplies no authentication. The export computes this field from the supplied factory words. The independent portable import accepts MWBK v1/v2. Same-controller recovery requires v2 and an exact source match. Previously opaque v1 keys cannot establish this provenance. USB serial formatting and PID allocation are separate. [Derivation](../../mountweazle/crates/core/src/backup_identity.rs) · [Backup operations](../../mountweazle/crates/core/src/snapshot.rs)

**Measured in software.** Using synthetic words only, the [erase test](../../mountweazle/crates/core/tests/snapshot.rs) saved and checked an off-device backup at generation 42, erased every byte of a 256 KiB user-flash model, confirmed both settings slots empty, rejected a different controller and restored settings at generation 1. A fresh export reproduced the original 96-bit source identity. Four independent fixed SHA-256 vectors passed. A separate comparison with Python hashlib matched all 1,024 synthetic triples (words i, low 32 bits of i × 0xdeadbeef, rotate-right-13(i) for i from 0 to 1,023). All 35 Rust tests passed in debug and release, with clean formatting, warnings-denied Clippy and both frozen thumbv7em library builds. In the ARM release archive the digest function symbol measured 476 bytes, excluding constants; there is no production firmware instance. Target stack, latency, actual UID readout, physical recovery and authorization for bench testing remain open. The published seven-file predecessor passed all three hosted checks.

### Journal batch acknowledgement

Issue 27, MW-LOG-02 and ADR-015. On base `8890aee`, a single cooperative [journal writer](../../mountweazle/crates/core/src/persistence.rs) holds the prepared page and its FIFO prefix across delayed or failed completion. Producers may enqueue newer events while readback is outstanding. A second batch waits until readback of the selected slot matches the entire committed image. A successful acknowledgement removes exactly the original prefix once. The adapter must serialize flash operations, supply current page reads and drain outstanding callbacks on reset. An actual reboot loses the volatile queue; committed pages follow the existing recovery procedure.

**Measured in host simulation.** An uncommitted page, wrong slot, stale generation, duplicate completion and 512 individual single-bit readback faults left pending events intact. A critical event arriving during the first write survived to the second batch. Reproduce with `cargo test --frozen --test persistence` from the core crate. All 36 host tests passed in debug and release, as did format, warnings-denied Clippy and both Cortex-M4 library builds. Target object symbols measured 192 bytes for the four-event/64-byte writer and 2,272 bytes for the eight-event/2,048-byte writer, including the retained page image and excluding caller scratch. These are experimental configurations. The firmware has no linked instance. Remaining work includes bounded flash scheduling, physical readback/latency and wear qualification. [Regression test](../../mountweazle/crates/core/tests/persistence.rs)

### Interrupted journal operations and delayed callbacks

Local M1 simulation on `4360ad8`, issue 27, MW-LOG-02 and ADR-015. The [host NOR fixture](../../mountweazle/crates/core/tests/flash_callbacks.rs) drives the journal writer through page reuse, separates hardware completion from notification delivery, and models prefix erasure and one-to-zero programming of the body and final marker. The simulated adapter waits for the old physical operation to stop, invalidates its callback epoch and reconciles against a fresh page read before retrying. A warm retry retains the frozen batch and later arrivals. A cold restart drops the volatile queue and begins from the latest complete on-page generation.

**Measured in software.** All 262 small-page interruption scenarios passed (every byte boundary of 64-byte erase, 62-byte body or two-byte marker, each with warm retry and cold restart). All 30 selected boundary scenarios passed at the development board's 2,048-byte page geometry. A separate regression delivered an old notification after the replacement operation physically finished with the same serial number; only the current epoch could advance it. The prior committed page survived each interruption. All 39 host tests passed in debug and release, as did formatting, all-target warnings-denied Clippy and both ARM library builds. Reproduce the new cases with `cargo test --frozen --test flash_callbacks` from the core crate. This host-only fixture adds zero linked firmware bytes. Actual erase patterns, reset behavior, latency, wear and hardware callback handling remain unverified. The [stock AT32 build](../../src/mcu/at32f4/Makefile) uses the [synchronous FPEC driver](../../src/mcu/stm32f1/fpec.c). A bounded production service must separately handle device busy timeouts and fault reporting.

### Journal deadlines, diagnostic fallback and the AT32 execution window

Local M1 base `c7545d6`. Under MW-LOG-02, MW-DIAG-01, MW-USB-03 and ADR-004/015, the [cooperative service](../../mountweazle/crates/core/src/flash_service.rs) checks the physical completion status, verifies each erase/body/marker, and shares a finite retry budget across the batch. A protection error or expired busy deadline disables further journal access. Failed marker readback retains the queued prefix. A native CDC terminal can request `STATUS` followed by LF or CRLF and read the latched failure on its dedicated bulk IN pipe. Requests and replies are bounded to full-speed endpoint capacity. Device integration must quiesce endpoint work on reset or personality change. The legacy handler has no route through this parser. [Host regression fixtures](../../mountweazle/crates/core/tests/flash_service.rs)

**Measured in software.** Five new tests exercise permanent busy, late completion, immediate protection failure, erase and program errors sharing a retry budget, write-window withdrawal, unconfirmed marker, volatile queue retention and CDC backpressure/recovery from oversized command lines. All 44 host tests passed in each profile; fmt, all-target Clippy with warnings denied and both thumbv7em library builds passed. A target-sized symbol measures 2,296 bytes for Service<8,2048> (+24 versus the writer) and 28 for DiagnosticPort (+20 versus control state alone). These exclude caller scratch and stack. The service uses an injected backend; a timeout can be observed only while the CPU can execute its poll. No hardware timer value or safe window has been qualified. Independent prod/debug stock firmware BINs matched both M0 hashes.

**Documented and measured constraint.** The AT32F403A datasheet v2.04 table 16 gives a 2 KiB erase time of 50 ms typical and 500 ms maximum and a programming time of 50 µs typical and 200 µs maximum. The reference manual v2.06 §5.2 warns that flash reads can halt the core during erase/program. The installed CCT7's 256 KiB and approved 190 KiB persistence envelope lie in bank 1. In the rebuilt production ELF, `vector_table` is at 0x08004000, `IRQ_19` at 0x0800796c, `usb_process` at 0x08007aa4 and `fpec_page_erase` at 0x0800686c. A normal return from a flash command or an empty USB queue cannot promise an uninterrupted window for a future host request. The time values are publisher specifications, not board measurements. [Device characteristics](https://atkap.arterytek.com/download/DS/DS_AT32F403A_V2.04_EN.pdf#page=39) · [Artery manual, flash operations](https://www.arterychip.com/download/RM/RM_AT32F403A_407_EN_V2.06.pdf#page=81) · [Stock linker layout](../../scripts/stm32.ld.S)

**Link-only sizing experiment.** Run `PATH="$PWD/.venv/bin:$PATH" python3 mountweazle/probes/journal-sram/size_layout.py` from the repository root. The [probe](../../mountweazle/probes/journal-sram/size_layout.py) builds the pinned stock baseline in disposable storage, reserves the reset flag and aligns the vectors to 512 bytes, then relinks stock text, constants, vectors, data and BSS into the existing 32 KiB SRAM linker window. Production and debug both linked; the dynamic-buffer start left 9,928 and 8,184 bytes respectively within that window. The production vector table moved to 0x20000200, IRQ19 to 0x20003b6c and USB polling to 0x20003ca4. These are stock-only placement measurements. This ELF has no flash bootstrap, startup copy or runtime tests. A production design must budget the new services, stack and buffers; interrupt and absolute-address dependencies require audit. The sizing check assigns no target flash pages.

**Owner disposition requested for target integration.** Recommend a build-only SRAM execution experiment for operation while native USB is attached, retaining quiescent-only erase as fallback and excluding active flux/media operations. Measure the linked cost of the complete required path: vectors, permitted handlers, service timer, constants, transitive callees and buffers. Reject flash dependencies with an ELF/relocation audit. Bench qualification of worst-case latency and safe recovery needs separate authorization. An alternative is to prototype erase only before attachment or after a deliberate safe detach, using pre-erased space during attachment. That saves SRAM but a long session may exhaust the pool; config/staging must report a failure or defer durable acknowledgement and logs must disclose volatile-only operation. Program operations still need their own service-gap budget. Treat a quiescent-only trial as provisional against the mounted diagnostics/maintenance requirements. This decision changes no ratified ADR and assigns no flash pages or USB identifier.

### Owner-selected SRAM execution, first AT32F403A build probe

M1 issue 27, MW-LOG-02, MW-DIAG-01, MW-USB-03, ADR-004/015. The owner selected SRAM execution for attached native journal service. Quiescent-only recycling remains the fallback. The [build probe](../../mountweazle/probes/journal-sram/probe_window.py) inserts a startup copy into disposable stock 1.8 application builds and links a [read-only busy/deadline poll and alternate vector table](../../mountweazle/probes/journal-sram/window.c) with the actual IRQ19 packet handler. The build retains the full stock boot vectors. The alternate table stays inactive. No erase or program command is issued by the probe.

**Measured** on local base `4a209fc`, stock `e6396e9`, ARM GCC 14.2.1. Run `PATH="$PWD/.venv/bin:$PATH" python3 -B mountweazle/probes/journal-sram/probe_window.py`. Both independent application profiles linked. The 912-byte window starts at 0x20000200, including 336 bytes for 84 vector entries. Against matching stock ELFs, flash load grew by 456 bytes and static SRAM by 1,424 bytes including alignment. Total static SRAM is 7,696 bytes production and 7,824 debug, including the existing 512-byte interrupt and 1,024-byte thread stack reservations. **Calculated** with the previous 2,296-byte journal and 28-byte diagnostic state sizes, the 32 KiB static window would retain 22,748 / 22,620 bytes before additional native code, cache, scratch or stack growth. Stock ring selection still yields 128 KiB for the previously reported 224 KiB SRAM configuration. Stack high-water and simultaneous native buffer demand remain unmeasured.

The linker rejected injected references to a flash function and descriptor in both profiles. The probe checks the vector words, flash load range, relocated symbols, aligned flash-address literals and common indirect dispatch instructions. The checks apply to this pinned build. They cannot validate arbitrary pointers supplied at runtime. A second trial moved the stock USBD foreground poll into the window. Both links correctly rejected flash edges to EP0 receive/transmit handlers, memory clearing, CDC callbacks and endpoint setup. Debug also reached flash strings and console printing. IRQ19 alone cannot service USB reset or EP0 requests.

**Next gate.** Link the native reset/EP0 adapter, bounded descriptors and callback state under the same flash-reference guard. Exercise reset and control requests with synthetic busy time, including timeout followed by late physical completion. The caller must stay in SRAM until hardware clears busy even after a fault is latched. Integrate vector switching, allowed interrupts and unexpected exception recovery before any bench image. Actual latency, native USB operation and durable journal writes remain open. USB identity remains unassigned.

### SRAM endpoint-zero and journal deadline experiment

M1 issues 25/27, base `0cf4cb6`, MW-USB-03, MW-DIAG-01, MW-LOG-02 and ADR-004/015. The [mixed-language probe](../../mountweazle/probes/journal-sram/probe_window.py) now links the [native configuration descriptor transfer](../../mountweazle/probes/journal-sram/ep0.rs), deferred SET_ADDRESS, bus reset and a [bounded foreground step](../../mountweazle/probes/journal-sram/adapter.c) into the guarded window. The FPEC/SysTick wrapper samples physical busy and the free-running down-counter. All event, control and reply buffers are caller-owned SRAM. One step consumes a sanitized snapshot and prepares at most one 64-byte reply. Reset cancels old flags and pending address changes. The synthetic harness covers a counter wrap, reset coincident with SETUP and completion at the deadline, coalesced final IN/OUT status, and late physical idle. Production PMA event capture, hardware endpoint flushing and address-register updates are still required. The probe uses no device descriptor or allocated PID. Bulk/class reset, watchdog and fault recovery, measurement on silicon, and Windows qualification remain open.

**Measured.** ARM GCC 14.2.1 and Rust 1.100.1. From the root run `PATH="$PWD/.venv/bin:$PATH" RUSTUP_TOOLCHAIN=stable python3 -B mountweazle/probes/journal-sram/probe_window.py` where stable matches the pin. Two Rust host tests and the linked C/Rust host harness passed. The descriptor tests checked every requested prefix length 1–100, retry without advancement and setup/reset interruption. Both production and debug links passed the flash dependency guards and disjoint flash load checks. Rust EP0 code uses size optimization for both firmware profiles. The 1,476-byte window grew by 564 bytes versus the previous probe. Production/debug static SRAM totals are 8,256/8,384 bytes (+1,984 versus stock); flash load grew by 1,028 bytes versus stock. These totals exclude the caller-owned packet, journal and runtime high-water. Every run builds in temporary storage. Firmware source and bootloader rules in the installed checkout use the stock path.

**Journal regression.** The service previously accepted a completion first observed at or after the deadline if the controller already reported idle. Because the completion carries no timestamp, the service now latches the timeout before interpreting its outcome or reading the page. A physically programmed marker can be discovered on a later cold scan. The expired operation cannot retire a queued batch in the running service. All 47 core tests passed in each host profile, along with format, warnings-denied Clippy and debug/release Cortex-M4 library builds. [Deadline regression](../../mountweazle/crates/core/tests/flash_service.rs)

**Retention sizing input.** In a [host rotation test](../../mountweazle/crates/core/tests/persistence.rs) with disjoint two-page fault and four-page routine rings, 32 routine batches left the fault page intact. At 2,048 bytes per page the current eight-entry queue admits seven routine events or eight critical events per full batch. Each event occupies 18 bytes; the current format commits one batch per page. This fixture retained 28 routine events after eight rotations and the original eight critical events. Sparse flushes can retain as few as one event per page. The 95-page envelope is shared with other stores. These fixture counts establish neither a field retention target nor a wear lifetime. The [owner disposition](https://github.com/Jaegermeiste/mountweazle-firmware/issues/27#issuecomment-7726650440) reserves flash for critical faults, keeps routine history best-effort and calls for sizing both pools from measured workloads. Physical offsets and page counts remain open. [Approved flash envelope](engineering/FLASH_UPDATE_ENVELOPE.md)

## M1 integrated host and link evidence

[Diagnostic storage, journal workload and SRAM link results](engineering/M1_DIAGNOSTIC_INTEGRATION.md) cover local work on issues 24–29 at base `dba2059`. Both size-optimized retained-service links fit the application guard. The ordinary release links exceeded it. On 2026-12-15 the read-only VHD checks passed on Windows 11 and Windows Server 2025. Native USB binding, on-board timing and field retention sizing remain pending. M1 remains open.

The [offline recovery and integration checks](engineering/M1_OFFLINE_RECOVERY.md) at base `f4d1e26` cover 38 simulated update interruptions and failure cases, the upper SRAM ownership guard, diagnostic recovery, STATUS receipts and synthetic UFI capacity reads. Partial images can pass the stock startup check. Forced bootloader recovery and on-board memory behavior remain unverified.

The [M1 asynchronous ownership and identity assessment](engineering/M1_ASYNC_OWNERSHIP.md) records work at base `582c48a`, including guarded reset, delayed completion, role-specific synthetic identifiers, resource budgets and outstanding Windows and hardware gates. M1 remains open.

The [Windows identity rerun and M1 USB packet evidence](engineering/M1_WINDOWS_AND_BULK.md) records the published fix at `966aa8f`, verified WSL self-test procedure, shared packet adapter and owner-approved native controller digest. Synthetic checks passed. Windows USB identity and physical qualification remain open.

## Stock bench preflight

On 2026-12-15 read-only WSL identification confirmed V4.1 firmware 1.6, 224 KiB SRAM and a 128 KiB stream buffer. The [stock bench record](engineering/STOCK_BENCH.md) reconciles the static linker limit and documents an updater failure that returned exit code zero in simulation. A subsequent [information-only mode test](engineering/STOCK_BENCH.md#information-only-mode-transition-2026-12-15) confirmed bootloader 1.6 and return to application 1.6. The stock reconnect timed out both ways. A [bounded WSL probe](engineering/STOCK_BENCH.md#bounded-wsl-reconnection-2026-12-15) subsequently passed three round trips on the same board. Physical update and rollback remain open. The [M1 storage probe](engineering/STOCK_BENCH.md#m1-diagnostic-and-journal-storage-integration) moved 8 KiB into the guarded arena in host and sizing tests.

## External UFI reference

Jamie Craig's pinned implementation was inspected in a separate checkout. The [reference review](EXTERNAL_UFI_REVIEW.md) records source observations, author reports and independent host checks. The default PMA budget reproduces the reported 576-byte composite allocation. Hardware and host compatibility gates remain open.

## Licensing evidence

The repository has separate MIT terms for original MountWeazle contributions and preserved upstream terms and notices. The [engineering inventory](engineering/QUALITY_RELEASE.md#upstream-and-licensing) records the inherited LGPL-marked build script and installed Python dependency licenses. T-DIST-01 has partial evidence. Hosted source ZIP and tar.gz verification passed for all 149 exported files at `509a781`. The eventual release candidate requires its own dependency and artifact inventory.

## Evidence template
```
Date / operator:
Requirement IDs / test IDs:
Milestone:
Upstream SHA / project SHA / dirty status:
OS / compiler / tools / board / media fixture:
Authorization (if hardware/destructive/publish):
Command / procedure:
Expected:
Observed:
Status: PASS | FAIL | BLOCKED | NOT_RUN
Evidence path / checksum:
Resource impact:
Risks / deviations / ADR:
Next step:
```
Store sanitized evidence or local references; update TRACEABILITY.csv status only with actual evidence, retain history in repo. New requirement ID never reuse old ID; revise baseline with owner approval. Record open experiments and resolution; note any unrun tests in each change report.

### M1 flash headroom and configuration C copies

2026-12-15, development base `e83d9c3`, #11/#24/#25/#27. The
[comparison](engineering/M1_FLASH_HEADROOM.md) saved 1,328 B with final
Rust size tuning and a further 3,064 B with experimental Arm helpers.
Foreground BOT bank copies cost 168 B. Keep the helpers isolated pending
target execution and timing tests. No change to M1 acceptance or USB IDs.

### M1 instruction-level tests and BOT clear recovery

2026-12-15, base `a3c600b`, #11/#24/#25/#27. [Thumb and mixed recovery tests](engineering/M1_THUMB_RECOVERY.md)
confirmed both assembly fast paths and rejection of stale clear acknowledgments.
Compact links with foreground PMA leave 9,624/8,016 B production/debug flash.
Keep default helpers pending physical timing evidence. M1 remains open.

### Hosted linker diagnosis and CDC packet handling

2026-12-15 · Development base `6857958`, M1 issues #11, #24–26.
MW-USB-01/03, MW-DIAG-01/02, MW-SEC-01, MW-ENG-03/06.
T-USB-01/03, T-SEC-01, ADR-003/004/018.

[Hosted run 49626380829](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49626380829)
passed the Windows job, Rust checks and stock proof. The emulator step
stopped before Thumb execution. The loader combined adjacent executable
`.window` and writable `.data` and `.bss` into one RWE segment. The local
distribution linker disabled this warning by default. Explicitly enabling
`--warn-rwx-segments` reproduced the failure with fatal warnings.
The local correction separates flash, reset flag, SRAM code, mutable state
and optional upper storage with PHDRS. It derives permissions from input
sections, checks every successful probe link with readelf and keeps
warnings fatal. This changes ELF metadata only. Both binary digests in
[M1 Thumb recovery](engineering/M1_THUMB_RECOVERY.md) matched on the local
toolchain with the correction alone. No MPU configuration is implied.

The [diagnostic adapter](../../mountweazle/crates/core/src/native_usb.rs)
previously retired the OUT ticket after parsing one line, leaving the caller
responsible for retaining any suffix. It now accepts the entire valid packet,
retains at most one packet and parses at most one further line when moving a
reply into the IN slot. It snapshots journal status at packet receipt. A class
reset leaves this state intact. A drained bus reset discards it. A malformed
byte count invalidates the partial line through LF to prevent joining two
fragments into a recovery request. Recovery remains gated on acknowledgment
of all accepted replies and a safe detach boundary.

[Host tests](../../mountweazle/crates/core/tests/native_usb.rs) exercise
every split of five mixed commands, 65 reset positions in a packet of 64
line feeds, malformed counts, duplicate completions, BOT class reset and
recovery followed by another status request. Frozen debug and release tests
each passed 88 cases. Formatting, Clippy with warnings denied, both Thumb
library builds and the twelve sizing links passed. Repeat the commands in
the Thumb record with the isolated emulator and Rust 1.100.1. Each profile
again passed 9,636 helper and 218 PMA calls. The CDC cases run on the host.

With PMA and final s, the adapter adds 380 B flash per profile. Existing
helpers use 42,972/44,580 B production/debug. Compact helpers use
39,908/41,516 B, leaving 9,244/7,636 B. Lower static usage rose 72 B to
19,248/19,376 B including alignment. Upper state, endpoint allocation, DMA
and IRQ reservations stay unchanged. No hardware, media, Windows USB
binding, timing or M1 exit claim follows from these checks.

Repeat with the archive URL and SHA-256 in the [workflow](../../.github/workflows/m0-link.yml)
and prepend its bin directory to PATH. With the verified Arm GNU 14.2.Rel1
archive (ld 2.43.1.20241119), both the isolated linker correction on
6857958 and the subsequent CDC variant passed locally. The distribution
toolchain (ld 2.45.50.20251209) produced equal sizes and different binary
hashes. Compare only like toolchains. The following compact SHA-256 values
are for local execution with the workflow toolchain, pending hosted rerun.

| Variant | Production | Debug |
|---|---|---|
| Linker only | `78fe0b1520305f223b3ca86eeb4a36bc4f12ae0733c9eb92069d4ffe706eaf6e` | `6ce05c2d27dd39428717408d189ff7e3c96aab69378c3a95eb0a881229c59b60` |
| With CDC | `e548407e662e2dc9df88b4cf70e646ba51b1d644769e856e23bc81b7bdc16141` | `0636069caa732e5bc57ecff222c813675ad314af8b8280ac7c975b07b9b1318e` |

## M1 · Composite control and reset ownership · 2026-12-15

**Published and measured.** The [hosted rerun](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49689070948)
at `7002c418cbe2462302f09fc5119386a4b474be47` passed the Windows diagnostic
and AT32F4 jobs after the segment split in `6466f0f` and CDC retention fix
in `7002c41`. Both compact images matched the With CDC hashes above. Each
profile exercised 9,636 memory calls and 218 PMA calls, reaching both stock
fast paths. Both additional CI runs passed. This run predates the changes below.

**Local implementation on 7002c41.** Issues #11, #24 and #25, MW-USB-01/03,
MW-SEC-01, MW-ENG-03/06, ADR-003/004. Partial T-USB-01/03 evidence.
[Composite](../../mountweazle/crates/core/src/composite.rs) serializes
configuration C class requests and shares one inclusive LUN limit between
GET MAX LUN and wrapper validation. Forward every SETUP before dispatching
standard requests. Only the current control transfer can complete coding
or HALT recovery. BOT reset waits for both bulk banks and the storage owner.
CDC continues independently, including an on-demand SERIAL_STATE ticket.
Bus reset additionally waits for EP0 and all three CDC banks before allowing
fresh configuration. Keep the owner and counters alive across resets.
The adapter must supply a coherent idle observation, retain notification
bytes until ACK and never reset the individual functions behind the owner.

**Host verification.** The [routing suite](../../mountweazle/crates/core/tests/composite.rs)
covers 8,160 single-byte mutations, 256 configured limits, 4,096 wrapper
pairs, all 8 storage and 128 bus idle combinations, repeated resets and
stale completions. The [RAM SCSI suite](../../mountweazle/crates/core/tests/synthetic_scsi.rs)
now uses the same owner. A new regression reproduced WrongPhase on reissued
READ CAPACITY when a CDC SETUP superseded the pending reset status. The RAM
adapter now retires queued packets and staged data even when no reset ACK
is due. It rejects the late completion and finishes the replacement read.

**Reproduction and resources.** Rust 1.100.1 in mountweazle/crates/core,
`cargo fmt -- --check`, `cargo clippy --frozen --all-targets -- -D warnings`,
`cargo test --frozen` and `cargo build --frozen --target thumbv7em-none-eabi`
all exited zero. Repeat test and build with `--release`. Both profiles passed
96 tests including 17 SCSI cases. Run the Thumb probe above with `--emulate`
on each of the two Arm toolchains. Both passed twelve sizing links apiece
and the same helper counts as hosted. The workflow toolchain produced these
local compact image SHA-256 values with PMA copies and final s.

| Profile | Existing helpers B | Compact B | Compact free B | Lower SRAM B | Compact SHA-256 |
|---|---:|---:|---:|---:|---|
| Production | 43,812 | 40,748 | 8,404 | 19,264 | `b6c6059d9933cb46bba604570f79577095252f650cd041144b63fcb5cf3fab93` |
| Debug | 45,420 | 42,356 | 6,796 | 19,392 | `0cec141175b090c6dad966bbab636028585138e1b23472ab3087b28d9b92d355` |

**Calculated** against the published sizing probe with the same options,
+840 B flash and +16 B aligned lower SRAM per profile. Upper storage remains
8,192 B. No new heap, PMA allocation, IRQ, timer, DMA, flux, persistent or
bootloader reservation. **Unverified** stack high-water, timing, actual bank
idle signals, silicon behavior, Windows binding and simultaneous traffic.
The linker retains foreground methods for sizing. Emulation exercises memory
and PMA helpers only. This does not install the dispatcher in the flash-busy
SRAM handler or assign a USB identity. Next check hosted hashes, then test
the controller adapter against simulated bank and status events before any
separately authorized device trial. M1 remains open.

## M1 growth envelope and host updater

2026-12-15 · Issues #11, #27, #45. MW-REL-02, MW-LOG-02, MW-CFG-01,
MW-ENG-03/06, ADR-003/015. Partial T-REL-02 and T-ENG-03/06 evidence.
The [hosted run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49717936300)
at `fd3a966c6407a46ee14c3163bf7c333e984925c9` passed Windows diagnostics
and both Thumb profiles. Both additional CI runs passed. The changes below
are local on that base.

**Approved.** The [CCT7 envelope](engineering/FLASH_UPDATE_ENVELOPE.md#approved-m1-growth-envelope)
reserves the upper 110 KiB independent of application size. Stock builds
retain the 48 KiB guard. The new layout does not authorize a larger transfer.

**Host compatibility.** Stock Greaseweazle 1.23 cannot consume a 128 KiB
application through its update CLI. Windows distribution VERSION 1.23 was
inspected statically, without launching the blocked executable. SHA-256:

| File | Digest |
|---|---|
| gw.exe | `654602a5d2c8ce7a828164838edb7e06e90f2a908f1238383ef7a95c4d797996` |
| lib/greaseweazle/tools/update.pyc | `4b61516a2c6c1caa95be39b6c8c845dd6d6618cc35c2958316e1b2591d9f2bc3` |
| lib/greaseweazle/usb.pyc | `fcbbb4333e7e4cacf6a857aa8797db0dfc2da1547bf9dd0fdb5294d057933f65` |

Inspect with `strings -n 3` on the packaged modules. The parser contains
GWUP, `<2H`, upd_len, footer and CRC constants. The USB module contains
`<2BI` and update_main_firmware. These match the Ubuntu 1.23+dfsg
[source observations and package arithmetic](engineering/M1_FLASH_HEADROOM.md#package-and-recovery-experiment).
A 16-bit entry length includes eight footer bytes. Longword alignment caps
raw data at 65,524 B. The 32-bit transport length applies after extraction.

**Measured on Linux.** The [installed command entry point](engineering/test_update_layouts.py)
ran with mocked files, mode and device, with serial and network blocked.
With and without force, raw 128 KiB, the footer-bearing payload and MWT0
failed before transfer. A maximum conventional catalogue delivered 65,532 B.
A second matching entry was ignored. The lower-level mocked command encoded
131,080 B. This establishes framing only. Recommend a separate MountWeazle
host updater for extended images, retaining stock tools for stock recovery.
Require independent trusted artifact and target checks, exact byte counts,
bounded deadlines, verified completion and post-update identification.
No production updater, live transfer or Windows execution was tested.

**Local M1 model.** [Page partition tests](../../mountweazle/crates/core/tests/flash_layout.rs)
enumerated 3,249 pairs, accepting 990 disjoint splits. The experimental
packing reserves two settings pages and two three-page diagnostic banks.
Up to 47 pages remain for critical and routine rings with at least two each.
Other stores would reduce this ceiling. Internal offsets are provisional.
The page planner validates supplied geometry and cannot authenticate it.
A RAM fixture committed two settings and diagnostic generations and recovered
generation two after a maximum application and three shorter overwrites.
It checked bootloader and store sentinels. This is independent of actual
loader handoff or media. Old 77/85-page routine rings are rejected.
The journal root frame stayed 160 B for 4, 16, 32 and 45 routine pages.

**Reproduction.** Repeat the [sizing and test commands](engineering/M1_FLASH_HEADROOM.md#journal-pressure-and-stack)
with the workflow toolchain. Exit zero for 14 Python tests, stock boundary
walk, 101 Rust tests in each profile, strict Clippy, formatting, both Thumb
builds and twelve optimized sizing links. Both emulations matched the
published compact SHA-256 values, 9,636 memory and 218 PMA calls each.
The retained sizing paths still use 40,724/42,332 B compact flash and
19,264/19,392 B lower static SRAM with 8,192 B upper storage. The new page
planner is host-tested and not retained as a hardware backend. Its final
integration cost and runtime stack high-water remain unknown. PID request
1457 remains open. No hardware or release qualification changed.

### Offline update and M1 recovery probes on `01d09dc`

2026-12-15. [Hosted run 49720603121](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49720603121)
passed on the published 14-file change. Its compact hashes matched the
prior link. Everything below was tested locally on that base. Scope covers
EXP-04–08 and EXP-16, ADR-003/004/012/015/018. All acceptance gates stay open.

**Update rehearsal (#45, MW-REL-02, T-REL-02).** The [offline tool and
procedure](../../mountweazle/tools/updater/README.md) use the separately
installed Greaseweazle 1.23+dfsg Python command and transfer methods on a
RAM port. Separate `git archive e6396e9` trees, Arm GNU 14.2.Rel1 and the
repository Python environment produced clean prod-at32f4 and debug-at32f4
builds with exit 0 and no compiler or linker warnings. Both application BIN
and UPD pairs matched the [M0 hashes](engineering/M0_STOCK_SHA256SUMS.txt).
Using the development label solely as a fixture, compare MWU1 bytes after
the header to the single-entry stock UPD slice `[8:-4]`. Both matched
exactly at 16,116 and 17,732 bytes. These builds contain stock code.

Seven Python tests passed. The maximum synthetic image transferred 131,080
bytes including the footer, erasing up to exclusive 0x08024800. The
self-test package SHA-256 is
`20f2c74b6887726cfb59f0972019a55c4a4d3a8b600af7413de9f23dd29238fd`.
The 82 no-retry cases cover 65 erase boundaries, nine program cuts and
eight write, response, CRC or readback faults. A separate shorter replacement
preserved trailing old application data. After four bytes, RAM held a
programmed SP and erased PC. [Stock loader](../../src/fw_update.c)
`main` tests only SP for ordinary handoff. A torn image can therefore be
selected. Successful simulated readback cannot establish physical recovery.
Require a trusted external manifest, verified target and layout, the
[backup policy](engineering/FLASH_UPDATE_ENVELOPE.md), forced loader entry
and actual rollback qualification before any live path. No loader change.

**Host evidence (#24, #25, #29, T-USB-01/02/03/05, T-SCSI-01).** The
[synthetic transport](../../mountweazle/crates/core/tests/synthetic_scsi.rs)
now exercises single-LUN UFI MODE SENSE with the pinned USB-IF UFI 1.0
§§4.4–4.5, tables 12–23. Page 01 has no retries, 05 describes 720 KiB
or 1.44 MiB, 1B has one LUN with SFLP clear, and 1C uses the fixed timer.
These are read-only test values. Tests walk every selector, current,
default and changeable pages, low-byte allocation lengths, unsupported
saved parameters, reserved fields and a 64+8 byte response. The
three-LUN transparent fixture remains separate. The [composite
owner](../../mountweazle/crates/core/src/composite.rs) retains acknowledged
CDC RECOVER across repeated bus resets until full drain. All 128 idle
masks with and without acknowledgement passed. Consume the override
before reconfiguration. Power loss and disconnect timing remain untested.

**Host evidence (#26–28, T-DIAG-01 through T-DIAG-05, T-LOG-01/02,
T-CFG-01/02, T-SEC-01).** EVENTS.LOG renders whole newest rows of one
CRC-checked event page with generation, omitted count and hex ID, boot,
sequence and uptime. It rejects unknown persisted IDs even in omitted
rows. The RAM fixture read the snapshot through FAT and BOT after reset
and a failed staging checkpoint. No physical journal backend was used.

The [provisional layout](../../mountweazle/crates/core/src/flash_layout.rs)
reserves the final two pages for independent STATUS receipts. This
supersedes the 47-page estimate above. Of 55 pages, settings take two,
staging six and receipts two, leaving at most 45 for both rings. There
are 903 legal pairs among 3,249 tested. Additional spares or crash pages
would lower this ceiling. Two committed receipts survived the simulated
maximum update and shorter replacements. An invalid nonblank peer blocks
submission even beside a valid record. Tests in both slot orders cover
63 partial prefixes, 512 single-bit changes and a resealed bad request
CRC on a 64-byte fixture. An erased newest receipt is indistinguishable
from an unused slot. Do not enable side effects until a fresh recovery
epoch and explicit reset policy can exclude old host files. Never
automatically clear a damaged receipt. The full erase backup fixture now
uses the approved store base. Export and same-controller recovery reject
all-zero and all-one UID reads. Portable import remains separately validated.

**Measured resource delta (#11).** Repeat the frozen Cargo commands above,
the [journal frame and sizing procedure](engineering/M1_FLASH_HEADROOM.md#journal-pressure-and-stack)
and the updater guide. Exit 0 for 107 tests per Rust profile, format,
strict all-target Clippy, both Thumb library builds, 14 engineering Python
tests, boundary walk, twelve optimized links and both Unicorn 2.1.4 runs.
Each emulated 9,636 memory and 218 PMA calls. The emulator covers the
memory helpers. Protocol tests ran on host. Ordinary links at
64,508/66,116 B were rejected as expected.

| Retained sizing path with PMA copies | Production | Debug |
|---|---:|---:|
| Existing memory helpers, flash B | 45,296 | 46,904 |
| Compact helpers, flash B | 42,232 | 43,840 |
| Compact margin under 49,152 B | 6,920 | 5,312 |
| Lower static SRAM B | 19,848 | 19,976 |
| Upper state B | 8,192 | 8,192 |

Compact flash grew 1,508 B in each profile. Lower static SRAM grew 584 B
for the complete 72-byte reply and 512-byte report. The journal root
used 160 B for 4/16/32 routine pages and 152 B for 43, excluding callees.
The 64 KiB arena, stream reservation, PMA, IRQ, timer and DMA assignments
are unchanged. No dynamic target allocation added. Full stack, latency,
wear and real concurrency remain unmeasured. Compact image SHA-256 values
in production then debug order follow.

```text
2c351a22d693c9004190257d9701293aac74d202f58add0847a5da94898fec50
113518183969eed6861ee56151211d73eddb9e4de0d4661e9b2ac1125b28b2af
```

**Open dependencies.** Obtain the applicable SPC/SBC texts through the
[T10 guest process](REFERENCES.md), FD-05PU comparison and actual Windows
command traces before settling additional mode pages or class behavior.
Keep the native identity unassigned pending authorization. Windows
editor caching, manual diagnostic access and CDC recovery require a live
synthetic target. Measure workload and erase latency before fixing ring
sizes. No previous production settings schema or migration fixture has
been supplied. Retain rejection of unknown versions. No hardware, media,
acceptance status or ratified decision changed.

### Public reference review and synthetic UFI transport on `14ed64c`

2026-12-20 UTC. Issues #11, #24, #26 and #29. MW-ENG-07, MW-USB-01/02,
MW-SCSI-01, MW-SEC-01, ADR-003/004/018/019. Partial T-USB-01/02,
T-SCSI-01 and T-SEC-01 evidence. M1 remains open.

**Verified hosted baseline.** [CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50593113139),
[CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50593108449)
and [stock and mixed linkage](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50593113134)
passed at `14ed64c192e417f270f8d994fcf95302a509855c`. The Windows
diagnostic volume and AT32 jobs passed. Both hosted Thumb hashes matched
the preceding ledger entry. This does not establish native USB binding.
The following changes were tested locally after that publication.

**Documented sources.** See the [reviewed inventory](REFERENCES.md#scsi-and-host-evidence)
and [selection procedure](ENGINEERING_EXECUTION.md#source-review).
All twelve new pins matched a second independent download into an empty
cache. All 29 cached files passed offline verification. Six T10 texts
remain unavailable. The live index comparison matched all five snapshots.
Guest identity and terms were left untouched. Review the specific gap
when extending transparent SCSI commands or declaring compliance.

**Synthetic tests.** The [RAM transcripts](../../mountweazle/crates/core/tests/synthetic_scsi.rs)
use the pinned UFI 1.0, BOT 1.0 and public numeric tables. The fixture
is single-LUN and write protected. No media backend is attached.

| Command or path | Source and independent check | Regression |
|---|---|---|
| READ(12) A8h | UFI §§4.7–8 tables 25–26, T10 opcode table and independent 1,440/2,880-block limits | `ufi_read12_checks_full_width_before_scaling` checks every LBA through capacity, u32 maximum, zero, overflow and reserved fields |
| READ(12) transport | BOT §§5–6, compare READ(10) data and FAT signatures | `ufi_read12_packet_reset_residue_and_sense` covers stale completion, failed IN phase, full residue and sense 05/21/00 or 05/24/00 |
| WRITE(10/12) 2Ah/AAh | UFI §§4.18–19 and §5, T10 key 07 and ASC/ASCQ 27/00 | `protected_ufi_writes_fail_before_data_and_report_precise_sense` checks no-op zero count, refusal before data, OUT halt, sense and subsequent read |
| INQUIRY, MODE SENSE(10), REQUEST SENSE | Linux `1e61db4` usb_stor_ufi_command and usb_stor_Bulk_transport, UFI §§4.2, 4.4–5, 4.11 and BOT §6 | `linux_ufi_allocation_overrides_preserve_bot_residue` exercises 36/8/18-byte replies with equal and larger wrappers, header length and status ordering |

The Linux cases are independently constructed from source. Actual host
traffic, class choice and Windows behavior still require observation.
SCSI opcode applicability cannot be inferred from a UFI implementation.

**Measured locally.** From the root run the [reference checks](REFERENCES.md#revision-review),
`.venv/bin/python -B -m unittest discover -s docs/mountweazle/engineering -p 'test_*py'`,
the frozen Cargo profile checks above and the [Thumb emulation procedure](engineering/M1_FLASH_HEADROOM.md#journal-pressure-and-stack).
The first full Python run used the system interpreter and lacked intelhex.
The existing virtual environment passed 17 tests, including three offline
drift and access tests. Rust 1.100.1 debug and release profiles passed 111 tests each, format,
strict Clippy and both Thumb library builds exited zero. The new workflow
was parsed and its command exercised locally. Hosted scheduling awaits
default-branch integration.

With Arm GNU 14.2.Rel1 all twelve optimized sizing links passed. Ordinary
64,552/66,160 B links were rejected by the 48 KiB guard as expected.
PMA-copy links used 45,440/47,048 B with existing helpers or 42,376/43,984 B
compact, up 144 B each. Compact margins are 6,776/5,168 B. Lower static
SRAM remains 19,848/19,976 B and upper storage 8,192 B. No extra packet
bank, DMA, IRQ, timer, heap, stream or persistent reservation. Runtime
stack and timing are unmeasured. Unicorn 2.1.4 exercised 9,636 memory and
218 PMA calls per image. Command execution was tested on the host.
Production and debug compact hashes follow in that order.

```text
b15a257139d450dcd790af2b4b8c6f6880c9efc6f632f81d1b871938ef6002b9
51ffe28903b2c6929935a2b2942017b6ca7277d251a9d8850d72c7b4e9d84cac
```

**Owner decision pending, EXP-08 and MW-MNT-02/03/04 feasibility.**
An isolated RAM probe committed read-only STATUS IDs 1 and 2 at boot 7,
settings generation 9. Repeating ID 2 produced Replay with both receipts,
Unrecoverable after one damaged bit in the newer receipt, and a new
preparation with the newer page blank or both pages erased. Boot 8
rejected the old submission after full loss. No command was executed.
The ignored evidence directory `m1-refs-14ed64c` contains `receipt.rs`
and `replay`. A changed numeric boot ID alone cannot guarantee freshness
after erase. A blank page may also be normal during initial provisioning.

Recommend preserving diagnostic reads and requiring explicit operator
confirmation to establish a new submission context after lost or ambiguous
history, invalidating prior staged requests and confirmations. Automatic
reinitialization reduces operator effort but depends on independently
verified freshness and reliable detection of history loss. Neither is
established. Keep the prototype read-only until the policy is settled.
Do not silently clear receipts or infer that settings recovery authorizes
command replay. No change to the ratified M5 scope.

### Option A and ARM size review on `fcdc60a`

2026-12-20 UTC. M1 #11, #26, #27. EXP-08, MW-DIAG-01/03/05,
MW-SEC-01 and early MW-MNT-01/02/03/04 work under ADR-004/011/018.
The owner selected explicit recovery. This supersedes the pending choice
above. No M5 command, target flash driver or USB identifier enabled.

**Publication.** Reference review `7d0d89f` and UFI `fcdc60a` reached dev.
Both [CI runs](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50594876255)
[passed](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50594870650).
[Mixed linkage](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50594876147)
passed with both local baseline Thumb hashes. Subsequent results below are local.

**Receipt experiment.** Only the read-only STATUS fixture can be staged.
A blank, missing, damaged, mixed, disconnected, older-format or exhausted
pair reports RecoveryRequired. Keep diagnostic reads and settings available.
Only issue a challenge while suspended. Serialize the transaction, revoke it
on reset or state change and accept an exact single-use ASCII response
for that attempt. Issue a separate fresh 128-bit submission context.
Write two distinct slot anchors with readback before and after each marker.
The second plan requires committed first-page readback. Recheck both pages
before admitting any newly submitted work. Never execute restored files.

SUBMIT.BIN v2 has magic MWS2, little-endian boot, ID, configuration generation
and length (four u32 fields), 16 context bytes and little-endian CRC32 over
the header and exact command together. The enclosing receipt adds the prior
ID, allowing sparse increasing IDs while detecting broken history. Each
44-byte payload fits the existing two-page allocation. CRC protects against
accidents. A hostile host or restoration of an entire coherent older pair
is outside this replay check. No production format or migration approved.

**Local checks.** Stable cargo fmt, strict all-target Clippy, frozen tests
(115 debug and 115 release), both Thumb library builds, 17 engineering
Python tests, journal frame checks and probe_window.py --emulate passed.
Cases include all byte cuts of both 64-byte recovery fixtures, marker
readback, stale and partial confirmations, complete loss with repeated boot
and configuration, mixed submissions, exhausted IDs and disconnected pairs.
No proof of real flash atomicity, host caching, entropy or end-to-end recovery.

| Retained services, bytes | Production | Debug |
|---|---:|---:|
| Published compact with PMA | 42,376 | 43,984 |
| Local compact with PMA | 43,596 | 45,204 |
| Remaining under 48 KiB | 5,556 | 3,948 |
| Local standard helpers with PMA | 46,660 | 48,268 |
| Local z without compact helpers or PMA copies | 47,536 | 49,144 |
| Lower static SRAM, unchanged | 19,848 | 19,976 |
| Reserved upper storage, unchanged | 8,192 | 8,192 |

The first noncompact debug z link failed its guard. Sharing record::prepare
instead of specializing two additional writers reduced compact prod by
268 bytes and left **8 bytes** in that debug comparison. All 12 tuned links
passed without changing the guard. Ordinary untuned links still correctly
fail at 68,480 / 70,088 bytes. Keep the comparison visible when moving to
the approved 128 KiB envelope. These are sizing probes with retained entry
points and inlined logic, not release binaries. The compact prod submission
root frame increased from 168 to 248 bytes including saved registers,
excluding callees. Full stack and runtime latency remain open. Each profile
ran 9,636 memory and 218 PMA calls in emulation, separate from host receipt
tests. No change to DMA, timers, IRQs, PMA layout or stream reservation.

**Size attribution.** Frozen Thumb cargo tree contains only mountweazle-core.
The published compact production map and nm show floppy_process (3,444 B),
settings validation (2,560 B), vsnprintf (592 B) and crc16tab (512 B).
Probe roots such as mw_measure_layout (2,962 B) include retained service
code. Their size is not automatically removable. No large optional runtime
library identified. Compact helpers already save 3,064 B in each PMA link.
Python, Unicorn, reference PDFs and evidence archives stay off target.
Ignored evidence in `.session/m1-option-a` includes listings, hashes and logs.

**Decision needed.** The tests inject freshness. In the pinned Artery BSP
ff2e35b, utilities/at32f403a_407_gen_random_number_demo/src/random.c seeds
rand from UID with optional RTC. Neither guarantees a new attempt after
complete loss. Recommend testing fresh host OS values via an explicit live
diagnostic CDC exchange using inbox tools for provisioning and exceptional
recovery only. Bind to the selected controller, discard queued input on
disconnect and test stale transcripts. This adds a serial step and relies
on a trusted live operator. A file-only route avoids that step but requires
independently qualified device freshness to reject cached confirmations.
Keep normal submissions file-based. Defer target integration until reviewed.

### Device-generated recovery and restart measurements on `bb7063a`

2026-12-20 UTC. M1 #11, #24–29, EXP-04–08/16/20. MW-DIAG-01/03/05,
MW-MNT-01/02/03/04 feasibility, MW-USB-01/02/03/05, MW-LOG-02,
MW-CFG-01/02, MW-SEC-01. ADR-004/011/018. No acceptance change.

**Published baseline.** The seven files from checkpoint 371 reached
`mountweazle-dev` at `bb7063a35ce06400cc6e730eb32c85beb53ab77c`.
[CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50595903314),
[CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50595898473)
and [mixed linkage](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50595903282)
passed. Both hosted emulator hashes matched checkpoint 371. The following
work is local.

**Owner decision.** Keep explicit confirmation after lost history. For
freshness the owner chose Option B, device generation with ordinary files.
This supersedes the preceding CDC recommendation. Keep independent CDC
diagnostics. Never obtain recovery values from CDC, a staged file, UID
alone or a possibly repeated clock. No production source is qualified.

[Device recovery](../../mountweazle/crates/core/src/device_recovery.rs)
consumes a device pair once per attempt, including failures. Display only
the challenge in a protected snapshot. The experimental CONFIRM.TXT carries
the exact displayed ASCII response without a terminator. At an explicit
submission boundary, reconstruct the committed overlay in idle workspace,
require a newer staging generation and validate the frozen directory before
comparing. Commit the two receipts through the existing readback protocol.
Recheck history before unlocking. An unavailable source leaves maintenance
suspended and diagnostic reads intact. Tests alone inject pairs. Sentinel
checks cannot detect reuse across total loss. An integration owner must
drop attempts on reset, regeneration or state change, serialize receipt
access and exclude outstanding I/O before workspace reuse. The file adapter
has no live USB or flash binding. In particular it cannot infer user intent
from a directory write or a restore. Test editor line endings, explicit
submission and snapshot refresh on Windows before adopting a wire format.

**Candidate source and conflict.** In the [pinned Artery BSP](engineering/reference-manifest.json)
ff2e35b, project/at_start_f403a/examples/rtc/lick_calibration/src/main.c
routes the internal LICK oscillator to TMR5 channel 4. This demonstrates
a measurement path on the vendor example board. It supplies no estimate
of usable randomness. The random-number demo uses UID and optional RTC.
On our target [main](../../src/main.c) calls [time_init](../../src/time.c)
before floppy and USB setup. [timers_init](../../src/timer.c) owns TIM5
and IRQ50 for one-shot deadline callbacks. Do not reprogram that timer in
live operation. Do not copy the demo's RTC, remap or wait loops into startup.

**Next bench gate, separate authorization required.** First establish a
safe access and recovery method for the exact board. Prefer a disposable
SRAM-only experiment if debug access is confirmed. Verify silicon revision,
clock tree, timer ownership and remap restoration before code execution.
Use an isolated pre-scheduler measurement, no drive activity. Compare cold
restarts, warm resets, clock and supply conditions with debugger attached
and detached where possible. Record raw edge counts, independent deadline
ticks, missed edges, reset cause, capture build and conditions per run.
Reject overcapture, unavailable clocks and ownership conflicts. Preserve
failures separately. Bound startup time and restore peripheral state before
handoff. No target collector, startup hook, generator or flash operation
is authorized by this procedure.

[Acquisition model](../../mountweazle/probes/device-recovery/capture.rs)
accepts polled observations only. One row is 1,025 raw little-endian u16
counter values from a single restart. Keep conditions separate. Concatenate
2–4,096 complete rows per file for the [offline screen](engineering/screen_restarts.py).
It reports a digest, range and invariant columns. Exit 2 indicates invalid
input, 1 flags zero intervals, short periods or repeated starts, and 0
means only that those checks did not fire. A deterministic ramp evades
them in the negative control. The format limits are engineering choices.
Do not infer entropy from jitter, screen output or hashing. Require a
reviewed noise model, restart and environmental evidence, startup and
continuous health checks, conditioning, exhaustion handling and a bounded
freshness budget before enabling a provider. See [NIST SP 800-90B](https://csrc.nist.gov/pubs/sp/800/90/b/final)
for evaluation guidance. No conformance claim. If pre-scheduler sampling
is viable, investigate a device-local source seeded once at boot for
successive attempts without taking the timer back from the scheduler.

**Local verification.** Repeat the core and emulation commands in
[M1 flash headroom](engineering/M1_FLASH_HEADROOM.md). Run these additional
checks from the repository root with the existing tools.

```sh
export RUSTUP_TOOLCHAIN=stable
f=mountweazle/probes/device-recovery/capture.rs
out=$(mktemp -d)
rustc --edition=2024 -Dwarnings --test "$f" -o "$out/tests" && "$out/tests"
rustc --edition=2024 --target thumbv7em-none-eabi --crate-type=lib --emit=obj -Copt-level=s -Cpanic=abort -Dwarnings "$f" -o "$out/capture.o"
arm-none-eabi-size "$out/capture.o"
python3 -B docs/mountweazle/engineering/reference_cache.py
.venv/bin/python -B -m unittest discover -s docs/mountweazle/engineering -p 'test_*py'
# Only with previously authorized local captures
# python3 -B docs/mountweazle/engineering/screen_restarts.py "$capture"
```

119 Rust tests per profile, strict Clippy, formatting, both Thumb builds,
21 Python tests, 29 reference pins, three capture tests, 14 tuned links
and both helper emulations passed. All six FAT/root/data orders went
through synthetic three-LUN BOT with successful and interrupted last writes.
Only complete confirmations yielded plans. Reset with a fresh attempt
rejected the old overlay. All 4,096 incomplete byte prefixes across two
2 KiB receipt pages remained suspended. Settings generation 17 and the
critical fault report survived both page writes. These are RAM models.

| Compact PMA probe, bytes | Production | Debug |
|---|---:|---:|
| Existing roots | 43,596 | 45,204 |
| Additional recovery path retained | 44,632 | 46,240 |
| Remaining under 48 KiB | 4,520 | 2,912 |
| Lower static SRAM including attempt | 19,904 | 20,032 |
| Upper reservation | 8,192 | 8,192 |

The attempt is 52 bytes, 56 with alignment. The link assumes exclusive
reuse of idle FAT workspace. A concurrent second workspace is unbudgeted.
The standalone capture object is 178 bytes of text plus a caller-supplied
2,050-byte row and control state, excluded from the service images.
No new runtime timer, DMA, IRQ or PMA reservation. Noncompact debug z has
eight bytes spare. Untuned links were rejected at 68,472 / 70,080 bytes.
The original compact roots retained their sizes but local hashes changed.
Emulation covered 9,636 memory and 218 PMA calls per image before the
additional sizing link. See ignored `.session/m1-option-b` for logs and hashes.

**Remaining gates.** #24/25 require actual USB traces and composite timing.
#26 requires device freshness and Windows cache/refresh evidence. #27/28
require measured erase latency, interruption, workload and endurance data.
No earlier production configuration schema is available for migration tests.
#29 needs the TEAC comparison and authorized native Windows binding.
[PID request 1457](https://github.com/pidcodes/pidcodes.github.com/pull/1457)
was open at review. Keep the native identity unassigned. No M1 gate closed.

### M1 host quality on development base `92519b0` · 2026-12-20

[Verification #11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11)
and [repeatable commands](engineering/QUALITY_RELEASE.md#host-quality-checks).
Local working tree only. MW-ENG-02/03/04/06/07, MW-TST-01 and ADR-019.

- Six fixtures passed strict GCC and Clang, static analysis with documented
  memory primitive exceptions, ASan/UBSan and Memcheck. Four passed MSan.
  The NDEBUG negative control aborted on the intended failing expression.
- Rust 1.100.1 passed format, Clippy, Thumb build, 120 tests per host
  profile and three standalone capture tests. Rust ASan passed 120 tests.
  Miri passed five unit and four phase tests. LLVM line coverage was
  2,735/2,809 in core and 619/624 across C fixtures and exercised code.
- Optimized Memcheck reported 3,612 conditional uses of uninitialized
  values in the flash split fixture. Passing each region directly eliminated
  the report across the same 3,249 layouts. All 20 binaries passed. Each
  had the same possible 64-byte thread allocation as an empty Rust test.
- Seed 389 passed one million cases each for settings interruption and
  corruption, PMA fuzzing and settings parsing/recovery fuzzing. Kani
  0.68.0 reported 0 of 323 checks failed for the bounded BOT harness.
  Kani emitted its injected register_tool feature warning and flagged
  caller_location and a foreign function as unsupported. The proof
  completed with no reachable unsupported operation reported.
- Arm GCC 14.2.1 reproduced all 14 link measurements and both compact
  emulated image hashes from the base. Each passed 9,636 memory and 218
  PMA calls. Recovery links used 44,632/46,240 B flash, 19,904/20,032 B
  lower SRAM and 8,192 B upper storage. The tightest debug comparison
  retained 8 B spare. No target budget increased.
- Hosted Linux and Windows gates await publication. No physical testing,
  timing qualification, release acceptance or M1 closure.

### M1 hosted quality and build dependency review · 2026-12-20

MW-ENG-04, MW-SEC-01, MW-TST-01, ADR-019 · [Verification #11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11).

The 27-file publication `83b0854` surfaced two MSVC C4389 warnings in the
USB bulk fixture. Commit `4f00684` made both endpoint masks unsigned and
retained /W4 /WX. All seven push, PR and dispatch runs passed at that SHA.
The [manual run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50644581123)
passed Windows (three C fixtures and 120 Rust tests), Linux and extended
checks. Both quality ZIPs matched the API SHA-256 digests and passed CRC
checks. The [ARM run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50644581550)
matched 14 local measurements and both emulated image hashes.

The OSV version query covered both local Python environments and three
resolved Actions. Pip 25.1.1 in the ignored emulator environment accounted
for twelve advisory records mapping to six unique CVEs (2025-8869,
2026-1703, 2026-3219, 2026-6357, 2026-8643 and 2026-13346). Updating
only that installer to 26.3.1 left zero matches among 26 distinct
package/version pairs. Pip check and offline emulation passed. Both Cargo
lockfiles contain only first-party packages. Dependabot alerts were disabled.
This snapshot excludes OS packages, compiler internals, bundled dependencies
inside actions and physical behavior. It establishes no security acceptance.

Separate local hardening pins actions and Python inputs, disables checkout
credential persistence, limits ordinary CI to read access and uses the
runner's tag environment variable. ShellCheck, actionlint, fresh firmware
and emulator venv installations and isolated production/debug distribution
builds passed. Hosted confirmation of those changes is pending. No release
was invoked. M1 remains open.

### M1 parameter naming review on `17c2e4c` · 2026-12-20

MW-ENG-02/04/07, MW-TST-01, ADR-019. Local working tree.
The journal scheduler, flash service, writer and queue now distinguish
page counts, event capacity and page bytes at their declarations. The
[review rules](engineering/CODING_STANDARD.md#parameter-and-variable-names)
and [host checks](engineering/QUALITY_RELEASE.md#host-quality-checks)
cover future changes. In isolated negative tests Clippy rejected a
single-letter argument. The supplemental check flagged all four const
parameters on each original JournalPools declaration.

Rust debug, release and ASan passed 120 tests each. The capture fixture
passed three tests, Miri passed nine and the engineering and offline
updater suites passed 21 and seven respectively. Strict C builds,
ASan/UBSan, C and Rust Memcheck and one million inputs per PMA and
settings fuzzer passed. All 14 ARM link measurements and both emulated
image hashes matched the published baseline. No physical or hosted
qualification is implied.

## M1 · Controller Security Assurance · 2026-12-20

[Review procedure](engineering/CONTROLLER_SECURITY.md) and
[M1 verification checklist](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11#issuecomment-7890131082)
track MW-SEC-01 under ADR-018/019. T-SEC-01 remains open.

[PR 50](https://github.com/Jaegermeiste/mountweazle-firmware/pull/50)
introduced the active quality workflow on master at 15:50 UTC after the
daily slot. Zero scheduled events were expected at review time. The first
eligible slot is 2026-12-21 04:17 UTC. Confirm delivery using the
[nightly check](engineering/QUALITY_RELEASE.md#nightly-delivery).
[Manual run 50648937524](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50648937524)
passed Linux, Windows and extended jobs on master
`db90ab438b9ab1e1651607f48a48322b60f5d697`. This covers host checks only.

## M1 · SSDF and private intake · 2026-12-20

At 9c7657b the [Level 1 review](engineering/SECURITY_BASELINE.md) recorded
7 observed, 7 partial, 3 unknown, 1 gap and 6 deferred controls.
GitHub confirmed private reporting enabled on the fork. No report was
submitted. Verify [policy](../../SECURITY.md) visibility after default-branch
publication. See [implementation](https://github.com/Jaegermeiste/mountweazle-firmware/issues/24#issuecomment-7890458773)
and [review](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11#issuecomment-7890459494).

The [lessons register](engineering/security-lessons.csv) starts with
three partial analogies and one planned media check. Host checks at the
same source revision passed using the following commands in a fresh
temporary directory assigned to `out` (absolute path).

```bash
cc -std=c11 -Wall -Wextra -Werror mountweazle/probes/usb-pma/test_layout.c -o "$out/pma"
"$out/pma"
(cd mountweazle/crates/core && cargo +stable test --frozen --target-dir "$out/target" --test bulk_io --test journal_pools)
```

PMA layouts A–G and 11 Rust tests passed. Installed stable matched the
1.100.1 pin. Hardware behavior and T-SEC-01 remain open. [SBOM planning](https://github.com/Jaegermeiste/mountweazle-firmware/issues/45#issuecomment-7890460305)
and [independent release review](https://github.com/Jaegermeiste/mountweazle-firmware/issues/16#issuecomment-7890460875)
remain pending.

## M1 · Managed security baseline · 2026-12-20

[Initial run 50658609517](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50658609517)
completed on master `7382724475f3b51ac31e511f64c32839d57cd15b`.
GitHub-managed default suite, standard runners, remote threat model,
weekly schedule configured. CodeQL 2.27.7 uploaded four analyses without
reported upload errors or warnings. Analysis IDs were Actions 2447827249,
C/C++ 2447827587, Python 2447827464 and Rust 2447830879.
The pre-enablement development tip 662033c had the same tree and no
matching uploads. Confirm the next protected development push, PR and
weekly delivery independently. [M1 gate](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11#issuecomment-7891512572)
and T-SEC-01 stay open. See [decision and procedure](engineering/MANAGED_SECURITY.md).

Standard Dependabot alerts were API-confirmed. The owner confirmed enabling
the separate malware setting in GitHub. No notification test was performed.
The exported graph listed only unicorn 2.1.4 among seven pinned Python
inputs. Review pip, packaging, setuptools, wheel, crcmod and intelhex
separately until inventory coverage is demonstrated. Reconcile against
`.github/ci/*.txt` and the emulator requirements on each change.
This engineering-only update has no user-facing behavior change.

## M1 · Diagnostic saves and bench readiness · 2026-12-20

Development base `67436f6`, [M1 verification #11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11).
[Evidence, reproduction and hardware gates](engineering/M1_BENCH_READINESS.md)
cover #24–29 and #52. All 48 simulated save cases passed with CDC traffic
pending. Compact validation links leave 2,372 / 764 flash bytes. The private
capture and stock backup checks passed synthetic fixtures only. Keep native
USB unassigned pending [PID review](https://github.com/pidcodes/pidcodes.github.com/pull/1457).
No change to physical validation, user support or milestone acceptance.

## M1 · Direct identity observations · 2026-12-20

Published `d213412` passed all five push workflows, plus [Windows diagnostic
volume and ARM](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50673105426)
and [extended quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50673102880).
All four managed CodeQL language uploads were confirmed for this revision.

[Local follow-up for #29](engineering/M1_DIRECT_IDENTITY.md) replaces the
active FD-05PU dependency with direct observations. All 15 simulated layouts
passed twice. Actual Windows 11 classification, letter and format evidence
remain open. Keep native USB unassigned. No guide instructions changed.

## M1 · T-USB-02 amendment 1 · 2026-12-20

The owner approved [direct Windows 11 observations](engineering/M1_DIRECT_IDENTITY.md)
for MW-USB-02. Reference-drive comparison is optional. This supersedes earlier
TEAC dependencies in the ledger. The [synthetic tests](https://github.com/Jaegermeiste/mountweazle-firmware/commit/90e82f148bfdd1903374addb4856f4afa15b103a)
exercise the host model. Actual Windows binding, hardware IDs, stable device
and LUN identity, A:/B: behavior and format support remain unverified.
[#29](https://github.com/Jaegermeiste/mountweazle-firmware/issues/29) and
[#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11) remain open.

## M1 · Configuration rejection reports and interrupted replacement · 2026-12-20

Local changes on `259f7284523a986eaee78b97453faff3cca90e4d`.
[#26](https://github.com/Jaegermeiste/mountweazle-firmware/issues/26),
[#28](https://github.com/Jaegermeiste/mountweazle-firmware/issues/28) and
[#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11).
MW-DIAG-01/03/05, MW-CFG-01/02, MW-SEC-01 and MW-TST-01.
ADR-011/012/019. All evidence below is local and synthetic.

The [FAT report producer](../../mountweazle/crates/core/src/diagnostic_fat.rs)
now accepts the result of validating a committed snapshot. It sets
`REPORTS/CONFIG.ERR` to a fixed English rejection reason or clears the
file on validation success. No candidate text enters the report. Empty
can also mean no observation. It never confirms activation. The existing
`SNAPSHOT.BIN` identifies the report mount. It does not prove the identity
of the staged files. Keep the generation check and explicit apply decision.

- [BOT test](../../mountweazle/crates/core/tests/synthetic_scsi.rs) ran all
  24 sector orders complete and interrupted. Each interrupted save reported
  a stale or missing revision. Each complete set failed a second check with
  stricter simulated drive limits. The read-only report rejected writes with
  DATA PROTECT and survived BOT reset. Revalidation under the original limits
  cleared the next snapshot, including the old sector contents. The previous
  view and active settings remained unchanged.
- [Settings test](../../mountweazle/crates/core/tests/diagnostic_fat.rs)
  used a separate explicit replacement from a valid two-profile snapshot.
  The initial schema-only prior fixture correctly failed for a missing drive.
  With a valid prior profile, both active-slot orders passed all 2,049 byte
  prefixes per order. All 4,096 incomplete images recovered generation 17.
  Both complete images recovered the exact candidate at generation 18.
  Stale replacement and replay were rejected. Export, readback and
  same-controller import matched. Byte prefixes model interruption logically.
  Actual flash timing, erase failures and power cuts remain open.

Using the [bench commands](engineering/M1_BENCH_READINESS.md#reproduce-offline)
and [quality checks](engineering/QUALITY_RELEASE.md#host-quality-checks),
124 Rust tests passed per debug and release profile plus three capture tests.
Formatting, Clippy, ASan (installed nightly), Valgrind and coverage passed.
Core line coverage 97.41%, region coverage 95.24%. The separate Thumb emulator
exercised 9,636 memory and 218 PMA calls per profile before the extra sizing
link. It does not execute the new reporting path. Logs are in ignored
`.session/m1-config-errors/`.

| Compact validation link, bytes | Production | Debug |
|---|---:|---:|
| Previous validation and statistics | 46,780 | 48,388 |
| First reporting trial | 47,536 | 49,144 |
| Shorter messages and caller-owned reports | 47,396 | 49,004 |
| Remaining under 49,152 | 1,756 | 148 |
| Lower static SRAM | 20,416 | 20,544 |

The final probe grew 616 flash bytes per profile with unchanged measured
static SRAM, upper reservation (8,192 bytes) and PMA budget. It assumes an
existing report table. The debug margin is narrow. Measure each additional
root separately and retain the guard. These are sizing links only.

Codex preventive review covered usb-lifetime, usb-packet-capacity,
journal-capacity and media-authority. Report bytes are immutable, bounded
and independent of file contents. No new flash operation, drive permission,
dependency or activation path. The simulated mount lacks Windows cache
evidence and target integration. #52 has no supported user behavior change.
No requirement or milestone disposition changed.

## M1 · Windows diagnostic volume contents · 2026-12-20

Published `a8e0c0801fcd94be0a071fbc1c160555ceaa15a9` passed all seven
hosted runs, including [Windows volume and ARM](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50677507314)
and [extended quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50677509678).
All four CodeQL language uploads matched this commit. The published Windows
fixture read STATUS.TXT only.

Local follow-up for [#26](https://github.com/Jaegermeiste/mountweazle-firmware/issues/26),
[#28](https://github.com/Jaegermeiste/mountweazle-firmware/issues/28) and
[#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11).
MW-DIAG-01/02/03/05, MW-CFG-01/02, MW-SEC-01, EXP-06/07, ADR-011/012/019.

The [host generator](../../mountweazle/crates/core/examples/diagnostic_partition.rs)
now stages CONFIG.INI and BENCH.INI in a RAM FAT volume, checks both phases
of the checkpoint, validates from the committed bank and restores the files
into the report volume. ACTIVE.INI has a complete prior profile at 3 ms.
The synthetic limit is 2–8 ms. A valid 4 ms candidate leaves CONFIG.ERR empty.
A rejected 9 ms candidate produces “Outside drive limits.” Both keep the active
profile unchanged. These timings are test data only.

Reproduce the four regular-file images from the repository root without mounting.

```bash
out=$(mktemp -d)
for scenario in valid rejected; do
    python3 -B mountweazle/probes/diagnostic-volume/image.py "$out/$scenario-letterless" --scenario "$scenario"
    python3 -B mountweazle/probes/diagnostic-volume/image.py "$out/$scenario-auto" --scenario "$scenario" --auto-letter
done
```

Both GPT policies passed header, table, partition, sgdisk and blkid checks.
A separate local FAT12 reader checked file clusters and padding and extracted
six files per image. [File-only PowerShell checks](../../mountweazle/probes/diagnostic-volume/check_files.ps1)
compared status, active settings, candidate, profile, rejection text and binary
snapshot ID byte for byte. Windows PowerShell 5.1 and PowerShell 7.6.11 each
passed four cases and rejected four swapped scenarios plus altered active
settings, stale error text and damaged snapshot metadata. RemoteSigned blocked
the direct WSL path. A hash-verified temporary Windows copy ran under unchanged
policy. Local logs, helper scripts and per-run hashes are in ignored
`.session/m1-volume-check/`. Image GUIDs vary by design.

Rust debug and release passed 124 tests each plus three capture tests.
Clippy, formatting, 41 engineering tests and actionlint passed. Codex reviewed
media-authority and journal-capacity. Only generated files and synthetic data
were exercised. No target code or resource change. #52 has no new user-facing
procedure. The expanded hosted read-only VHD matrix awaits publication.
Windows 11 USB binding, editor caching, live activation and on-board persistence
remain open. No physical device access or milestone disposition change.

## M1 · Windows validation and journal load · 2026-12-20

Published `9d54c49f7739f91c339ae8d3c3c472a689318d4b` passed all seven hosted
runs, including [Windows diagnostic volumes and ARM](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50679097121)
and [extended quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50679099245).
The Windows log confirmed both valid and rejected saves under both GPT
policies. These were read-only synthetic VHDs. Physical USB binding, Windows
editor behavior and target persistence remain open. All four CodeQL language
uploads matched the published SHA.

Local follow-up on that commit for [#27](https://github.com/Jaegermeiste/mountweazle-firmware/issues/27)
and [#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11).
MW-LOG-02, T-LOG-02, MW-DIAG-05, MW-SEC-01, ADR-015/019, EXP-16.
The [host replay](../../mountweazle/crates/core/tests/journal_pools.rs)
uses two critical and four routine pages in RAM. Enqueue one routine BOT
reset per tick for 128 ticks and one controller fault every 16 ticks starting
at zero. Add eight more faults on tick 64. Poll once per tick, including
after arrivals stop. Each operation completes after the stated delay.
Launches are allowed only at multiples of the window period.

Each cell below shows **critical drops out of 16 / routine drops out of 128**.
Depth is per queue. The shared queue implementation reserves one slot from
routine arrivals. The time units are synthetic scheduler ticks.

| Depth | ARM pool bytes | Delay 1, period 1 | Delay 3, period 1 | Delay 3, period 5 |
|---:|---:|---:|---:|---:|
| 8 | 4,648 | 1 / 55 | 1 / 86 | 2 / 107 |
| 9 | 4,696 | 0 / 47 | 0 / 80 | 1 / 104 |
| 10 | 4,744 | 0 / 40 | 0 / 75 | 0 / 101 |
| 16 | 5,032 | 0 / 8 | 0 / 53 | 0 / 87 |

Every accepted event matched the committed page in order before rotation.
A separate host queue checked pending records after each poll. Marker
readback, generation, all STATS.TXT fields and per-page erase balance passed.
Maximum admitted fault waits were 9, 19 and 21 ticks respectively. Each run
launched six critical erases. Routine erases totaled 13, 2 and 0 respectively.
Lower erase counts coincided with greater losses. These results cannot
establish endurance or predict field traffic.

Depth 10 is the smallest tested option retaining all synthetic faults at
96 additional SRAM bytes. Include it in later bench comparisons. Keep depth
8 in the sizing link until measured arrivals, safe windows, latency and stack
headroom support a selection. The extra size symbols were absent from the
linked images. Compact validation links remain 47,396 / 49,004 flash bytes
with 1,756 / 148 bytes spare and 20,416 / 20,544 lower static SRAM bytes.
No firmware allocation or retention policy changed.

Run from the repository root with the [bench environment](engineering/M1_BENCH_READINESS.md#reproduce-offline).

```sh
(cd mountweazle/crates/core && cargo test --frozen --test journal_pools journal_load -- --nocapture)
PATH="$PWD/.venv/bin:$PATH" "$EMULATOR_PYTHON" -Bu mountweazle/probes/journal-sram/probe_window.py --emulate
```

Local checks passed 125 Rust tests per debug and release profile plus three
capture tests, formatting, Clippy, ASan, Valgrind and Thumb emulation.
Core coverage was 97.41% lines and 95.24% regions. Codex reviewed
journal-capacity and media-authority. Load generation and independent
accounting are host-only. No new controller interface or user procedure.
See ignored `.session/m1-journal-load/` for logs. Hosted checks on this
follow-up and physical verification remain pending.

## M1 · Diagnostic recovery and assertion checks · 2026-12-20

Published `a0e8f5d46b2ff8f7ebcbd835b24e41fbe7e73dbe` passed CI, guide review,
stock and mixed linkage, Linux and Windows host quality, four CodeQL analyses
and the [manual ARM and Windows run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50683660509).
The hosted log showed four valid/rejected GPT cases. Extended quality runs
50683662802 and 50684386323 were queued at last check. No extended hosted
result claimed here.

Local work for [#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11#issuecomment-7895272507),
#26–28 and #52 covers MW-DIAG-03/04/05, MW-LOG-02, MW-CFG-01/02,
MW-TST-01 and MW-SEC-01 under ADR-015/019. The [generator](../../mountweazle/crates/core/examples/diagnostic_partition.rs)
now exports one simulated boot's critical journal page and both pools'
statistics. Nine routine resets fill seven usable slots and drop two. A
subsequent controller fault commits independently. The critical event has
ID 3, boot 1 and sequence 10. No target allocation or event format changed.

Exercise valid and rejected settings, an unlinked profile cluster under a
valid seal and an incomplete marker with no fallback bank.
A saved STATUS draft has no SUBMIT.BIN. Intact mounts preserve the draft.
No fixture executes commands or returns a result. Both recovery
cases must rebuild empty CONFIG.INI and COMMAND.INI, remove BENCH.INI,
distinguish the recovery reason and preserve ACTIVE.INI and both journal
reports. The fixture checks the cold mount outcome before emitting bytes.
These recovery strings belong to the fixture only.

Run the [link workflow](../../.github/workflows/m0-link.yml) by dispatch after
publication for Windows mounts. For offline generation use
`python3 mountweazle/probes/diagnostic-volume/image.py NEW_DIR --scenario CASE`
for valid, rejected, broken-chain and lost-seal, each with and without
`--auto-letter`. Eight VHD payloads matched their raw files and reproduced
byte-for-byte with the original GUIDs. Independent FAT extraction and the
[file checker](../../mountweazle/probes/diagnostic-volume/check_files.ps1)
passed in PowerShell 5.1 and 7.6.11. Negative controls rejected incorrect
scenarios, stale errors, profiles, changed active data, altered snapshot
metadata, missing drafts, spurious results, hidden drops and a truncated log. No local disk was mounted.

Stock AT32F4 main.o disassembly showed two stack-check traps in debug and
none in production. The sentinel initialization remains. Optimized Thumb
code for a runtime Rust assertion retained the panic branch and omitted
the debug assertion check. See the [coding standard](engineering/CODING_STANDARD.md#warning-and-regression-review).
The new Python regression runs the image, link, sizing, emulation and
erase-envelope probes with `-O` and requires early refusal.

Local [quality checks](engineering/QUALITY_RELEASE.md#host-quality-checks)
passed 125 Rust tests in each profile plus three capture tests, Clippy,
formatting, 43 Python tests, actionlint, C memory checks, Valgrind, Rust
ASan, nine Miri tests, one Kani BOT harness and one million Rust stress
cases with seed 56. Miri used the isolated 2026-12-09 sysroot after the
default nightly lacked the component. Core line/region coverage remained
97.41% / 95.24%. Thumb emulation passed. Compact validation flash stayed
47,396 / 49,004 bytes, leaving 1,756 / 148. Lower static SRAM remained
20,416 / 20,544 bytes plus 8,192 upper bytes. These are sizing links.

Codex reviewed journal-capacity and media-authority. Only synthetic
staging and journal data are used. No device access or release changes.
Local evidence is in ignored `.session/m1-report-check/`. Hosted checks
for this follow-up, Windows caching, live USB, actual backup, recovery,
journal timing, endurance and physical persistence remain open.

## M1 · Hosted timing and fatal Rust diagnostics · 2026-12-20

Published `d4c32f0dff419e73171da12ab436954de9a0bcfb` passed all seven
runs. [Windows and ARM](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50689352346)
confirmed all eight synthetic mounts. Four CodeQL uploads matched the SHA.
These checks cover the diagnostic recovery commit. The panic prototype
below still awaits publication and hosted verification.

Manual host quality results from the Actions run and jobs APIs, UTC.

| Run | Created | Jobs created | First start | Conclusion |
|---|---|---|---|---|
| [Earlier](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50679099245) | 20:58:46 | 20:58:47 | 20:58:49 | Passed |
| [Delayed](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50683662802) | 21:41:21 | 22:16:02 | 22:16:04 | Passed |
| [Retry](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50684386323) | 21:48:06 | 22:22:38 | 22:22:40 | Passed |
| [Current](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50689355036) | 22:35:16 | 22:35:17 | 22:35:19 | Passed |

The two delays preceded creation of all three jobs. Neither showed pending
deployment approvals. No concurrency group in quality.yml. The API cannot
establish GitHub's internal cause. The retry duplicated work. Retain the
schedule and job timeouts. See [queue triage](engineering/QUALITY_RELEASE.md#nightly-delivery).

### First fatal record

Local [#27 evidence](https://github.com/Jaegermeiste/mountweazle-firmware/issues/27#issuecomment-7896030266)
also covers #26 and #11. MW-DIAG-05, MW-LOG-02, MW-SEC-01, MW-TST-01,
ADR-015/019. MW-LOG-03/04 and MW-REL-01 remain later gates.
The [opt-in probe](../../mountweazle/probes/diagnostic-volume/crash.rs)
claims a single volatile slot before writing. A release/acquire ready flag
keeps partial messages invisible. Interrupted capture can lose the message.
The panic path accepts no host fields, does no allocation or flash I/O and
never tries to recover the interrupted operation. It omits panic arguments,
directory prefixes and operand values. Long labels are clipped and marked.
Use the exact source revision with the basename and coordinates. The
named assertion supplies its function label explicitly.

The emulator exercised a successful predicate, a named assertion, an ordinary
assertion and a second failure against an occupied slot. Boot 7 and 42 seconds
were synthetic inputs. Time means last published uptime, with unknown fields
shown as `?`. The test stops at the terminal loop. An emulator-only readback
retrieves the log after stopping. A separate host test presents a captured
record through a protected CRASH.TXT snapshot. A halted controller cannot
serve that file. No reset survival, live clock or hardware safety claim.

| AT32F4 sizing link | Flash prod / debug | Lower static SRAM prod / debug |
|---|---:|---:|
| Stock envelope validation | 47,396 / 49,004 | 20,416 / 20,544 |
| 128 KiB comparison with panic probe | 52,860 / 54,468 | 20,624 / 20,752 |

Both retain 8,192 upper bytes. The increment includes panic locations,
deliberate test entry points and the reader. A first shared-core trial
disturbed the tight debug size comparison and tripped the stock guard.
Keeping the module in the separate probe restored the original links.
Only the disposable comparison uses 128 KiB. No deployment or updater change.

Run the [host gates](engineering/QUALITY_RELEASE.md#extended-checks) and
`probe_window.py --emulate` as above. Local formatting, Clippy, ShellCheck,
131 Rust tests in each profile, three capture tests, Valgrind, ASan,
15 Miri tests, six crash tests with ThreadSanitizer and both optimized Thumb
variants passed. Core coverage remained 97.41% lines and 95.24% regions.
The coverage filter excludes the test harness. See ignored
`.session/m1-crash/` for logs and the candidate patch.
Codex reviewed journal-capacity and media-authority. No dependency change.

Before deployment, verify independent safe outputs, stack and flash-busy
behavior. Keep the deliberate failures out of firmware. Review a retained
RAM region with validity and integrity checks, then test watchdog and reset
retention. Only after validation should normal startup archive a recovered
record once to the critical journal. Cold power loss can still erase RAM.

### M1 retained panic and logging review on 2d08948

The [published panic prototype](https://github.com/Jaegermeiste/mountweazle-firmware/commit/2d089489624eab92b2c9dbf1f8de1d7f42a9fd29)
passed seven hosted runs, including [Windows and ARM](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50692369137)
and [extended quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50692371144).
See [retained logging](engineering/M1_RETAINED_LOGGING.md) for subsequent
local #27 work, MW-LOG-01/02 rates, #26 snapshots, #24–25 transport
boundaries and #28 validation. M1 remains open.

Local checks passed with 138 Rust tests per profile, three capture tests,
22 Miri and six ThreadSanitizer cases, ASan, Valgrind, Clippy, formatting,
43 engineering checks, seed 58 stress, both Thumb profiles and eight
byte-identical synthetic images. ASan was rerun on disk after temporary
memory storage filled during linking. Core coverage was 96.85% lines
and 94.80% regions. Logs and patch live under .session/m1-retained/.
Two debug sizing cases failed the stock guard and fit the growth window.
Resolve readback stack margin before target integration. No hardware,
real flash durability, live log streaming or release qualification claimed.

### M1 diagnostic console and recovery stack on d9d4d98

The 22-file retained logging commit passed seven hosted checks including
[Windows and ARM](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50695405678)
and [extended quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50694954637).
The [follow-up](engineering/M1_RETAINED_LOGGING.md) covers #27 and #24–26
software evidence. Emulated readback dropped from 876 to 100 stack bytes.
Native CDC supports optional case-insensitive FOLLOW levels in the Rust
model. Legacy remains separate. M1 stays open pending target integration.

Local checks passed with 143 Rust tests per profile, three capture tests,
23 Miri and six ThreadSanitizer cases, ASan, Valgrind, Clippy, formatting,
43 engineering tests, seed 59 stress and both Thumb profiles. Core line
coverage was 96.88% and region coverage 94.81%. See .session/m1-console/
for local logs. No flash or physical media operations.

### M1 foreground CDC adapter on 3fba42e · 2026-12-21 UTC

The published 17-file console commit passed six hosted runs including
[extended quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50697098933).
The [manual Windows/ARM retry](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50697774365)
passed on that SHA after the first dispatch 50697101334 remained queued
with zero jobs and no pending approval for over seven minutes.

[Foreground evidence](engineering/M1_RETAINED_LOGGING.md#foreground-usb-integration-on-3fba42e)
covers #25 and #27, MW-USB-03 and MW-LOG-01/02. Local checks passed with
150 Rust tests per profile, three capture checks, 27 Miri and nine TSan
cases, ASan, C UBSan and MemorySanitizer fixtures, C/Rust and mixed
Valgrind, strict compiler and static checks, 43 engineering tests, one
million synthetic cases at seed 60 and both Thumb profiles. Rust coverage
was 97.73% lines and 95.71% regions. Local logs under .session/m1-foreground/.
M1 remains open. No physical hardware, flash or media evidence claimed.

### M1 interrupt and coverage checks · 2026-12-21 UTC

Published the 19-file foreground adapter as `2f5658f`. All seven Actions
runs passed. Separate managed analysis verification remains open.
The [local M1 follow-up](engineering/M1_IRQ_COVERAGE.md) adds reset and
completion simulations, synthetic volume reconstruction and core regression
checks. Host results reached 99.41% lines and 90.80% measured branch outcomes.
M1 remains open pending hardware and Windows evidence. No device operations.

### M1 terminal sessions and identity comparisons · 2026-12-21 UTC

Development base `059270c` passed seven hosted workflows and all four
managed analyses. [PID request 1457](https://github.com/pidcodes/pidcodes.github.com/pull/1457)
still requires maintainer review. Both checks succeeded and the default
registry tree had no 4D57 entry. Keep the native USB identity unassigned.

Local work for #25/#27 corrected queued replies across terminal close and
exercised [stopped receive ownership](engineering/M1_IRQ_COVERAGE.md#terminal-close-and-reopen--2026-12-21).
For #29 the [Windows comparison](engineering/M1_DIRECT_IDENTITY.md#cross-experiment-review--2026-12-21)
checks four experimental pairs together. The host simulations leave real
interrupt timing, DTR behavior, persistence and Windows bindings open.
No change to M1 acceptance or authority for hardware work.

### M1 host-only terminal stop regression on d1f5fa7

Both dev and the synchronized M2 branch passed all seven hosted workflows
each. [Dev CodeQL](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50712052680)
extracted all 68 Rust files without errors. The subsequent local
[stopped-bank regression](engineering/M1_IRQ_COVERAGE.md#stopped-cdc-receive-bank-after-an-odd-packet-count)
covers #25/#27. Real endpoint stop timing and Windows binding remain open.

### M1 offline Windows capture review on 63b451e

Local #29 [capture checks](engineering/M1_DIRECT_IDENTITY.md#capture-timing-and-independent-roles)
preserve seven timestamp digits and flag coincident role observations.
All 52 engineering tests passed on synthetic and existing fixtures.
PID approval, a bench image and direct Windows observations remain open.

### M2 simulation branch only

The owner accepted #11 for private M1. The isolated
[drive model and host evidence](engineering/M2_SIMULATION.md) advance
#30–33 under #4. CI checks dev ancestry on simulation pushes. Integration,
physical validation and milestone acceptance remain pending. M5 is deferred.

### M2 simulation follow-up on 0caae76

Local [connector and write evidence](engineering/M2_SIMULATION.md#connector-order-write-observations-and-health-snapshots)
for #30–33 passed 25 tests. Model-only coverage reached 98.65% lines
and 90.29% branch outcomes. M1 was still the integration prerequisite at that revision.

### M2 bounded motion follow-up on 09b7144

The local [interrupted motion tests](engineering/M2_SIMULATION.md#interrupted-motion-and-bounded-recovery)
exercise #30–33 without physical signals. All 32 simulator tests passed.
M1 still gates integration and physical validation remains open.

### M2 signal continuity on 19efdca

Local [replacement and signal simulations](engineering/M2_SIMULATION.md#replacement-evidence-and-signal-continuity)
for #30–33 passed 36 tests including 512 short connector histories.
M1 #11 still gates integration. No hardware qualification or gate changes.

### M2 health accounting on 0cce26f

Local [health observation tests](engineering/M2_SIMULATION.md#health-observations-across-session-boundaries)
for #33 exercise delayed results and separate session counts from mechanism
totals. All 39 simulator tests passed. M1 #11 and hardware gates remain open.

### M2 controller POST on 4baa53a

Local [controller fault tests](engineering/M2_SIMULATION.md#controller-post-combinations-and-fault-containment)
for #30, #32 and #33 passed 45 native tests, including 390,625 startup
combinations. Three regressions now cover concurrent unit quarantine,
clock fault diagnostics and absent-media INDEX pulses. M1 #11 remains open.

### M2 interrupted mechanism POST on 1137b76

Local [phase interruption tests](engineering/M2_SIMULATION.md#interrupted-mechanism-post)
for #30, #32 and #33 cover 60 scenarios. USB reattachment now retains a
simulated drive fault. All 49 native tests passed. No hardware gate changed.

### M2 drive ownership on 8e65a4d

Local [handoff tests](engineering/M2_SIMULATION.md#drive-ownership-at-post-handoff)
for #30 and #32 cover permission loss before simulated STEP, queued motor
startup and delayed cancellation. All 54 native tests passed. M1 #11 and
physical validation remain open.

### M2 delayed motion on 3b5f350

Local [motion callback tests](engineering/M2_SIMULATION.md#delayed-motion-callbacks-and-cancellation)
for #30 and #32 cover stale timers and cancellation of explicit home and
seek requests. All 60 native tests passed. Hardware qualification and M1
exit remain open.

### M2 motion timer queue on 0f4649b

Local [bounded timer tests](engineering/M2_SIMULATION.md#bounded-motion-timer-delivery)
for #30 and #32 cover full-slot collisions, duplicate events and stale
delivery across reset. All 64 native tests passed. The 32-byte queue is
simulation-only. M1 exit and hardware validation remain open.

### M2 safety polling and evidence boundaries on d312252

[Local simulation results and remaining gates](engineering/M2_SIMULATION.md#safety-polling-and-evidence-boundaries)
cover #30–33. All 78 native tests passed. Regressions include write
authorization gaps, transient TRACK0 loss and false cross-disk attribution.
The simulation also consumes assembled M1 settings and tracks UTC source
anchors. M1 exit, measured mechanism limits and physical validation remain
open. No milestone or requirement was closed.

### M1 offline USB parent review on a9986e4

2026-12-21 · [PID request 1457](https://github.com/pidcodes/pidcodes.github.com/pull/1457)
remained open with both automated checks passing. Leave the Mount USB
identity unassigned. Local [#29 evidence review](engineering/M1_DIRECT_IDENTITY.md#shared-usb-parent-consistency)
now flags missing or conflicting parent observations across roles. All 57
engineering and 28 synthetic SCSI tests passed. No live device observations
were made. Direct Windows evidence and M1 exit remain open.

### M2 physical-order simulation on 7b4078e

2026-12-22 · #30–33. [Connector routing](engineering/M2_SIMULATION.md#connector-routing-during-safety-and-timer-service)
now covers safety checks and delayed motion service. All 80 local tests
passed. M1 integration and EXP-09–11 remain open.

### M2 integrated simulation on 8cdb52b

2026-12-31 UTC · M2 now includes the accepted M1 dev revision f305c77.
All five hosted workflows passed on the merge, including debug and
production ARM replay and four clean CodeQL languages. The subsequent
[shared local results](engineering/M2_SIMULATION.md#integrated-simulated-drive-results)
cover recovered settings (#31), scheduled motion (#30) and write inhibition
(#32). All three remain open under #4. No physical operation took place.

| Work remaining | Estimated progress | Next evidence |
| --- | --- | --- |
| #30 control and routing | 60% | Verify the V4.1 connector map, capture timing and abort traces |
| #31 profiles | 55% | Derive trusted per-mechanism limits and qualify overrides |
| #32 interlocks | 60% | Verify shared-line polarity and output shutdown on the target |

Estimates describe engineering progress. Each hardware gate remains
required. Prepare one controller-only session, then a single mechanism
and finally both mechanisms. Each needs separate authorization. No UAC
is planned. Keep profile and safety checks together in each setup.

### M2 controller-only sampling on 88098ed

The integrated #30–32 package passed all five hosted workflows on
[88098ed](https://github.com/Jaegermeiste/mountweazle-firmware/commit/88098edebcb45d22ddc15cf3ce13d4427cfea527)
with zero results across four CodeQL languages. The subsequent
[local trace harness](engineering/M2_SIMULATION.md#controller-only-sampling-and-timing-harness)
replays V4.1 PC-bus snapshots. #30 shared signal attribution and #32
idle inhibition passed simulation. #31 physical ratings remain open.
No device was connected or operated for this work. Next, review coherent
capture, the time source and an independent idle reference before the
controller-only bench session. Keep the drives disconnected.

### M2 controller-only SRAM acquisition on 5fff637

[5fff637](https://github.com/Jaegermeiste/mountweazle-firmware/commit/5fff6370d330ec4ce734cf0de53a382eaa27d82d)
passed five hosted workflows and all four CodeQL languages with zero
findings. The subsequent [guarded acquisition](engineering/M2_SIMULATION.md#guarded-sram-acquisition)
passed local Thumb emulation, transfer fault tests and Rust replay. #30
and #32 now have an offline idle acquisition path. #31 still needs trusted
mechanism limits. No board access or physical sign-off. The next review
covers the live loader and independent recovery before any powered trial.

### M2 sampler entry and recovery review on a4e8268

The [offline review](engineering/M2_SIMULATION.md#sampler-binding-and-independent-recovery)
for #30–32 reproduced the 919 storage history on a synthetic baseline.
The recovery model passed both reset histories. Physical launch remains
blocked on an isolated transition from reset to the sampler clock with
idle outputs. The maintenance reset state lacks GPIO clocks and live
stock may still own peripherals. No hardware was operated.

### M2 isolated clock transition on ea087c7

All five hosted workflows passed on [ea087c7](https://github.com/Jaegermeiste/mountweazle-firmware/commit/ea087c73df393e81a52110c023398549f8fa80ec).
Four CodeQL uploads reported zero findings. The subsequent local
[reset-clock replay](engineering/M2_SIMULATION.md#reset-clock-replay-results)
for #30–32 produced identical captures in both builds and refused 38
fault cases per build. The next offline step is to bind the reset-entry
image to a verified halt and independent recovery. No hardware was used.

### M2 reset-halt and independent recovery on 017a46e

The [joined packet and ARM rehearsal](engineering/M2_SIMULATION.md#joined-packet-and-arm-results)
for #30–32 preserved the reconstructed 919 bank across cold and warm
simulations. Both returned 256 records only after fresh-session recovery.
The simulation rejected reuse of the launch session as recovery proof.
Packet limits and register readback passed in the synthetic model.
Review host timeout handling and the sampler-specific transfer window
before implementing a live adapter. M1 permissions remain unchanged.
No hardware access or physical timing claim.

### M2 guarded sampler adapter on c8f23c0

The [adapter review and rehearsal](engineering/M2_SIMULATION.md#guarded-sampler-adapter)
for #30–32 exercised the private Windows transport, bounded placement,
a shared stop deadline and separately authorized recovery. All 18
adapter cases passed offline. No M1 transfer permissions changed. No
board was accessed. Physical qualification requires a separate approved
bench context, preflight, halted release and fresh recovery.

### M2 controller-only bench on 843fcf7 plus local corrections

The [separate V4.1 qualification](engineering/M2_SIMULATION.md#controller-only-qualification-follow-up-3032)
for #30–32 identified a reserved clock readback bit and the four
debug input pulls missing from the emulator. Both stops were reproduced
offline and independently recovered. The revised model requires the
observed GPIO configuration and preserves all drive control checks.
The 1,748-byte SRAM sampler passed one warm run. All 256 samples
showed idle controls and all ten full comparisons matched bank 919.
Stock resumed and the debugger closed. No flash writes or physical
drives were involved. Drive-level validation remains open.

The [select-only ARM replay](engineering/M2_SIMULATION.md#select-only-handoff-in-arm-emulation)
for #30–32 produced 63 settled samples per connector with an idle
interval between selections. Both builds rejected all 24 fault cases
and the physical loader refused both images. Asynchronous shutdown
and electrical review remain open before any active bench trial.

The [interrupted selection replay](engineering/M2_SIMULATION.md#interrupted-selection-and-electrical-inhibition)
for #30–32 now exercises terminal NMI and HardFault cleanup plus a
simulated watchdog reset for a stopped core. WRITE ENABLE disconnects
the write-gate sink only. A paused watchdog can leave selection active.
The active fixture remains excluded from the physical loader pending
loader review and independent recovery qualification.

The [watchdog recovery rehearsal](engineering/M2_SIMULATION.md#watchdog-recovery-and-connector-observation)
for #30–32 connects simulated expiry to the compiled stock GPIO helper
and two synthetic debugger sessions. All eight interrupted-position cases
passed three full comparisons against the synthetic 919 bank. The trace
screen rejected a 100 ns reassertion in synthetic data. Physical startup,
sampled release and fault containment still need hardware verification.

The [approved #32 policy](TEST_PLAN.md#m2-read-only-qualification-and-write-safety)
uses visual confirmation of open WRITE ENABLE, firmware timing, SWD and
physically write-protected expendable media. No meter or connector capture
is required. Brief transients remain unverified. Physical write authority
still depends on fault injection and sacrificial-media qualification.

The [guarded controller-only selection trial](engineering/M2_SIMULATION.md#guarded-controller-only-selection-candidate-for-32)
passed on the V4.1 for #32. With the ribbon disconnected, the SRAM
fixture selected PA4 and then PB9. All 256 samples matched, including
32 idle samples between selections. The watchdog returned to stock,
five full reads matched bank 919 and four retained reports agreed.
Attached drives and physical write inhibition remain unqualified.

For #32 and #92, [software NMI during selection](engineering/M2_SIMULATION.md#interrupting-a-selected-line-in-arm-emulation)
passed on both simulated lines, including rejection of incomplete or
contradictory shutdown evidence. The board has only demonstrated normal
selection and release. Clock loss and interrupted selection remain open.

The [independent spindle tests](engineering/M2_SIMULATION.md#independently-timed-spindles)
for #30–33 use separate 300 and 360 RPM clocks. They reproduce startup,
handoff, idle cutoff and missing or inconsistent INDEX signals. For #95,
a contradictory period now invalidates earlier write evidence across
reselection on that drive. These are host simulation results. Active
connector timing and hardware write inhibition remain open.

The [two-drive Classic POST simulation](engineering/M2_SIMULATION.md#two-drive-classic-post-response)
for #30 and #31 now checks both role orders with delayed head response
and independent INDEX signals. A late TRACK 0 response stops that drive
and preserves the peer's motor start delay. Physical drives remain untested.

The [#33 mechanism health simulation](engineering/M2_SIMULATION.md#mechanism-health-during-simulated-reads)
distinguishes historical POST from live speed, times reads using uptime
and correlates failures only across independently confirmed disks.
Canceled work and missing INDEX add no media failures. Synthetic tests
cover both roles, privacy and replacement. Physical calibration, durable
history and user-visible reporting remain open.

The [#33 health checkpoint model](engineering/M2_SIMULATION.md#recovering-mechanism-statistics-after-an-interruption)
preserves mechanism use and completed read statistics across simulated
boots. Tests cover 111 interruptions, 576 single-bit changes, role swaps
and stale saves. An unfinished peer is reported explicitly. The two slots
exist only in the simulator. Physical persistence and reporting remain open.

The [#33 simulated diagnostic reports](engineering/M2_SIMULATION.md#bounded-diagnostic-health-reports)
freeze STATS.TXT and MEDIA.TXT together. All eight identifier policies,
short buffers, read-only FAT12 regeneration and recovered multi-disk
warnings passed locally. Production integration, host refresh behavior
and physical timing remain open.

The [#33 simulated controller report](engineering/M2_SIMULATION.md#controller-measurements-in-the-simulated-mount)
adds measurement sources, units and optional host synchronization time to
STATUS.TXT. All three health files share one snapshot. Missing readings
remain unavailable. Production status composition, real measurements
and physical timing remain open.

The [scheduled floppy commands](engineering/M2_SIMULATION.md#scheduled-floppy-commands)
connect decoded SCSI and UFI requests to both simulated mechanisms. Both
LUNs pass the matrix on the host and in Thumb emulation. M2 uses a
one-sector window and per-transfer authorization. The production USB
foreground and physical media paths remain separate.

## M2 offline acceptance review

[Exit review #12](engineering/M2_EXIT_REVIEW.md) maps the 19 acceptance
checks to the evidence for #30–33 and #92. The ARM clock-loss replay
checks select release before the acknowledgement request. The Rust
model cancels work without waiting for time to advance. The simulated
controller report now distinguishes declared write capability from
matching profile evidence. See the [#53 beginner draft](engineering/M2_DRIVE_GUIDE_DRAFT.md).
No guide publication or hardware operation. M2 stays open for integration
and physical qualification.

## M2 Classic POST simulation

[Classic POST](engineering/M2_SIMULATION.md#classic-drive-post) adds
independent startup policies for #30, #31 and #33. The simulator defaults
to Classic and verifies cylinder bounds, motor order, health evidence
and interrupted motion. The local guide explains each setting. Physical
qualification, sound comparison and guide publication remain open.

## M2 scheduled USB foreground

The [shared foreground](engineering/M2_SIMULATION.md#scheduled-usb-foreground)
now dispatches floppy commands to the M2 scheduler in an isolated ARM link.
The replay covers both LUNs, 80 valid commands, 160 malformed variants,
concurrent diagnostic and console traffic, recovery and partial writes.
The scheduled adapter adds 40 bytes around the engine and reuses the
existing sector buffer. Production board startup, IRQ timing and physical
media remain outside this evidence.

## M2 scheduled USB interrupt and register integration

The [ARM register replay](engineering/M2_SIMULATION.md#scheduled-usb-interrupt-and-register-replay)
passed for SCSI and UFI under #30, #31 and #32. IRQ20 hands work to
the existing split foreground through one word. Both simulated drives
retained independent data during concurrent USB traffic. Reset and
write-protection checks preserved the last committed sector. The modeled
thread and interrupt stacks have 1,540 and 972 bytes free respectively.
Board startup, live IRQ latency and physical drive qualification remain open.

## M2 board startup and interrupt vectors

The [emulated V4.1 startup](engineering/M2_SIMULATION.md#board-startup-and-usbfs_l-vector-replay)
now enters at the application vector and services IRQ20 on its own stack.
Both SCSI and UFI enumerated, transferred data and recovered from a USB
reset during a pending write. All 18 startup faults blocked enumeration.
The standard image is 81,878 bytes. The 10,452-byte startup stack usage
is separate from the 2,520-byte foreground and 8-byte interrupt peaks.
Live startup, electrical behavior and host timing remain open.

## M2 integrated controller SRAM rehearsal

The [guarded SRAM replay](engineering/M2_SIMULATION.md#guarded-sram-relocation-for-the-integrated-controller)
fits the 96 KiB window with 16,396 bytes free in the GCC build. It separates
startup from the two simulated drives and the runtime stacks. Both USB
profiles passed the application and SRAM replays. Placement checks rejected
28 invalid cases and 17 forbidden writes. No hardware was accessed. A board
clock, private USB identity and independent recovery rehearsal remain open
before a controller-only bench run.

## M2 timed SRAM controller

The [timed controller rehearsal](engineering/M2_SIMULATION.md#timed-sram-controller-rehearsal)
now covers the SysTick scheduler, an opt-in private USB identity and six
independent recovery scenarios against simulated bank 919. The private
GCC link leaves 14,756 bytes in the upload window. Stock firmware and
release identity are unchanged. Live loader review, approval and hardware
qualification remain open for #30–32.

## M2 controller-only trial preparation

The [loader review and supervised sequence](engineering/M2_SIMULATION.md#controller-only-sram-trial-review)
for #30–32 identified a padded REQUEST SENSE regression in the scheduled
path. The corrected private GCC image passed offline transfer, protected
disk and recovery checks with 15,124 bytes free. Only the flat image is
eligible. Live preflight, operator approval, Windows checks and physical
stock recovery remain pending.

## M2 controller-only startup stop

The [first protected SRAM run](engineering/M2_SIMULATION.md#controller-only-startup-stop)
at `0a649a0` stopped before USB attachment. ARM replay reproduced the stop
with pending USB status. All five recovery checks matched bank 919 and
stock resumed with debugging disabled. No flash writes occurred. Windows
testing for #30–32 awaits a corrected, separately approved image.

## M2 USB startup follow-up

The [corrected startup check](engineering/M2_SIMULATION.md#usbfs-startup-status-and-disconnected-idle)
passed on the controller. The trial stopped at endpoint zero readback
with all 32 packet-table entries correct. Two ARM fault injections reproduce
that stop. The original readback value remains unknown. All five recovery
comparisons matched 919 and stock resumed. Windows qualification for
#30–32 remains open.

## M2 endpoint zero trace

The [instrumented controller](engineering/M2_SIMULATION.md#first-ep0-store-and-readback-trace)
wrote EP0 once. Immediate, second and delayed reads all returned zero.
None of the three status samples showed RESET. The trace matches the
dropped-write simulation. USB core enable and the timing of endpoint
setup relative to host reset remain to be checked. All five recovery
comparisons matched bank 919. Windows attachment remains pending.

## M2 USB core and reset sequencing

The [protected controller trial](engineering/M2_SIMULATION.md#usb-core-enable-and-first-host-reset)
passed all three EP0 readbacks. The disconnected peripheral initialized
endpoints before cable attachment. The host observed both interrupt masks
being restored during polling. Windows eventually recognized both
synthetic floppy drives. Diagnostic storage failed to start with Code 10.
The cause of the delay and the diagnostic stall remains open under
#30–32. The CDC driver loaded, but no traffic test ran.
Independent recovery passed all five bank 919 checks and restored stock.

## M2 diagnostic packet memory

[Controller trace and ARM replay](engineering/M2_SIMULATION.md#captured-diagnostic-wrapper-and-packet-memory-mapping)
show a 592-byte layout on a 512-byte USB buffer. Windows recorded the
two floppy children about 122 seconds after their interfaces and no
diagnostic disk. Recovery verified stock and bank 919. The expanded
mapping passed emulation and the [Windows SRAM trial](engineering/M2_SIMULATION.md#expanded-packet-memory-on-windows).
All three disk children appeared within 325 ms of the parent. Both
floppies reported write protection and CDC responded. The letterless
diagnostic file length matched, but its bytes remain unverified.
Stock recovery passed all five bank 919 checks.

## M2 protected storage with CDC

The [combined trial](engineering/M2_SIMULATION.md#concurrent-reads-across-a-usb-reset)
for #30–32 confirmed all three STATUS.TXT bytes on Windows, both
protected floppy geometries and a CDC response read after the storage
checks. Independent recovery passed five bank 919 comparisons. ARM
replay covered reset with all three IN replies outstanding and verified
fresh responses after reconfiguration. Physical mechanisms remain open.

## M2 interrupted drive selection

[PA4 and PB9 qualification](engineering/M2_SIMULATION.md#interrupted-selection-on-the-v41)
for #32 and #92 passed on the empty V4.1 connector. A software NMI
released both selects in each case. The watchdog returned to stock
and five full bank 919 checks passed per pin. PA4 exposed retained
trace and cycle counting across reset. Supervised cleanup and the
updated model cover that state. All 89 drive-sampling tests passed.
Real oscillator loss and physical write protection remain open.
