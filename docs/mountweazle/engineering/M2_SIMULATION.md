# M2 hardware-independent preparation

The owner authorized parallel simulation for [#30](https://github.com/Jaegermeiste/mountweazle-firmware/issues/30),
[#31](https://github.com/Jaegermeiste/mountweazle-firmware/issues/31),
[#32](https://github.com/Jaegermeiste/mountweazle-firmware/issues/32) and
[#33](https://github.com/Jaegermeiste/mountweazle-firmware/issues/33).
[M1 exit](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11)
is accepted for private engineering. M2 integration here remains simulated.
M5 is deferred. Keep all timing
values synthetic. No GPIO, DMA, physical media, firmware load or live host queries.

## Synchronization

The separate worktree starts at dev commit `e90f7e99a52ce15bed6b3e56a9b59533c1934742`.
Keep its checkpoints and build outputs local. After publishing M1 changes
and before starting or publishing simulation work, fetch both refs and run
these checks from the simulation worktree.

```sh
git fetch origin mountweazle-dev mountweazle-m2-drive-simulation
git status --short --branch
git log --oneline HEAD..origin/mountweazle-dev
git merge-base --is-ancestor origin/mountweazle-dev HEAD
```

If dev is ahead, finish urgent M1 work first. Reconcile any remote simulation
changes and preserve uncommitted work. With publication authority and a clean
simulation checkout, bring dev into simulation using a normal merge. Review
conflicts, workflow triggers, the combined guide fingerprints and the diff
against dev before publication. Never force push or merge in the other
direction as part of synchronization. Recheck the live refs, hosted Linux,
Windows, ARM and managed analyses on the resulting SHA. Stop and report any
conflict requiring an engineering decision. The full-history ARM workflow
checks ancestry on simulation pushes and manual dispatch. It cannot observe
a later dev push until it runs again.

## Work boundaries

- #30, ADR-002/017, MW-SYS-02 and MW-DRV-02–06. Model shared ownership,
  cancellation, startup exclusion, POST, bounded homing and index evidence.
- #31, ADR-002/005, MW-SYS-03, MW-DRV-01 and MW-CFG-04. Separate declared
  profiles from trusted envelopes. Exercise invalid inputs and unit mappings.
- #32, ADR-009/017, MW-HW-02, MW-LOG-04 and MW-REL-01. Exercise every write
  inhibitor, loss of a prerequisite, safe read degradation and fault isolation.
- #33, ADR-015/016/017, MW-HW-03, MW-LOG-03, MW-HLT-01–04 and MW-SEC-02.
  Test granular results, time quality, local privacy and identity lifetimes.

Use [hardware constraints](../HARDWARE.md), [telemetry](../TELEMETRY.md)
and [acceptance criteria](../REQUIREMENTS.md). Host tests cannot establish
signal behavior, current, safe timings or actual hardware capabilities.

## First integrated M2 package

Entry evidence is the [accepted M1 exit](M1_BENCH_READINESS.md#owner-acceptance), dev f305c77
and M2 merge 8cdb52b. Use the existing model, M1 settings recovery,
and the C ABI contract in [Architecture](../ARCHITECTURE.md). Keep the
pinned stock source unchanged. ADR-002/005/009/017 apply.

| Owner and acceptance tests | Offline acceptance | Still needs separate bench evidence |
| --- | --- | --- |
| #31 · T-SYS-03, T-DRV-01, T-CFG-04 | Recover committed slots, validate both roles against connector limits and instance evidence, reject ambiguity or unsafe overrides before motion. Show declared and tested capabilities separately. | Verify each mechanism and its wiring, ratings and limits. |
| #30 · T-SYS-02, T-DRV-02–06 | Drive the existing scheduler through one bounded foreground interface. Trace reversed roles, serialized POST, TRACK0, both STEP directions, index telemetry, cancellation and reset across an actual host C/Rust call. | Measure select, pulse, startup, homing and index timing under load. |
| #32 · T-HW-02, T-LOG-04, T-REL-01 | Resample protection in connector order, independently veto unsafe output at dispatch, stop on lost synchronization. Keep safe reads available on journal degradation. | Check real polarity, fault shutdown, inhibition and independent drives. |

Require fixed-size jobs, no heap in the model, no GPIO or DMA, one
synchronous handoff per turn and no replay of a STEP. Measure host
layout, test ABI offsets and build for Thumb. Timing and polarity are
fixture assumptions. Keep the M2 coverage gates and guide check.
No physical actuation, installation, writes or hardware sign-off.

## Simulation evidence

Run from the repository root with the quality toolchains used in
[CI](../../../.github/workflows/quality.yml).

```sh
for mode in check coverage valgrind; do
    bash mountweazle/quality/rust.sh "$mode" drive-sim || exit 1
done
# With the extended workflow's nightly and Miri environment
for mode in branches miri asan; do
    bash mountweazle/quality/rust.sh "$mode" drive-sim || exit 1
done
```

The isolated [model](../../../mountweazle/crates/drive-sim/) uses the M1
settings parser through a one-way local dependency. It has no production
caller. A test harness supplies the mechanism envelope, profile evidence,
time, switch states and sensor observations. The bench fixture supplies
synthetic limits only. A simulated permission cannot authorize real motion.

| Work | Local regression evidence | Still open |
|---|---|---|
| #30 | Serialize motor starts across 288 interleavings, preserve exclusion on cancellation, grant the waiting peer, home after interruption, bound seek and settle | Measure startup current, step cadence, sensor polarity and real-time scheduling |
| #31 | Bind aliases to tested envelopes, reject invalid topology and changed or excessive settings | Validate each mechanism and wiring profile |
| #32 | Deny and revoke simulated write permission on lost prerequisites, isolate faults, reject stale acknowledgements and fail closed on clock exhaustion | Confirm electrical inhibition, actual fault paths and independent read safety |
| #33 | Check ordered POST, unsupported sensors, index loss, timestamp order, redaction and mechanism history across media | Validate sensor fidelity, durable reporting, resets and actual diagnostics |

An index test exposed an old POST interval contaminating a new run. The
model now restarts sampling and reports 3 ms jitter for 200 and 203 ms
intervals even after a previous 167 ms interval. Retain the regression.

All 18 tests passed locally. Separate LLVM reports cover 633/647 lines,
63/63 functions and 213/246 nightly branches. Preserve the reviewed
defensive paths in the coverage gate. No M1 coverage credit comes from
this crate. Valgrind, Miri, AddressSanitizer and the Thumb build passed.

Rust 1.100.1 release constants from core::mem::size_of on thumbv7em-none-eabi
give 472 bytes for Controller<2>, 656 for Controller<3>, 64 for Timeline,
80 for History and 96 for Stamp. Reproduce by returning each size from
an exported test function and inspecting the emitted LLVM IR. Stack peaks,
firmware placement and hardware resource margins remain unmeasured here.

## Connector order, write observations and health snapshots

Local simulation on 0caae76 after M1 development d1f5fa7. The same scope,
ADRs and requirement mappings above apply. Reproduce with the six quality
modes above. The fixture supplies trusted facts for each virtual connector.
No new timing limits, profile keys or hardware claims are ratified here.

- #30 and #31. `tick_units` maps connector-order observations through each
  profile. Swapped units, sparse maps and a disappearing unit exercise
  isolation. Losing the selected connector drops its lease while the
  protected peer remains readable. `physical_track` checks the last track
  for reachability before mapping any track, including arithmetic overflow.
  In the 40-on-80 example, cylinder 39 maps to 78. Double stepping remains
  read-only in the model per [hardware guidance](../HARDWARE.md).
- #32. In addition to the existing gates, each simulated write needs a
  target and a trusted, timestamped period observation. It must span one
  whole revolution since settling or the last generation change, whichever
  is later. Reject future timestamps, age at or beyond the profile index
  timeout, wrong generation, unsupported geometry, position mismatch and
  contrary live index evidence. The existing one-millisecond quantization
  allowance is synthetic. A target change including a side change revokes
  the lease even if the replacement would independently qualify. Enforcement
  is discrete at admission and on each tick. A live interlock and its
  worst-case reaction time remain unverified.
- #33. Elapsed simulated motor time counts starting, settling and ready
  intervals through the next observed turn, including delays. Queued and
  stopped intervals contribute nothing. Reset and reattach preserve totals.
  Generation changes break index windows. A snapshot takes identity from
  the originating history and redacts controller, mechanism and media
  identifiers independently. All eight combinations were tested across a
  replacement. Internal correlation keys stay out of the projection.
  No persistent store or external diagnostic schema was added.

All 25 tests passed locally, including Valgrind, AddressSanitizer and Miri.
Stable and nightly coverage give 733/743 lines and 251/278 branches.
All 76 functions ran. Profile and health have zero missed lines or branch
outcomes. The controller limit tightened to ten missed lines and 27 missed
outcomes. The same six listing entries remain under review at their new
locations. These cover defensive eligibility and position rechecks and
the optional profile path on release.

Using the same Thumb layout measurement as above, two roles grew from
472 to 584 bytes and three from 656 to 816. This includes per-role write
observations, runtime and a bound target. The model remains outside both
production and debug firmware. Hardware timing, write protection, actual
motor operation, physical media and milestone acceptance remain open.

## Interrupted motion and bounded recovery

Local follow-up on 09b7144 for #30–33, MW-DRV-01/04/06, MW-HW-02,
MW-REL-01 and MW-HLT-01 under ADR-002/005/017. The virtual drive now owns
the next allowed STEP time and its remaining inward travel. Previously a
cancel followed by another home could issue two pulses at one instant.
Resetting and retrying against a stuck-low TRACK0 could also exceed the
79-step cap of the synthetic 80-cylinder profile. Both failures were
reproduced before changing the model.

- Start with at most cylinders minus one inward steps. A commanded seek
  updates the bound to the simulated destination of each individual step.
  Homing consumes it one step at a time. Allow a final TRACK0 observation
  at zero budget. Otherwise quarantine only that drive for excess travel.
- Keep the deadline and travel bound across cancel, reset and fresh attach
  to the same simulated mechanism. Preserve the longer final settling delay.
  A replacement mechanism starts with a separate fixture. This model cannot
  infer actual head position from pulses or preserve RAM through power loss.
- On explicit recovery, keep position unknown until TRACK0 is rechecked
  after settling. A missing or contradictory signal fails recovery. A reset
  during confirmation releases selection and leaves reads and writes denied.
  Startup POST retains its original initial TRACK0 check and spin sequence.

The seven added regressions include three interruption paths at three step
intervals, repeated resets, a one-step reversal, peer access after failure,
sensor changes during settling, last-step arrival on 1/2/40/80 cylinders
and reset during confirmation. The previous long-stall test now uses a
fresh controller since reattaching the exhausted drive must not restore
its budget. All 32 tests passed including Valgrind, ASan and Miri. LLVM
reported 736/746 lines, 255/282 branches and 79/79 functions. Only the
locations of the six reviewed lines changed. Miss limits remain unchanged.

Thumb type measurements for two and three roles rose from 584/816 to
616/864 bytes respectively. No target linkage. Reproduce with the quality
commands above. The physical STEP waveform, sensor settling, fault response
and continuity through actual resets require separate bench validation.

## Replacement evidence and signal continuity

Local host model on `19efdca`, #30–33, ADR-017. Three regression cases
failed before the fixes. Reproduce with the drive-sim quality commands above.

* **Mechanism replacement** (MW-DRV-01, MW-HLT-04). Keeping a connector and
  identical timing used to carry tested status to a different instance.
  The configuration loader now matches the fixture's connector slot, exact
  instance ID and effective mechanism. A replacement starts untested. The
  trusted fixture must assign a new ID on replacement. This does not detect a
  physical swap or authenticate an ID.
* **Transfer isolation** (MW-DRV-06, MW-HW-02). A previously seen generation
  could regain read access after a gap. Within one simulated controller,
  each connector may repeat a continuous token. Missing or older observations
  retire the current token. Recovery needs a strictly newer token without
  wrap and writes need a fresh full rotation after the change. This is a
  conservative fixture convention. Physical change detection and generation
  production remain M3 work under MW-MED-02.
* **Rotation evidence** (MW-DRV-03/05). A pulse exactly at transfer expiry
  could supply a spurious 300 RPM reading. The transfer window now excludes
  its deadline and requires the same generation. Insertion during startup
  invalidates the start timestamp. Subsequent steady speed remains measurable.

The schedule test enumerates four successive observations from healthy,
unknown physical write protection, lost ownership and missing generation
for each of the two swapped roles (512 histories). An interrupted write
stays revoked and its delayed completion cannot end the peer's new transfer.
Separate tests exercise token rollback, fresh evidence and the deadline.

All 36 host tests passed. LLVM measured 753/761 lines, 269/290 branches and
83/83 functions. The same six reviewed controller lines moved. Tighten
the controller miss limits from 10/27 to 8/21. Thumb type sizes for two
and three roles rose from 616/864 to 664/936 bytes (+24 bytes per role).
These are offline model sizes. No production SRAM is allocated. Bench
timing, physical sensing and write protection remain unverified.

## Health observations across session boundaries

Local work on `0cce26f` for [#33](https://github.com/Jaegermeiste/mountweazle-firmware/issues/33),
MW-HLT-03/04, T-HLT-03/04 and MW-SEC-01. The old model recorded a result
against whichever history was current at completion. A delayed failure
could therefore be attributed to another mechanism or affect correlation
after a statistics reset.

Capture an observation ticket at dispatch and consume it at completion.
A mismatched identity or history revision returns false before any counter
or confirmed-medium key changes. Even returning to the original identity
cannot restore a prior ticket. Revision exhaustion rejects the transition
and preserves the archive candidate. Callers must handle a rejected
transition before dispatching work under a different identity.

Snapshots now distinguish current-session sample and failure counts from
mechanism totals. Boot, attach and media changes clear the session counts.
Replacement and explicit statistics reset also clear mechanism totals and
correlation. The caller retains the prior history with its original identity.
Trends use mechanism totals. Session changes alone never prove distinct disks.

The fixture assumes one authoritative live history per instance, distinct
mechanism IDs and no pending callbacks carried into a reconstructed history.
Tickets are local ownership checks. They confer no drive access and are
excluded from snapshots. Persistence, real reset behavior, task dispatch
and user-facing reporting remain unqualified.

Run the drive-sim checks above. The new tests cover peer mix-ups, returning
to an earlier identity, interrupted observations across reset, preservation
of archived counts and revision exhaustion. LLVM measured 801/809 lines,
273/294 branches and 87/87 functions. The simulator's Thumb History grew
from 80 to 96 bytes. ObservationTicket is 56 bytes and HealthSnapshot is
120 bytes. Controller sizes remain 664/936 bytes. No target linkage.

## Controller POST combinations and fault containment

Host simulation based on `4baa53a` for #30, #32 and #33 under ADR-017.
See [POST](../HARDWARE.md#post), MW-HLT-01, MW-DRV-03/06, MW-HW-02 and
MW-SEC-01. The preceding health accounting commit passed [CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50740372270),
[host quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50740372365),
[ARM linkage](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50740372327),
[guide review](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50740372265)
and [CodeQL](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50740371772).

Three regression tests failed before the changes.

- A simultaneous controller and drive failure stopped both motors but lost
  the drive fault. Shutdown now clears both position estimates and retains
  the affected unit's quarantine. Restoring good controller observations
  never resumes the transfer. The healthy peer can home explicitly.
- A backwards clock hid other failing checks. Preserve the observations
  from the first invalid turn with clock marked failed. The clock fault
  stays latched even if a later turn presents good inputs.
- Synthetic INDEX edges with no confirmed generation could pass rotation
  POST. Ignore those edges, leave speed unavailable and permit peer POST.

The fixture now supplies separate verdicts for layout/firmware compatibility
and control of the write gate. Gate control means the ability to hold it
inactive, independent of the WRITE-ENABLE jumper and media protection.
These verdicts, clock, memory, configuration, storage and transport must
all pass before motion. Configuration means the effective validated settings
after any fallback. A non-passing journal alone permits safe reads but
blocks writes. These are conservative simulation choices.

The native matrix exercises all five outcomes for each of eight checks
(390,625 startups). Only the five cases with all motion prerequisites
passing start the motor. Miri uses 145 startup cases covering each single
motion prerequisite against every journal state. All runners also test
350 active-write cases across both roles, including safe read degradation,
restoration and late completions. Run the drive-sim commands above.

All 45 native tests passed. LLVM measured 817/825 lines, 279/300 branches
and 88/88 functions. Four reviewed source positions moved without changing
the limits. Thumb controller sizes remain 664/936 bytes for two/three
roles. The model consumes verdicts supplied by the test harness. Actual
layout validation, safe electrical state, INDEX sensing, controller recovery
and physical write protection still need target evidence. No gate closed.

## Interrupted mechanism POST

Local work on `1137b76` for #30, #32 and #33 under ADR-017, MW-DRV-02/03/04/06,
MW-HLT-01 and MW-SEC-01. The preceding controller changes passed
[CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50743087227),
[host quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50743087124),
[ARM linkage](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50743087041),
[guide review](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50743087040)
and [CodeQL](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50743086410).

The original model erased a drive fault on USB reattachment. The regression
first failed during drive A homing. A new attachment to the same simulated
mechanism now keeps its quarantine. A fresh attachment provides no evidence
that the drive has been repaired. Explicit fault clearance after maintenance
is outside this simulation.

Run the drive-sim checks above. The fixture interrupts each swapped role
after an inward homing step, while queued for motor startup, during spin-up,
during settling, while waiting for INDEX and after the first steady edge.
Cancelling A before its first turn isolates B. A prior motor start followed
by reattachment produces the queued case. Six phases across two roles and
five interruption paths give 60 scenarios.

| Interruption | Recovery checked |
|---|---|
| Bus reset | Stop both motors, release selection, discard delayed edges and wait for explicit homing. |
| Controller memory failure | Restored checks never replay POST. Reconfirm TRACK0 after settling. |
| Repeated local cancel | Advance only once, allow the remaining role to complete, then explicitly rehome. |
| Genuine fresh attachment | Restart A then B, honor the previous startup exclusion and require two new steady edges per role. |
| Drive fault then reattachment | Keep the faulted unit stopped, allow its peer to finish POST and serve a simulated read. |

All 49 native tests passed. LLVM measured 819/827 lines, 281/300 branches
and 88/88 functions. The same six source lines remain under review. Reduce
the controller branch miss limit from 21 to 19. Thumb sizes remain 664/936
bytes for two/three roles. No production linkage. The fixture supplies the
event type. EXP-10 and EXP-11 still require evidence of actual attachment
detection, motor timing, selection and electrical safety. The M1 prerequisite recorded here was subsequently met in #11.

## Drive ownership at POST handoff

Local simulation on `8e65a4d` for #30 and #32 under ADR-017, MW-DRV-02/03/04/06,
MW-HW-02 and MW-SEC-01. The preceding phase tests in `627eee5` and terminology
in `ebb512c` were verified together on the M2 merge by
[CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50744559373),
[host quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50744559372),
[ARM linkage](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50744559315),
[guide review](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50744559421)
and [CodeQL](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50744558659).

The fixture's per-drive permission and the shared bus selection answer
different questions. Both drives can have permission to operate while
only one is selected. Before the fix, the simulator could emit a STEP
on B after A completed POST without permission for B. Two more failing
tests showed a second pulse after permission was lost during homing or
seeking. A quiet bus between roles does not end POST.

- Require an affirmative observation before accepting a motor, home,
  seek or transfer request. On revocation, stop the affected role before
  processing INDEX or moving the head. Discard position and queued starts.
  Restoring permission does not replay work or establish position.
- Use the exact transfer ticket for a delayed cancellation. A stale ticket
  cannot stop POST, a replacement transfer on the same role or its peer.
  Immediate role-wide cancellation remains available for shutdown. Tickets
  are scoped to one controller lifetime. The fixture assumes no callbacks
  survive destruction of the controller.
- The missing TRACK0 fixture now supplies permission explicitly so it
  still exercises the sensor fault. A separate test checks denial before
  the first observation.

Run the drive-sim commands above. Five added tests include both swapped
roles at all six interrupted POST phases, the gap between A and B, a seek
deadline, queued startup and delayed cancellation across reattachment.
All 54 native tests passed. LLVM measured 838/846 lines, 282/300 branches
and 90/90 functions. The same six reviewed source lines moved. The branch
miss limit fell from 19 to 18. Thumb sizes remain 664/936 bytes for two
and three roles. This model supplies synthetic permissions. It cannot prove
host volume release, Mount/Flux transitions or electrical signal timing.

## Delayed motion callbacks and cancellation

Local host simulation on `3b5f350` for #30 and #32, ADR-017, MW-DRV-04/06,
MW-HW-02 and MW-SEC-01. The preceding ownership changes in `e0c3023` and
dev traceability correction in `a9986e4` passed the combined
[CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50749124918),
[host quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50749124925),
[ARM linkage](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50749124949),
[guide review](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50749124875)
and [CodeQL](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50749125456).

Explicit home and seek requests now return a MotionTicket. The single
selected job owns a checked serial until release. Transfers share the
counter but use a distinct ticket type. Reset and fresh attachment never
rewind the serial. Exhaustion denies issuance. The fixture assumes delayed
events are drained before destroying or reconstructing a controller.

- Schedule the MotionWake returned by motion_wake for its due time.
  Each wake binds a request to one step or settling deadline. Internal
  POST and transfer jobs have no motion wake.
- Dispatch in the foreground using current monotonic time. Early or stale
  wakes return false without sampling inputs or advancing time. A matching
  wake samples current checks and connector observations once and runs one
  ordinary turn. A true return reports dispatch only. Check motion and
  fault state for the outcome. Continue independent safety polling.
- Cancel by request ticket across steps. A cancelled seek leaves position
  unknown and retains its mechanical delay. A delayed timer or cancel
  cannot affect a replacement job even at the identical deadline.

Run the drive-sim commands above. Six new tests cover early, late and
duplicate wakes, cancellation in settling, resubmission, ordinary polling
between callbacks, both swapped roles, stale events across reset and POST,
peer isolation, a live write lease, permission loss, timeout, controller
shutdown and serial exhaustion. The reusable callback test counts samples
on accepted and rejected paths.

All 60 native tests passed. LLVM measured 906/914 lines, 291/308 branches
and 97/97 functions. The six reviewed source lines moved. Lower the
controller branch miss ceiling from 18 to 17. Offline Thumb sizes remain
664/936 bytes for two/three roles. A MotionTicket is 16 bytes and a
MotionWake is 24 bytes including its ticket. No timer queue is allocated
inside the controller. Real interrupt latency, electrical timing, callback
quiescence across actual resets and DMA cancellation remain unverified.

## Bounded motion timer delivery

Local M2 simulation on `0f4649b` for #30 and #32 under ADR-017, MW-DRV-04/06,
MW-HW-02 and MW-SEC-01. The preceding callback work passed
[CI](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50752734973),
[host quality](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50752734945),
[ARM linkage](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50752734936),
[guide review](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50752735394)
and [CodeQL](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/50752734684).

One shared motion engine has at most one actionable explicit home or seek
timer. MotionQueue therefore stores one wake per controller. The caller
serializes access and discards the queue when reconstructing the controller.
Do not share timers across controllers. Keep safety polling, cancellation,
POST and transfer handling independent of queue availability.

- Enqueue the current wake after scheduling motion or advancing a step.
  Handle the returned outcome. Exact duplicates coalesce. On collision,
  retain the greater request serial even if its deadline is earlier. Within
  a request the later deadline supersedes the earlier step. This relies on
  checked serial allocation and strictly positive step and settle intervals.
- Dispatch at most once per foreground turn. An early wake stays queued.
  A stale one is discarded before sampling. A due wake samples current
  state once and leaves the slot empty even if the controller shuts down.
  Check the resulting job state before requesting the next timer. Never
  retry a failed action merely because a timer arrived.

Run the drive-sim checks above. The four added tests exercise 128 duplicate
notifications per role, reversed peer deadlines in both delivery orders,
permission loss, cancellation, reset and failure without replay. For each
role all 64 three-event sequences drawn from four historical and current
wakes are compared with their known chronological order. No catch-up STEP
burst or sampling from retired timers was observed.

All 64 native tests passed. LLVM measured 936/944 lines, 299/316 branches
and 100/100 functions, including all 27 lines and eight branches of the
queue module. Offline Thumb size is 32 bytes per queue including the
24-byte wake. Controller sizes remain 664/936 bytes for two/three roles.
No heap, production linkage or new dependency. Actual timer programming,
lost interrupts, concurrent ISR access and electrical timing still need
separate validation.

## Safety polling and evidence boundaries

Local work on [d312252](https://github.com/Jaegermeiste/mountweazle-firmware/commit/d312252).
The five hosted runs and four clean CodeQL categories apply to that parent.
The following observations come from local simulation only. No production
scheduler, motor, pin, watchdog, persistent schema or USB behavior changed.

### Findings and regression cases

- A fresh speed sample on the first turn after a stall could bridge a gap
  in an active write. Check the prior sample at the new time before accepting
  a replacement. At expiry or later retire the lease, including its ticket.
  Just before expiry continuous evidence may refresh it. A write now names
  its intended generation, geometry, cylinder and head. Test both valid heads
  against the wrong request and matching but physically inadmissible pairs.
- A missing wake no longer requires a second interrupt. MotionQueue::poll
  reconciles one foreground turn against the current controller job, then
  rearms from that job. A stale or absent slot cannot cause catch-up pulses.
  Controller::poll_safety accepts role-ordered observations separately.
  It accounts elapsed motor time, can stop work and enforce deadlines,
  but never energizes, issues STEP or completes a successful home.
- Two failing fixtures showed that TRACK0 seen only during a stall could
  be followed by another inward pulse, and that temporary loss during
  confirmation could be hidden by a later good sample. Exhaust inward
  travel on positive observation. Quarantine the selected mechanism on
  loss during confirmation, POST spin or INDEX. Retain the other drive.
  A clock regression still inhibits both, even after fresh attach.
- Bind the M1 assembled settings candidate directly. Recheck both connectors
  against current limits and exact instance evidence before returning the pair.
  Test swapped connectors, a shared profile, B override, swapped evidence,
  absent B and tightened B limits. The typed fixture catalog is external to
  user settings. This adds no new user-adjustable fields or real drive defaults.
- Two unassociated failure keys previously produced MultipleMediaFailures
  with no media session. Retain mechanism counts but exclude those keys from
  correlation. Media readings are unavailable without a session. The local
  attribute names and units distinguish controller, mechanism and media.
  They do not assign persistent or wire IDs. Host sync carries its original
  uptime and UTC pair, bound to one controller boot before the first event.
  Withdrawing sync or correcting UTC leaves earlier stamps unchanged.
  Overflow leaves projected UTC unavailable. Sequence orders equal times.

See [motion and settings cases](../../../mountweazle/crates/drive-sim/tests/simulation.rs)
and [health cases](../../../mountweazle/crates/drive-sim/tests/health.rs).
Tests supply qualified logical samples. Real debounce, multiplexing and
sampling latency remain unknown. If both callers stop, the model cannot
remove power or measure time. A target needs an independently demonstrated
safe shutdown path. No synthetic polling interval is a hardware guarantee.

### M2 evidence and open gates

These rows cover the 19 M2 entries in [traceability](../TRACEABILITY.csv).
All remain open for integration or qualification. Use ADR-002/005/009/015/016/017
as mapped under Work boundaries. M1 exit precedes production integration.

| Issue and requirement | Host evidence | Still needed |
|---|---|---|
| #30 MW-SYS-02 | Swapped units, duplicate and out-of-capacity rejection, third role | EXP-09 actual V4.1 connector map |
| #30 MW-DRV-02 | Queued starts, delayed settling, reset, runtime and idle | EXP-11 motor traces and inrush separation |
| #30 MW-DRV-03 | Ordered POST, absent INDEX, interrupted phases, peer progress | EXP-10 cold attach vs reset/resume under external power |
| #30 MW-DRV-04 | Stuck inputs, limited travel, delayed wakes, transient TRACK0 | EXP-11 qualified STEP, settling and home bounds |
| #30 MW-DRV-05 | Synthetic period, jitter, lost edge and unstable speed | EXP-09/11 measured INDEX and actual RPM mode |
| #30 MW-DRV-06 | Ticket cancellation, queue loss, shutdown and selection | Target arbitration, ISR ordering and select traces |
| #31 MW-SYS-03 | OS-independent no_std logic and Thumb build | M1 adapter boundary and actual host integration |
| #31 MW-DRV-01 | Synthetic catalog, custom timing, exact instance evidence | Qualified built-ins and calibrated capabilities per revision |
| #31 MW-CFG-04 | Assembled profiles, bounds, overflow and topology rejection | Recheck active configuration at production activation |
| #32 MW-HW-02 | Requested vs observed target, permission expiry and reset | Pin polarity, independent write inhibit and later authorized sacrificial tests |
| #32 MW-LOG-04 | Volatile degradation with safe reads | Integrated journal failure and restart traces |
| #32 MW-REL-01 | Controller fault matrix and per-unit containment | Coupled target failures and worst-case shutdown latency |
| #33 MW-HW-03 | Missing measurements stay unavailable | EXP-11 actual available sensors and limitations |
| #33 MW-LOG-03 | Ordered boot-scoped anchors and UTC withdrawal | Driverless time source and persisted reboot evidence |
| #33 MW-HLT-01 | Independent controller verdicts and mechanism quarantine | Measured startup checks and boot fault injection |
| #33 MW-HLT-02 | Direct, derived and unavailable readings with units | Target counters, calibration and overhead |
| #33 MW-HLT-03 | Local names, configurable minimum evidence, correlation | Measured thresholds and integrated export schema |
| #33 MW-HLT-04 | Replacement, stale result rejection and session reset | Persistent instance retention and power-loss evidence |
| #33 MW-SEC-02 | Independent identifier suppression, internal keys withheld | Review actual diagnostic exports and outbound interfaces |

For [EXP-09 through EXP-11](../VALIDATION_BACKLOG.md) record board and drive
revisions, power and jumper configuration, connector order, trace clock and
signal polarity. Compare startup, cancellation and delayed service against
the same logical cases. Capture both motor lines, select, STEP, TRACK0,
INDEX, WP and write gate together where available. Stop on unexpected
motion, overlapping startup or unsafe gate state. Preserve raw observations
separately from derived timing. SWD can inspect controller state but cannot
measure inrush or establish external signal timing. No physical test is
authorized by this plan. Media detection and probe policy remain M3.

### Local measurements

All 78 tests passed in debug, release, Miri and AddressSanitizer. LLVM recorded
1,033/1,041 lines, 329/346 branches and 106/106 functions. The same six
reviewed source locations moved. Neither the eight missed lines nor the
17 missed branch outcomes increased. Valgrind returned zero errors and
no definite or indirect leaks. It flags a possible 64-byte allocation in
Rust test-thread initialization. Local CodeQL extraction covered 75 Rust
files with no warnings. Hosted analysis of this patch is pending.

Offline Thumb release sizes in bytes, using the size_of method above:

| Type | Parent | Local |
|---|---:|---:|
| Controller (two roles) | 664 | 656 |
| Controller (three roles) | 936 | 928 |
| MotionQueue | 32 | 32 |
| Timeline | 64 | 64 |
| History | 96 | 96 |
| Stamp | 96 | 120 |
| HealthSnapshot | 120 | 144 |

The controller stores the target once. Each exported stamp carries the
optional synchronization anchor. A snapshot includes that stamp, so do
not add the two increases together. No firmware RAM or flash allocation
follows from these model layouts.

## Connector routing during safety and timer service

2026-12-22 · #30–33 · MW-SYS-02, MW-DRV-06. The simulation branch now
includes development through 27a33aa. Hosted CI and CodeQL passed on the
merge 7b4078e. The following local changes were tested separately.

Use `tick_units`, `poll_safety_units`, `dispatch_units` and `poll_units`
for physical-order input. The role-order APIs remain available to model
callers that already translated their samples. The shared mapper retains
the configured indices, never previous pin values. Delayed delivery checks
freshness before invoking the sample provider. Missing input fails closed.

The swapped two-role cases distinguish losing write permission on the
selected unit from an unrelated connector change. They also exercise
authorization loss during safety-only service, missing input, stale timer
delivery and cancellation. Reproduce with `bash mountweazle/quality/rust.sh
check drive-sim` and the corresponding coverage, branches, asan and
valgrind modes. All 80 tests passed. Local LLVM recorded 1,071/1,079 lines,
113/113 functions and 329/346 branch outcomes. Four reviewed line locations
moved with the mapper. No coverage limit changed. These simulated events
do not establish actual wiring, interrupt latency or hardware timing.

## Journal loss and repeated resets

2026-12-23 UTC · #30–33 · Host simulation after the dev merge at 238917b.

Use the aggregate M1 journal state on each safety sample. Idle and pending
preserve the independent POST decision. Volatile-only operation withdraws
write permission. The shared synthetic NOR model times out separately on
routine and critical writes while a transfer is active. The safety poll
drops the gate before the next motion tick, rejects late completion and
still permits a safe read. A bus reset alone cannot restore durability.

A second test alternates both roles through 794 resets with a frozen
deadline, then delivers the retired callbacks in reverse order. Only the
current home request runs. The count comes from the integrated M1 probe
as a stress case. It does not imply 794 distinct host resets.

All 82 tests passed with the five drive-sim modes above. LLVM recorded
1,078/1,086 lines, 114/114 functions and 329/346 branch outcomes. The
simulator still needs real mechanism timing and connector validation.

## Boot-relative journal timestamps

The #33 simulation projects a health stamp into the version 1 event
record. Boot and sequence must fit their fields, and the conversion from
milliseconds to microseconds must fit without wrapping. UTC stays in
the health snapshot. Changing or withdrawing a wall-clock estimate leaves
the ordering of journal records independent of that estimate.

The two-boot test compares the exact event bytes and reads the older
boot back from simulated storage. A synchronization for another boot is
rejected. The suite now has 84 tests. Hardware clock accuracy and
retention through loss of power remain outside this simulation.

## Integrated simulated drive results

2026-12-31 UTC · Local follow-up to the [M2 merge](https://github.com/Jaegermeiste/mountweazle-firmware/commit/8cdb52b4cc42bb5c3a6af706c32d1c7fa6a5482b).
See the [shared criteria](#first-integrated-m2-package), [model](../../../mountweazle/crates/drive-sim/src/phy.rs),
[ABI](../../../mountweazle/quality/phy/model.h) and
[scenarios](../../../mountweazle/crates/drive-sim/tests/simulation/phy.rs).

* **#31.** Cold binding uses both M1 slots. A torn marker leaves the
  prior generation usable. Conflicting committed settings, invalid limits
  or missing catalog entries prevent binding the pair. A changed instance
  or settle override loses its tested capability. The named lab mechanism
  and limits come from the fixture. No production drive ratings or INI
  extensions were introduced.
* **#30.** With A on connector 1 and B on connector 0 the trace starts
  motors at 0 and 1,013 simulated ms. A separate 200 ms INDEX interval
  yields 300 RPM on A alone. STEP comes directly from the scheduler,
  once per turn. A safety poll or repeated tick cannot replay it. The
  reset regression preserves exhausted travel even if TRACK0 disappears.
  The model permits selected homing before spindle startup. That assumption
  needs mechanism-specific review before physical use.
* **#32.** Rust samples the active-low fixture in connector order, checks
  the live lease and publishes outputs even on denial. C independently
  checks masks, direction, position and transfer interlocks. It returns
  the accepted job or all outputs off. A rejected dispatch invalidates
  position on both roles and prevents further work until a new cold bind.
  Losing journal durability revokes a write while permitting safe reads.
  A stale completion cannot release the next lease.

The foreground caller owns the bus exclusively. A synchronous sink must
apply the job once or deassert everything and return false. The test ABI
passes only byte structs by value. No references, callbacks, DMA buffers
or interrupt ownership cross the C boundary. The simulated units provide
independent status samples. Real shared lines, ownership changes during
sampling and reset timing remain open. Transfer intent carries no data
and grants no physical permission or durability guarantee.

**Measured locally.** Run `bash mountweazle/quality/rust.sh check drive-sim`
for format, Clippy, native debug and release, Thumb build and the linked
C tests. Use the same command with `coverage` and `valgrind`, then
`branches` and `asan` with nightly. Rust 1.100.1 passed 92 tests per
native build. Nine scenarios passed with C linked, eight shared with
the native suite and one C-specific. Valgrind and AddressSanitizer passed.
LLVM recorded 1,214/1,221 lines, 132/132 functions and 343/358 branch
outcomes. The new PHY module covered 87/87 lines and 8/8 branch outcomes.
The six controller gap locations moved with their original statements.
No allowance increased. Compiling model.c with GCC `--coverage`, linking
the same test with libgcov and running `gcov -b` covered 16/16 lines
and took all 38 branch outcomes.

**Measured layout.** Rust release `size_of` constants in Thumb objects
give 656 bytes for Controller<2> before and after this package. Bus
includes that controller and totals 664 bytes. Job is five bytes and
Pins three, both byte aligned. The standalone Cortex-M4 C fixture
(`arm-none-eabi-gcc -mcpu=cortex-m4 -mthumb -Os`) has 160 bytes of
text and zero data/BSS. No heap, firmware image, flash layout, timer,
IRQ, DMA or PMA allocation changed. Target stack and runtime cost remain
unmeasured. Keep EXP-09–11 and #12 open.

## Controller-only sampling and timing harness

Entry is the verified [88098ed package](https://github.com/Jaegermeiste/mountweazle-firmware/commit/88098edebcb45d22ddc15cf3ce13d4427cfea527).
Apply ADR-002/009/017 and EXP-09/11. This is a passive V4.1 PC-bus
replay. No hardware access, output generation or write permission.

| Issue | Acceptance before using a trace | Open physical evidence |
| --- | --- | --- |
| #30 T-SYS-02, T-DRV-04–06 | Bind TRACK0, WP and INDEX only to a settled one-hot selection. Account for dead time, sampling gaps, wrap and re-selection. | Verify board mapping and timing with independent traces. |
| #31 T-CFG-04 | Use explicit fixture limits, reject invalid bounds and keep observations independent of profile permissions. | Derive mechanism-specific limits. |
| #32 T-HW-02, T-REL-01 | Latch ambiguous selection, active motor, STEP or write gate as a failed controller-only run. Never report a write-capable sample. | Qualify idle levels and physical inhibition. |

Use constant state and one bounded update per supplied snapshot. Require
native and Thumb builds, timestamp and polarity regressions, both LLVM
gates and the host ABI check. No changes to the mounted or Flux paths.

### Source and timing contract

**Documented in source.** Compared these files against the pinned upstream
revision `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. All three matched.
Use the V4.1 branch of `mcu_board_init`, the V4 PC pin map and BUS_IBMPC
only. V4 Slim and Shugart assignments are outside this replay.

| Source and section | SHA-256 |
| --- | --- |
| `src/mcu/at32f4/board.c` lines 17–35, 63–66 and 136–144 | `e100615267ea5b0a799cd0cf83964a62a9ac416d2f851c64d10dd9a63983ebf0` |
| `src/mcu/at32f4/floppy.c` lines 12–33 | `2a8ca224a8b4614a08f7ed06ebce8970b21b9dc349142ee693f74791cd2cfb20` |
| `src/floppy.c` delay defaults, selection, motor and falling INDEX interrupt at lines 49–56, 219–247, 257–281 and 661–662 | `85eb55f393c19bffe42be7e9280b1efb653b8e04c33cc6ad8e4066b6a56c74c3` |

| Active-low observation | Controller pins | Interpretation |
| --- | --- | --- |
| Select 0 / 1 | PA4 / PB9 | Physical connector, independent of logical A/B |
| Motor 0 / 1 | PA3 / PA1 | Either active ends the controller-only run |
| STEP / WRITE GATE | PB6 / PB7 | Either active ends the run |
| TRACK0 / write protect / INDEX | PB4 / PB3 / PB10 | Only for one continuously selected, settled connector |

The [monitor](../../../mountweazle/crates/drive-sim/src/sampling.rs)
accepts one coherent pair of port levels per timestamp. It discards edge
history on deselection. A low first INDEX observation cannot start a
pulse. Measure pulse width between observed falling and rising edges and
period between observed falling edges. No interpolation or attribution to
an unselected unit. The board enable remains inhibited even with WP clear.
This harness cannot infer drive presence or authorize a write.

### Replay and verification

From `mountweazle/crates/drive-sim`, run the
[offline reader](../../../mountweazle/crates/drive-sim/examples/controller_trace.rs)
with minimum deselection, minimum selection settling and maximum sample
gap, all in microseconds. The numbers below are synthetic test inputs.

```sh
python3 - <<'PY' | cargo run --frozen --example controller_trace -- 5 10 250000
import struct, sys
for time, low_a, low_b in [(0,0,0), (5,16,0), (15,16,0), (20,16,1024),
                           (32,16,0), (200020,16,1024), (200025,0,0),
                           (200030,0,0), (200035,0,512), (200045,0,536),
                           (200046,0,0), (200051,0,0)]:
    sys.stdout.buffer.write(struct.pack('<IHH', time, 65535 ^ low_a, 65535 ^ low_b))
PY
```

Each eight-byte little-endian record holds a wrapping 32-bit microsecond
timestamp and two 16-bit **levels** (A then B). The example inverts its
assertion masks to produce these levels. Start and end deselected. Require
exit status zero and the final completion line before using any output.
A complete idle-only capture can have zero settled samples. Report that
as idle evidence only. Reject duplicate timestamps, gaps over the limit,
and deltas of at least half a counter range. The capture source must
guarantee monotonic time, coherent samples and no unobserved full wraps.
Timing is relative to the first observed level change. A sample stream
can miss activity between observations, so choosing a large gap for a
sparse synthetic trace cannot establish physical pulse widths or safety.

**Measured offline on 88098ed plus local harness.** The example returned
12 records, four settled connector 0 observations and one on connector 1.
It measured 12 µs low and a 200,000 µs period. Empty, truncated, active
gate and selected-at-end inputs all returned errors. The
[regressions](../../../mountweazle/crates/drive-sim/tests/simulation/sampling.rs)
also cover wrap during a pulse, overlapping selects, direct switching,
stale edge rejection, clock faults and the write veto at the linked C ABI.

The same five quality modes as the integration package passed. Native
debug and release each passed 98 tests. The reader test and 15 linked
scenarios passed separately. LLVM covered 110/110 lines and 42/42 branch
outcomes in sampling.rs. The whole simulator reached 1,324/1,331 lines
and 385/400 branch outcomes without changing the gate. Valgrind and
AddressSanitizer passed on the simulator suite. Rust 1.100.1 Thumb
release layout constants give 64 bytes for Monitor including its limits,
8 for Snapshot, 12 for Timing and 48 for Sample. No firmware linkage,
new peripherals, target allocation, DMA or hardware operation. Stack,
sampling cadence, board levels, signal integrity and timing accuracy
remain unmeasured. An independently reviewed acquisition path and
separate bench authorization are still required.

## Guarded SRAM acquisition

Entry is [5fff637](https://github.com/Jaegermeiste/mountweazle-firmware/commit/5fff6370d330ec4ce734cf0de53a382eaa27d82d).
Use the controller-only contract above, ADR-002/009/017 and EXP-09/11.

| Issue | Offline acceptance | Remaining evidence |
| --- | --- | --- |
| #30 T-DRV-05/06 | Run linked Thumb code on synthetic registers. Require bounded, bracketed, timestamped records across timer wrap and independent Rust replay. | Measure real timing and compare to an external reference. |
| #31 T-CFG-04 | Reject other clocks and inactive GPIO clocks. Do not infer a drive profile. | Qualify the physical setup independently. |
| #32 T-HW-02, T-REL-01 | Refuse active outputs, torn reads, damaged guards, incomplete or stale captures. Restrict writes to private SRAM and temporary counter controls. | Separate physical loader, identity and reset review. |

Stay inside the small SRAM window. No board connection, USB service,
firmware installation, GPIO writes, DMA or live debugger commands.

### Acquisition contract and limits

The [Thumb fixture](../../../mountweazle/probes/drive-sampling/capture.c)
accepts **only an idle, disconnected controller**. The host replay model
supplies masked interrupts, the private vector base, a clean mailbox,
a nonzero run tag and the stack pointer. Both GPIO clocks must already
be enabled. The stock 216 MHz configuration check uses the observed
`0xa869e40a` from [M1 readiness](M1_BENCH_READINESS.md). This check
cannot measure the crystal frequency or prove board identity.

Use the V4.1 mapping above. The pinned [ArteryTek library](reference-manifest.json)
v2.2.3, revision `ff2e35beda7d96421754dc7c990cc53cd9e50fc9`, matched
SHA-256 `68f95686a98f707f783b01e5a7f9f7f141c1bba424edbafc3024cea1471a4299`.
Reviewed AT32F403A GPIOA/B base addresses in `at32f403a_407.h`, input data
offset in the GPIO driver, APB2 clock enables in the CRM driver and the
DWT cycle counter and CoreDebug trace fields in `core_cm4.h`. The counter
ownership follows the [isolated M1 control](../../../mountweazle/probes/journal-sram/cycle_probe.rs).

| Region | Allocation | Guard |
| --- | ---: | --- |
| 0x20022000–0x20025FFF | 16 KiB maximum | 128 vectors, bound image digest and full word readback |
| 0x20026000–0x2002681B | 2,076 bytes | Header and tail markers around 256 eight-byte snapshots |
| 0x20027000–0x20027FFF | 4 KiB | First word reserved as stack canary, initial MSP 0x20028000 |

The [staging and evidence checks](../../../mountweazle/probes/drive-sampling/acquisition.py)
construct all addresses before writing. The model takes its reference digest
from the local build. It compares all words in a second pass before execution.
An error stops the operation without retry. This does not authorize a binary
for physical loading. Existing M1 allowlists are unchanged.

The fixture uses absolute deadlines relative to a starting cycle count.
The synthetic schedule requests 256 samples at 20 µs intervals over 5.12 ms.
It allows up to 2 µs of lateness and a nonzero read bracket of at most
2 µs. Each poll loop has a separate 1,024-iteration ceiling. Time is the
bracket start rounded down to microseconds. Read A, B, B, A and compare
both pairs under the pin masks. Reject disagreement, any active selection,
motor, STEP or write gate and any failed clock recheck. No GPIO configuration
or timer peripheral changes. Restore temporary debug and counter controls
before publishing success. An already running counter continues uninterrupted.

The fixture folds each timestamp and level word into a rolling checksum
before storing the sample. It includes the run tag and worst read bracket.
The checksum detects accidental damage and provides no authentication.
A successful completion word is written last. Execution stops at the
breakpoint. The verifier rechecks the image, guard and two copies of the
mailbox, then checks completion, tag, count, checksum, timestamps and idle
signals before returning any records to the Rust reader.

### Offline acceptance results

Run from the repository root with the pinned emulator environment and
ARM compiler used by the linkage workflow.

```sh
python3 -B -W error mountweazle/probes/drive-sampling/test_acquisition.py -v
```

**Measured locally** on 5fff637 plus these changes using ARM GCC 14.2.1
and Unicorn 2.1.4. The [seven test groups](../../../mountweazle/probes/drive-sampling/test_acquisition.py)
passed. Both builds ran with a stopped and running counter across rollover.
All four nominal runs matched the independent 2,048-byte prediction and the
Rust reader reported zero settled samples on both connectors, as expected
with neither selected.

| Build | Image bytes including vectors | Deepest observed SRAM stack write | Local SHA-256 |
| --- | ---: | ---: | --- |
| -Os | 1,136 | 44 bytes | `203a006af3a95a774bef13955769fe9910daef863e587afe21515885d07be68c` |
| -O2 | 1,232 | 36 bytes | `1bf24dc8ecf4b3369740308ef3fe8e45ec4dc65bc84d5be751f64786ec6ba827` |

The replay excludes flash, makes the image read-only during execution
and checks data accesses against permitted ranges. Fault cases include
interrupted staging, stale metadata, masked-entry violations, damaged
guards, late and stalled clocks, denied tracing, restoration failure,
changing port levels and active outputs. The verifier rejected single-word
damage at each of the 519 mailbox positions and rejected inconsistent
cadence and levels even with a matching checksum. All five existing SRAM
window and ten CPU control tests also passed.

**Unverified on hardware.** Counter progress is synthetic. Double sampling
cannot rule out brief excursions or prove simultaneous capture. This run
provides no electrical, inrush, real latency, stack worst-case or reset
recovery qualification. The model does not operate a probe. A physical
session needs separate reviewed image binding, live identity and stock
checks, quiesced peripherals, bounded halt and independent recovery.
Do not infer drive readiness from an idle capture.

## Sampler binding and independent recovery

Offline review of the guarded acquisition at a4e8268. Keep the M1
maintenance image, reset guards and write permissions unchanged.

| Issue | Acceptance for this review | Outside this review |
| --- | --- | --- |
| #30 T-DRV-05/06 | Bind the reviewed binary, nonce, entry and bounded stop to the same emulated 256-record run. Reject fault-handler stops. | Real elapsed time and electrical timing. |
| #31 T-CFG-04 | Reject the reset-clock state, missing port clocks and active peripherals. | Choosing or operating a drive. |
| #32 T-HW-02, T-REL-01 | Require the reconstructed 919 bank and board identity. Exercise independent low-first recovery against the packet model including refusal cases. | Physical release or recovery authorization. |

### Review findings and offline evidence

The M1 maintenance launcher stops at the boot vector with peripheral
clocks off. That fails the sampler clock test. Conversely a halt in
running stock can leave DMA, USB, timers and interrupts active. Masking
interrupts alone cannot quiesce DMA. Neither entry is ready for physical
use. Prefer a dedicated reset-to-sampler clock and idle transition over
borrowing the live stock state. Qualify that transition separately,
including pin configuration and inactive output levels throughout.
Do not force a register match by cutting clocks to active peripherals.

The [offline checks](../../../mountweazle/probes/drive-sampling/binding.py)
use a synthetic quiet state with the stock 216 MHz configuration,
AHB 0x14, APB1 off, only GPIO A/B enabled on APB2, SysTick stopped,
three clear NVIC enable and pending words and inactive sampled outputs.
These are model inputs, not measured board values. The local -Os image
matched the independent 1,136-byte pin above. A different compiler
output must fail that pin. CI can substitute its build digest inside
the test only after checking the rejection. That exercises the model
without approving another binary.

Require the prepared vector, stack, masked privileged thread state and
full upload readback before release. A fault and normal completion share
the same breakpoint. Check thread mode, the exact breakpoint address
and opcode, stack bounds, unchanged history, clocks and guards, then
both copies of the report for the original nonce. The proposed 250 ms
host stop deadline is synthetic. The emulator stops before BKPT.
A different observed PC or a timeout requires separate diagnosis.
Never resume stock from the interrupted sampler context.

The [packet tests](../../../mountweazle/probes/drive-sampling/test_binding.py)
reconstruct the 919 bank from a synthetic stock backup plus operations
911–915 and 917–919. Two independent stock preflights check the UID,
controller, protection, running tick and full contents. A separate
session starts from a modeled halt. With either cold or warm history,
the existing recovery code checks three full copies before driving
RESET low first for 50 ms, then releases it once. It verifies reset
catch, unchanged history and the bank before and after stock resume.
The test counts requests with delays mocked. Both histories passed.
An earlier 918 bank, altered controller or identity registers and
corruption on each of the five comparisons stopped without retry.
A failure after resume cannot undo that resume.

Run the four additional tests from the root in the emulator environment.

```sh
PYTHONPATH=docs/mountweazle/engineering python3 -B mountweazle/probes/drive-sampling/test_binding.py -v
```

The four groups and 21 maintenance transfer tests passed locally. The
ARM and debugger simulations are separate. No physical transport,
deadline enforcement, target-specific clock transition or automatic
recovery was added. A future bench review needs the retained private
backups and UID, a fresh nonce, independent full comparisons, a verified
halt and separate approval for recovery. No drive or ribbon is needed.

## Reset to 216 MHz in isolation

Entry [ea087c7](https://github.com/Jaegermeiste/mountweazle-firmware/commit/ea087c73df393e81a52110c023398549f8fa80ec).
Same ADR-002/009/017 and EXP-09/11 boundaries as the acquisition review.
The scope is a masked Thumb entry in SRAM with modeled reset peripherals.
No physical launch, flash, pin configuration, drive connection or USB.

| Issue | Offline acceptance |
| --- | --- |
| #30 T-DRV-05/06 | Verify ordered ready, lock and switch handshakes including 20 executed NOPs. Compare the complete capture to the existing 216 MHz control. |
| #31 T-CFG-04 | Use only V4.1 with the modeled 8 MHz crystal. Reject inherited clocks, failed starts and incorrect readback. |
| #32 T-HW-02, T-REL-01 | Remain within the 16 KiB image window. Require quiet peripherals, input configuration and idle controls. Reject interrupted transitions without retry. Preserve the separate image pin and recovery checks. |

Verified the local hashes against the reference manifest for Artery
AT32F403A RM 2.06 §§4.1.5, 4.3.1–2, 4.3.14 and 6.3.1–2, DS 2.04
§5.3.8 table 31, firmware library 2.2.3 and board archive. See also
`src/mcu/at32f4/board.c` and `stm32.c` at entry. The manual and BSP
call the auto-step register CRM_MISC3 at offset 0x54. The stock header
names the same address RCC_MISC2. Avoid the unrelated offset 0x50.

### Reset-clock replay results

Run `python3 -B -W error mountweazle/probes/drive-sampling/test_reset_clock.py -v`
in the linkage emulator environment. The separate `MW_RESET_REPLAY` build
links [reset_clock.c](../../../mountweazle/probes/drive-sampling/reset_clock.c).
The existing direct-entry control retains both of its original hashes.
The initial replay conferred no physical image grant. See the qualification follow-up for the revised build.

With GCC 14.2.1 and Unicorn 2.1.4 the [model](../../../mountweazle/probes/drive-sampling/test_reset_clock.py)
observed the following local results. Stack extent is the deepest observed
write below the initial stack pointer in successful runs.

| Build | Bytes with vectors | Added bytes | Stack extent | Local SHA-256 |
| --- | ---: | ---: | ---: | --- |
| -Os | 1,728 | 592 | 80 | `d91cfef75d40b701cecf284cf60bdb8431a2fcb2f178bf24fd869e29f75129f6` |
| -O2 | 1,892 | 660 | 64 | `5b7e56b8f90f62d357367d72fa0a928e88a945f7f1f5344afbe75667342ed546` |

The replay starts on HICK with calibration preserved. It checks 16,384
stable crystal observations, locks the PLL, enables auto-step, requests
the switch, executes 20 NOPs before polling and clears auto-step after
confirmation. Decoding 0xA869E40A gives 8 MHz × 27 with AHB /1 and both
APBs /2. Only the two GPIO port clocks are then enabled. The memory hooks
reject other peripheral writes except the existing trace counter controls.
USB, DMA, drive outputs and interrupt service remain unused.

Both builds completed with cold history on the first allowed poll and
warm history on the last (4,096). Each produced the same 2,048 record
bytes as its control across counter rollover. Per build, 16 entry cases,
17 transition failures and five idle or capture faults refused evidence.
The inherited debug bit from the original control correctly blocked the
first replay. Reset fixtures now explicitly clear it and test rejection
when present. A failed transition can leave clocks partially switched.
Stop at the breakpoint for independent recovery. Do not retry or resume
the sampler in place.

Timing and register responses are synthetic. Poll counts do not establish
a physical oscillator timeout, a measured 216 MHz clock or a bound if
the bus stalls. GPIO configuration and level checks cannot prove electrical
inactivity between reads. PB3/PB4 retain debug functions. Ignore their
drive interpretation. A separate reset-entry binding must verify the
halted reset context, executable identity, independent watchdog or host
timeout strategy and recovery before any physical trial. The existing
216 MHz entry gate remains unchanged.

## Integrated reset-halt and recovery rehearsal

Entry [017a46e](https://github.com/Jaegermeiste/mountweazle-firmware/commit/017a46e5b0f2b9612773e79703a90e1ef11da930).
Same V4.1 references, ADR-002/009/017 and EXP-09/11 as the isolated
transition. Limit this package to the packet model and Unicorn. Keep
the direct sampler pin, M1 transfer limits and physical permissions intact.

| Issue | Offline acceptance |
| --- | --- |
| #30 T-DRV-05/06 | Carry the staged image and fresh request into execution without restaging. Accept records only at the expected stop within the modeled deadline and after independent stock verification. |
| #31 T-CFG-04 | Distinguish reset entry from the 216 MHz exit. Bind cold and warm histories and reject the direct-entry binary. |
| #32 T-HW-02, T-REL-01 | Check stock, identity, exact reset catch, full 919 bank, bounded packet writes, core register readback and all 224 KiB of staged SRAM. Exercise low-first recovery in a new session on the same simulated target. Reject interrupted transfers, unexpected state and recovery mismatches without retry. |

### Joined packet and ARM results

Run from the root with the linkage emulator and compiler.

```sh
PYTHONPATH=docs/mountweazle/engineering python3 -B -W error mountweazle/probes/drive-sampling/test_reset_binding.py -v
```

The [integrated test](../../../mountweazle/probes/drive-sampling/test_reset_binding.py)
keeps one synthetic board through both sessions. The
[offline verifier](../../../mountweazle/probes/drive-sampling/binding.py)
uses the corrected 1,748-byte reset image hash in the qualification follow-up. The 1,136-byte direct image
is ineligible for reset entry. If CI builds different bytes it must
demonstrate rejection under the local pin before substituting its own
digest within the test. This grants no physical image approval.

| Phase | Evidence required |
| --- | --- |
| Launch | Running stock comparison, low-first pulse, first caught status, exact stock PC and MSP, unchanged cold or warm flags, controller and second full 919 comparison |
| Placement | Untouched zero boot flag, one image, 2,076-byte mailbox and stack guard. Compare all 224 KiB, including gaps. Recheck the catch before clearing it. |
| Entry | Masked privileged Thumb thread, reset clocks, exact PC, MSP and VTOR. Unicorn imports the verified 24 KiB window without restaging the image or replacing the nonce. |
| Capture | Model the transition and require the exact breakpoint within 250 modeled milliseconds. Check the 216 MHz state, idle controls, bounds and matching records twice. Keep the result pending. |
| Recovery | Bind a new session before recovery. Require three full comparisons before a low-first reset, two around stock resume, stable reset history and the same reconstructed bank before returning records. |

Both histories delivered 256 records (2,048 bytes) identical to the idle
prediction after seven complete bank comparisons and two low-first
pulses each. A regression case reproduced an ambiguity in the generic
session label. Disconnecting the launch model also reports stock verified.
The new check rejects that session and requires the fresh session's own
stock reset observation. M1 transport behavior is unchanged.

The ten groups cover missed or wrong reset catches, DMA, stale
history, an interrupted word transfer, adjacent memory damage, a stale
nonce, wrong clocks, lost lock, an instruction limit before the stop,
a late halt and corruption before reset or after resume. A missing
halt blocks recovery. A known late halt permits a separate modeled
recovery without returning records. A post-resume discrepancy discards
the result even though stock has already resumed.

Local results with GCC 14.2.1 and Unicorn 2.1.4 were 103 passing
sampler, controller, SRAM, maintenance, qualification and recovery tests
plus 40 readability tests. Both compiler profiles retained the prior
hashes and stack observations. No target instructions or storage were
added by the integration.

The [simulated probe](../../../mountweazle/probes/drive-sampling/simulated_transfer.py)
checks each packet against the three prepared regions. Each successful
run transfers 3,828 bytes in blocks of at most 14 words without crossing
1 KiB boundaries. It verifies VTOR, PRIMASK, MSP, inherited Thumb state and
PC before entering the emulator. The tests refused an oversized block,
a window crossing, a flash address, a partial acknowledgement and a
wrong PC. Corruption just below the image failed the full SRAM comparison.

**Boundary for a future bench review.** The M1 transfer limit is exclusive
at 0x20026000, exactly where the sampler mailbox starts. The stack guard
is at 0x20027000. Only the synthetic probe accepts those sampler packets.
The register handoff to Unicorn, breakpoint observation and elapsed times
remain modeled. No physical adapter, wall-clock enforcement or automatic
recovery was added. Review the sampler-specific transfer permissions,
host stop deadline and failure procedure before any live implementation.
Keep M1 permissions unchanged and obtain separate bench authorization.

## Guarded sampler adapter

Entry [c8f23c0](https://github.com/Jaegermeiste/mountweazle-firmware/commit/c8f23c0317b116028c0bd6c753b5b798f342ecec).
Private adapter development only. Keep ADR-002/009/017 and EXP-09/11,
the reset replay reference set and the pinned Cortex-M4 DUI 0553B
exception model. No device discovery, live access, flash operations,
automatic reset on failure or change to maintenance transfer permissions.

| Issue | Offline acceptance |
| --- | --- |
| #30 T-DRV-05/06 | One monotonic 250 ms acceptance window covers release through halt observation, including HID I/O. Reject late, missing or unexpected stops. |
| #31 T-CFG-04 | Verify the retained 919 bank and V4.1 identity, require exact reset state and the pinned reset sampler alone. |
| #32 T-HW-02, T-REL-01 | Require an exact single-use halted approval, fixed image, mailbox and guard writes, full SRAM comparison and independent recovery before delivering records. Exercise through synthetic HID and Thumb execution. |

### Transfer permissions and time limits

The [private adapter](../../../mountweazle/probes/drive-sampling/sampler_adapter.py)
uses the existing exclusive 65-byte Treedix HID transport. It has no
discovery or command line. The operator must identify the V4.1 board,
probe path, backup pair, recovery artifact and expected reset history
independently. The “919 bank” means the full 256 KiB flash contents
expected after operation 919, the last approved persistent write. Rebuild
the expected bytes from the pristine stock backups and operations 911–915
and 917–919. This preserves stock firmware and accounts for test settings,
journal events and the synthetic crash archive. Read-only observations
do not advance the reference. Never substitute a new device dump.
The local reset image is pinned by SHA-256 and exact length. No caller
selects an address, register, payload, alternate program or timeout.

| SRAM object | Start | Last byte | Bytes |
| --- | --- | --- | ---: |
| Thumb image and vectors | 0x20022000 | 0x200226D3 | 1,748 |
| Empty report with fresh nonce | 0x20026000 | 0x2002681B | 2,076 |
| Stack canary | 0x20027000 | 0x20027003 | 4 |

The separate placement loop handles only these 3,828 bytes, respects
the 14-word and 1 KiB packet limits and never extends M1's allowlist.
The complete 224 KiB comparison checks untouched memory before launch.
After the breakpoint only the report and descending stack above the
canary may differ. VTOR, masked thread state, stack and PC are checked
before the only release. The image has no USB service or flash writes.

Normal HID operations retain the two-second wait per operation. A
single 250 ms monotonic budget starts before sending the release packets.
The [Windows binding](maintenance_windows.py) takes the smaller remaining
wait before each overlapped wait, checks time again after completion
and rejects a late success. The budget ends on observing the halted
core. It does not include subsequent SRAM readback. As described in
[Microsoft's CancelIoEx documentation](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-cancelioex),
cancellation can race completion. Keep request storage alive until the
kernel finishes. Cleanup can exceed 250 ms. This is an acceptance limit,
not an independent watchdog or a guarantee that execution has stopped.

### Supervision and recovery boundary

1. No hardware operation on this simulation branch. Before a future
   authorized run, verify the direct probe, isolated controller, pristine
   backups, expected identity, reset history and two independent read-only
   full comparisons. Keep the GW data cable, drives and ribbon disconnected.
2. Launch needs permission for one low-first pin reset. Verify the bank
   while running and halted. Require explicit approval of the same halted
   proposal within 90 seconds. Recheck the bank before placement. Refusal
   leaves the target halted. Do not automatically resume it.
3. The normal breakpoint leaves the board halted and closes the transport.
   Keep the pending object in the supervising process. No records are
   exported yet. A separate recovery decision opens a fresh session on
   the same path. Require the same board, bank, first halted state, PC,
   stack, xPSR, image, report and history. Three complete comparisons
   precede one low-first recovery reset. Two more surround stock resume.
   Only then may the 2,048 record bytes be returned and saved.
4. Any mismatch, missing stop, timeout or lost supervising process ends
   this path. Keep power and wiring unchanged for independent diagnosis.
   Do not retry, assume a halt, force a reset or restore flash. Keep
   evidence folders private. They can contain the UID and bank contents.

### Offline adapter results

Run `PYTHONPATH=docs/mountweazle/engineering python3 -B -W error mountweazle/probes/drive-sampling/test_sampler_adapter.py -v`
from the root in the linkage emulator environment. The
[18 adapter cases](../../../mountweazle/probes/drive-sampling/test_sampler_adapter.py)
passed on the pinned local build, including a warm run through the real
report framing with fake Windows functions. A different compiler output
must first fail the real pin before test-only substitution. The cold run
used eight bank comparisons in total, two pulses and one stock resume.
Injected faults included an altered third bank read, short acknowledgement,
wrong PC, exception stop, stack spill, missing or late halt, a valid but
different capture and cancellation during a pending operation.

The local run passed 131 sampler, ARM, recovery and Windows tests plus
40 readability tests. The existing image hashes and stack observations
are unchanged. The new code is host-side only. Physical breakpoint PC,
HID response time, oscillator start, actual idle levels, electrical safety
and independent recovery on this image remain unqualified.

## Controller-only qualification follow-up (#30–32)

The first separately authorized V4.1 run of the original 1,728-byte
image stopped at its breakpoint with clock fault 3 before enabling
GPIO clocks. The configuration was 0xA869E40A, CRM_MISC3 was 0x4D
and the sample count was zero. The guards, SRAM image and 919 bank
matched. Independent recovery verified five bank comparisons and stock
execution. No samples from that attempt qualify.

Verified the pinned Artery RM 2.06 and BSP 2.2.3 digests. Both the
AT32F403A [RM 2.07 §4.3.14](https://www.arterychip.com/download/RM/RM_AT32F403A_407_V2.07_EN.pdf#page=74)
and RM 2.06 reserve bit 6. Neither explains why it read high.
Replaying the original image with just that readback difference reproduced
the fault. The corrected image accepts only 0x0D or 0x4D after the PLL
switch and auto-step disable. Reset still requires 0x0D and auto-step
enable requires 0x3D. Neither write changes. The model exercises both
post-switch observations, rejects inherited 0x4D and rejects changes to
auto-step, the dividers, USB selection and adjacent reserved bit 7.

The next detached trial used the 1,736-byte image
`311e0e6dd02c550eb2bfb102fc34ed3d262b7e7f977280f99680b3b28d2d4eae`.
It reached GPIO clock enable with CRM_MISC3 still at 0x4D, then
stopped with the same general fault code and no samples. The four
configuration words, read twice at the halt, were 0x44444444, 0x88844444,
0x44484444 and 0x44444444 in A-low, A-high, B-low, B-high order.
All six NVIC enable and pending words were zero. The four differences
from the generic reset table in RM 2.07 §§6.3.1–2 are PA13–15 and PB4.
The [debug chapter on page 518](https://www.arterychip.com/download/RM/RM_AT32F403A_407_V2.07_EN.pdf#page=518)
describes their internal pulls. The observed mode fields show pulled
inputs, without establishing the polarity of each pull by measurement.

With the observed configuration, masked input levels and post-switch
readback, ARM replay reproduced the second stop. The revised fixture
requires the exact four words, including the debug pins. It never
writes GPIO or changes the debug mux. The emulator independently derives
the expected configuration from pin numbers. Both builds reject the old
all-floating assumption and injected output modes. PB3 and PB4 remain
unsuitable for interpreting drive behavior in this setup.

The updated reset images add 20 bytes each over the original builds.
Stack observations remain 80 and 64 bytes respectively. The earlier
table records the superseded builds. Only the -Os image is pinned for
the Windows adapter.

| Build | Bytes | SHA-256 |
| --- | ---: | --- |
| -Os | 1,748 | `2f3e18c0f608e9582d808756c847e27f76437d7c6967b0ea3152d04f2084cc59` |
| -O2 | 1,912 | `e28b7a51b1dd7f153c38266854a6b85199ae76144fa2c9bd09e3e10cff10e8b3` |

The two unsuccessful attempts each ended with an independent recovery
and five matching full-bank comparisons. No captured records were
released from either attempt. Neither was automatically replayed.

The controller-only package used a detached checkout of
[843fcf7](https://github.com/Jaegermeiste/mountweazle-firmware/commit/843fcf7b08b82abee27111a24c25755c6c3d559e)
with the reviewed local corrections. It retained the M1 maintenance
limits and used the private sampler adapter. The bench had external
power and direct four-wire debug access. GW USB, drives and ribbon
remained disconnected. The final local suite passed 45 sampler tests
and 88 related controller, SRAM, maintenance and recovery tests.

### Corrected controller-only result

The final -Os run passed. Both fresh preflights (48.17 and 48.16 s)
matched the reconstructed 256 KiB bank 919. Reset history remained
0x1C000000. The supervisor verified all three placement regions and
the surrounding SRAM. The host observed the breakpoint in 63.98 ms
against a 250 ms limit including HID transport. A fresh session
reconfirmed the halt, image and report. Three more 919 comparisons
preceded the recovery reset and two surrounded stock resume. All ten
full comparisons across preflight, launch and recovery passed. Neither
firmware nor data flash was written.

After stock verification, independent decoding of the 2,048 private
record bytes found 256 timestamped samples from 20 to 5,120 µs, with
255 successive differences of 20 µs. All masked A and B readings were
0x001A and 0x06D8. The select, motor, STEP and WRITE GATE lines were
inactive at the sample points. This is one warm run with the 216 MHz
clock configuration. Timestamps use the processor cycle counter and
integer microseconds. They cannot establish sub-microsecond jitter,
absolute clock accuracy or signal levels between samples. No connected
drive, spindle, head motion, write protection or media behavior was
qualified. Keep physical drive trials separate.

## Select-only handoff in ARM emulation

Entry 061b780. Use the same V4.1 PC-bus map, reset profile and timing
contract as the controller-only capture. ADR-002/009/017, EXP-09/11.
Exercise the decoded select handoff from Thumb to the Rust trace reader.
No bench actions, drive attachment or expanded loader permission.

| Issue | Offline acceptance | Still needs hardware |
| --- | --- | --- |
| #30 T-SYS-02, T-DRV-06 | Observe PA4, idle, PB9 and idle in order, with one-hot feedback and settled samples for both connectors. | Correlate GPIO timing with role and mechanism response. |
| #31 T-CFG-04 | Use fixed V4.1 and PC-bus assumptions. Refuse other inherited modes. Keep evidence separate from drive profiles. | Confirm the intended cable, drive selection and mechanism limits. |
| #32 T-HW-02, T-REL-01 | Preload released levels. Reject motor, STEP, gate, feedback and timing faults. Release selects on ordinary failure exits. Prove the physical loader rejects this build. | Review output modes, asynchronous shutdown and open WRITE ENABLE before enabling outputs. |

Build the private replay with `test_selection.py` in the sampler test
environment. Both optimization levels use the 216 MHz reset model.
Only the replay preloads PA4 and PB9 high before enabling outputs.
The other control pins stay inputs. Each transition follows a clean
sample. A low level selects the corresponding ribbon position.

| Records (inclusive) | Feedback |
| --- | --- |
| 0–31 | Neither |
| 32–95 | PA4 only (pin 14) |
| 96–127 | Neither |
| 128–191 | PB9 only (pin 12) |
| 192–255 | Neither |

The 32 intervening samples represent 640 µs at the nominal cadence.
The Rust trace reader with synthetic limits `600 10 22` accepted 63
settled samples per connector. Both images used 80 bytes of observed
stack in emulation. The physical adapter rejected the 2,332-byte
`-Os` and 2,476-byte `-O2` images. The pinned 1,748-byte passive
image and its idle-only verification are unchanged.

Each build rejected 24 injected cases. Ten faults during each selection
covered clock loss, guard damage, missing feedback, inconsistent samples,
a frozen counter, both motor lines, STEP, write gate and overlapping
selection. The other four covered stuck feedback at either release,
a missing preload and unexpected input configuration. The model checks
latch release and return to inputs after ordinary aborts. A stuck
external line can still remain low.

Before any output trial, review the circuit and qualify shutdown if an
exception or halt interrupts selection. This replay assumes synchronous
GPIO feedback and cannot establish physical propagation delays, electrical
inhibition or mechanical timing. Keep this variant out of the live loader.

## Interrupted selection and electrical inhibition

Starting at 2974768 on the M2 simulation branch. Retain ADR-002/009/017,
EXP-09/11, the isolated 16 KiB image, 256-byte observed stack limit,
fixed V4.1 profile and passive-only physical adapter. Refer to the
pinned V4.1 GW_V41_231112 sheet 1 and BOM, AT32F403A RM 2.06 §6.3,
and Arm DUI 0553B §2.3 (exception entry). No live output permission.

| Issue | Offline acceptance | Still needs hardware |
| --- | --- | --- |
| #30 T-DRV-06 | Interrupt both selections and the intervening idle interval. No subsequent selection or accepted record set. | Check both select commands and GPIO samples. |
| #31 T-CFG-04 | Preserve the sole reviewed pin mapping and idle-only loader. | Identify the fitted buffers and cable termination. |
| #32 T-HW-02, T-REL-01 | Bound vector cleanup without stack use. Model a stopped core separately. Trace the independent write inhibit. | Demonstrate fail-safe release without relying on CPU execution. |

### Exception entry and interrupted capture

The earlier vector stopped at a breakpoint and could leave PA4 or PB9
low. Only the selection replay now routes exceptions to a terminal Thumb
handler. Ordinary completion still uses the breakpoint. The handler sets
the two output latches high with GPIOA and GPIOB SCR writes (§6.3.5),
issues a data synchronization barrier, marks the report interrupted
(state 10), issues a second barrier and branches to itself. The host must
discard the report. The marker says nothing about connector voltage.

Both disassemblies show the PA4 store at instruction 4, PB9 at 6 and
the first barrier at 7. There are no data loads, stack accesses, calls,
exception returns or peripheral retries. Instruction counts start at
the first handler instruction. They exclude exception entry and cannot
bound bus stalls, external propagation or elapsed time on silicon.

Run `test_selection.py` with the same emulator as the reset-clock tests.
It interrupts the actual compiled loop at the count stores and dispatches
through the image's vector table. Cases **per optimization level** follow.

| Injection | Cases | Observed result |
| --- | ---: | --- |
| NMI or HardFault at counts 31/32, 95/96, 127/128 and 191/192 | 16 | Both latches released, report rejected, no further selection. |
| NMI after each of the first 12 HardFault instructions on either selected connector | 24 | Repeating the shutdown sequence was safe even between the two stores. |
| CPU stopped on either selection | 2 | Active until modeled watchdog reset. No report accepted. |
| Selected port ignores the release store | 2 | Active despite the marker until modeled reset. No report accepted. |

The model reserves an aligned 32-byte basic frame per entry and sets
IPSR and EXC_RETURN. It assumes successful entry, without FP stacking,
and omits frame contents because the routine never reads or unstacks
them. The observed ordinary peaks were 80 bytes (-Os) and 64 bytes (-O2). The modeled
bounds are 112 bytes for one frame and 144 bytes for two, leaving at
least 112 bytes of the 256-byte test budget. Overflows, corrupt vectors,
failed stacking and a stopped bus remain outside this result.

| Thumb build | Previous bytes | Current bytes | Remaining of 16 KiB |
| --- | ---: | ---: | ---: |
| -Os | 2,332 | 2,620 | 13,764 |
| -O2 | 2,476 | 2,796 | 13,588 |

The select fixture now owns the independent watchdog. No extra mailbox,
static data, heap, general-purpose timers, DMA, USB resources or flash
storage. The actual loader rejected both images. Its 1,748-byte idle
image retained SHA-256
`2f3e18c0f608e9582d808756c847e27f76437d7c6967b0ea3152d04f2084cc59`.

### V4.1 electrical inhibition review

Trace from U2 to J1 on the pinned GW_V41_231112 schematic (sheet 1,
2023-03-24) and BOM. Pin numbers are at the controller, ahead of any
cable twist. The symbols and BOM specify 74LS07 for U3/U4, although
the decoupling caption says 74HC07. Verify fitted parts before relying
on a particular electrical limit. The [TI LS07 description](https://www.ti.com/product/SN74LS07)
identifies non-inverting open-collector outputs. The board's 10 kΩ
pull-ups R11–R22 bias the **inputs** of the buffers. Releasing a sink
does not establish the voltage on the cable side.

| Control | Path | Effect of open WRITE ENABLE |
| --- | --- | --- |
| Select 0 / 1 | PA4 via U3 13→12 to J1-14, PB9 via U3 11→10 to J1-12 | Neither select is interrupted. |
| Motor 0 / 1 | PA3 via U3 to J1-10, PA1 via U4 to J1-16 | Both paths remain connected. |
| STEP / write data | PB6 via U4 to J1-20, PA2 via U4 to J1-22 | Both paths remain connected. |
| Write gate | PB7 via U4 13→12 to WGO (J2-6), jumper to WGI (J2-4), then J1-24 | Breaks the controller's sink path. No board pull-up is shown on WGI. |
| Write protect | J1-28 via WPROT to PB3 with R8 pull-up | A separate input. No hardware interlock between PB3 and the select lines. |

**Decision for #32.** Follow the [M2 read-only qualification policy](../TEST_PLAN.md#m2-read-only-qualification-and-write-safety).
Visually confirm WRITE ENABLE is open. No routing or continuity measurement
is required. The open link interrupts the controller sink path only.
Record what the controller and drive actually report. Brief activity at
the connector remains unverified. The current active images remain
excluded from the physical loader.

### Independent watchdog in the selection model

| Watchdog follow-up | Offline acceptance | Still needs hardware |
| --- | --- | --- |
| #30/#32 T-DRV-06, T-REL-01 | Require an independent unpaused watchdog before output. Exercise expiry with no more CPU instructions on either select. Reject prior watchdog reset. | Verify the clock handshake, expiry, GPIO levels and subsequent boot independently. |

Both the passive retention control and simulated selection image arm WDT. See AT32F403A RM 2.06
§§4.2.1, 6.3, 16 and DEBUG WDT_PAUSE (p. 522), DS 2.04 table 30, and
the pinned BSP 2.2.3 WDT command definitions. The fixture requires
reset settings, WDT_PAUSE clear and no prior WDT reset. It enables LICK,
requires readiness before starting WDT, sets reload to 511 with
the reset divider of four, waits for synchronization and confirms the
value. Both waits have finite poll limits. It reloads once and closes
configuration access before enabling outputs. No later path feeds it,
including the normal breakpoint. The simulated watchdog remains armed
on success. That changes the recovery contract relative to the passive
sampler and rules out using its live recovery procedure here.

At 30–60 kHz, 2,048 LICK pulses represent about 34.1–68.3 ms from
reload. The data sheet calls this frequency range characterized.
The nominal 5.12 ms capture fits that arithmetic. The emulator steps
oscillator pulses explicitly, independently of DWT. It checks only
the modeled GPIO reset and history effects. It cannot prove the reload
command reached silicon, establish the clock handshake on the board,
account for worst-case startup stalls or measure time to connector
release. No stock code runs in this simulation.

Both builds rejected eight startup faults, including a paused watchdog,
stale divider or reload, pending synchronization, prior watchdog reset,
missing clock, stuck update and inconsistent readback. While executing,
the model aborted on a new pause setting or loss of clock readiness on
either connector. After a halt or dropped release, both port mode words
returned to inputs at pulse 2,048. A fresh simulated launch rejected the
resulting reset history. A stopped CPU with WDT_PAUSE subsequently set
still held the selection after 4,096 pulses. A stopped watchdog clock
or an external short can also defeat this backstop.

**Physical gate remains closed.** Check the uninterrupted watchdog path,
debugger behavior, GPIO release and any subsequent stock reassertion
before relying on a reset. This is a separate recovery design and
requires its own controller-only qualification before attaching drives.

## Watchdog recovery and connector observation

Entry 89bcc3b. M2 simulation only, ADR-002/009/017, EXP-09/11.
Use the private 16 KiB selection replay with the 256-byte stack limit,
the synthetic 919 bank, pinned GW_V41_231112 and AT32F403A RM 2.06
§§4.2.1, 6.3 and 16. No changes to the physical adapter or its allowlist.

| Issue | Offline acceptance | Still needs hardware |
| --- | --- | --- |
| #30 T-DRV-06 | Join interrupted Thumb execution on either connector to reset and fresh verification. Reject reassertion through the observation window. | Record controller commands and GPIO samples for select, motor, STEP and write gate. |
| #31 T-CFG-04 | Keep controller pin numbers distinct from logical drives. Test both allowed histories. | Confirm board markings, cable and drive configuration. |
| #32 T-REL-01, T-HW-02 | Verify running stock independently. Reject incomplete evidence, lost reset, changed bank or unsafe lines without replay. | Correlate watchdog expiry, reset history, stock startup and sampled release. |

### Stock recovery after independent expiry

`test_watchdog_recovery.py` joins the compiled selection loop, independent
clock model, stock GPIO helper and two in-memory CMSIS-DAP sessions.
There is no hardware transport, new loader digest or automatic retry.
The selection images are unchanged. The additional code runs only on the
host or in a separate emulator. It adds no target storage, stack or
peripheral allocation.

1. Interrupt after count 32 (PA4) or 128 (PB9). Check the active latch
   and mode. At 2,047 pulses reject recovery. At 2,048 require expiry,
   both mode words back at input and the WDT cause added to the original
   cold or warm history. A stopped LICK source must prevent modeled expiry.
2. Rebuild just `gpio_configure_pin` from `src/mcu/at32f4/stm32.c`
   for Cortex-M4 at -Os. Run the Thumb helper with the ordered V4.1 pin
   list and inactive output mode. Verify the atomic high preload before
   each mode write on all twelve outputs. Reject inherited output mode,
   missing preload, unexpected writes, failure to return or stack drift.
3. Model running stock with debugger enabled, reset catch clear and one
   unread reset indication. Require the first status and preserve it
   before another read consumes the indication. Require exact history
   0x2C000000 or 0x3C000000 according to entry, correct identity, locked
   controller, stock clock/vector table, moving tick, enabled GPIO clocks
   and inactive controls. Repeat state checks around a full synthetic
   256 KiB comparison with the expected operation 919 image.
4. Only then disable debug on the running model. Check stock and the full
   bank again. Disconnect and open a new session for the third comparison.
   Reject another reset, a missed reset, unstable state or a changed byte.
   Never issue a pin command, halt, resume, memory write or sampler retry.
   Recovery returns no capture, even when a completion marker survives.

The two builds, two starting histories and two interrupted positions give
eight primary cases. Both builds also recover after NMI, HardFault and
normal termination with the watchdog still armed. Negative cases cover
each bank comparison, a changed line during the first read, stalled tick,
lost clock, debugger pause, malformed reset state and startup failures.

The harness uses the mapping in `src/mcu/at32f4/board.c` and the mode
and initialization order in `src/mcu/at32f4/floppy.c` and `src/floppy.c`
at 89bcc3b. It supplies the arguments and models the remaining startup
registers. It cannot establish what a particular installed bootloader
executes, whether a live debugger consumes the reset indication early,
or whether a connector briefly goes active during startup. A mismatch
requires a separate diagnosis. Never change the accepted flags to make
an ambiguous restart look successful.

### Synthetic connector regression

The masks below describe the offline trace fixture. Its eight simulated
channels and timing bounds impose no equipment or capture requirement on
the bench.

| Capture bit | Signal at the controller | Evidence |
| --- | --- | --- |
| 0 | J1-10 motor 0 | Inactive throughout |
| 1 | J1-12 select 1 | Second selection only |
| 2 | J1-14 select 0 | First selection only |
| 3 | J1-16 motor 1 | Inactive throughout |
| 4 | J1-20 STEP | Inactive throughout |
| 5 | J1-22 write data | Inactive throughout |
| 6 | J1-24 write gate, drive side of open link | Inactive throughout |
| 7 | NRST, modeled | One reset interval |

The synthetic fixture represents simultaneous line states at J1 and NRST.
The physical board has separate WGI and WGO nodes with WRITE ENABLE open.

`connector_trace.screen` checks synthetic, merged spans in integer ns.
An input is a tuple of contiguous half-open intervals from zero, each
with an eight-bit high-level mask in the order above. Reject acquisition
gaps, clipping, uncertain logic levels and unverified channel mappings
before normalization. Do not debounce, interpolate gaps or discard narrow
pulses. This screen has no hardware driver or file importer.

For the synthetic inputs only, the screen checks at least 500 µs of
initial idle. For the J1-12 case it expects a 1,280 µs J1-14 selection
and 640 µs idle, each within ±10 µs. Reset and release must occur within
70 ms of the first selection. The reset pulse spans 20 µs to 1 ms with
at least one second of idle afterward. The regression rejects wrong or
overlapping selections and a simulated 100 ns reassertion. These values
are model assumptions. They establish no physical transient bound.

For hardware preparation use the [bench checklist](M2_EXIT_REVIEW.md#next-bench-session).

## Independently timed spindles

Entry 509be28. Use ADR-002/005/009/017 and the existing simulation-only
foreground contract. M1 settings recovery, the two-connector PHY model
and the C dispatch fixture remain the boundaries. No new physical timing
ratings, hardware operations, live loader changes or storage writes.
Use fixed-size state and at most one edge per connector per instant, without replaying missed
edges. Keep the existing coverage thresholds and check host and Thumb builds.

| Issue | Offline acceptance | Independent hardware evidence |
| --- | --- | --- |
| #30 T-DRV-02/03/05/06 | Feed independently phased 300 and 360 RPM sources back from actual motor masks. Check startup exclusion, idle, cancellation, missing INDEX and handoff. | Staggered motor starts, real speed and select/INDEX timing under load. |
| #31 T-DRV-01, T-CFG-04 | Bind distinct profiles in connector order and keep generated speed independent of declared speed. | Mechanism-specific calibration and verified modes. |
| #32 T-HW-02, T-REL-01 | Revoke on contradictory speed and prevent a stale observation from authorizing a later write. | Verify sampled release and T-HW-02 write inhibition. |
| #33 T-HLT-03 | Check reported periods, jitter and runtime against the independent fixture. | Sensor precision and durable reporting. |

The [spindle fixture](../../../mountweazle/crates/drive-sim/tests/simulation/phy/spindles.rs)
tracks the motor mask returned by each bus turn. A rising bit starts
that connector's phase and a falling bit discards it. Each revolution
lands on the first whole millisecond at or after its ideal time. A
delayed turn sees only an edge due at that instant. Speed comes from
the fixture, independently of the recovered settings and catalog.

| Synthetic time (ms) | Observed behavior |
| --- | --- |
| 0–900 | A on connector 1 starts alone. First INDEX at 100. Its steady period is 200 ms. |
| 901–1648 | B on connector 0 starts while A remains powered. Its first INDEX is 80 ms after start. Both mechanisms pass sequential POST. |
| 1815–2315 | B's read sees three revolutions of 166, 167 and 167 ms. The reported 1,000 µs spread comes from clock quantization. |
| 2900 | A reaches 2,900 ms runtime and switches off. B keeps its phase. |

In a separate cancellation case B is selected at 599 ms but its motor
cannot start before 600 ms. With missing INDEX, rotation is unavailable.
With a 360 RPM source on the 300 RPM profile, POST warns. Both cases let
the peer finish POST. These synthetic clocks model neither acceleration
nor motor current.

### Stale write evidence (#95)

On 509be28 a 167 ms revolution ending at 2267 ms revoked A's active
write. A read reselected A and one edge at 2434 ms cleared the previous
period. The model then incorrectly accepted the 2025 ms observation
again. The controller now advances the affected drive's earliest valid
observation start at the contradiction. A 200 ms sample ending at 2466
overlaps it and fails. One ending at 2467 can qualify if the visible
period and every other write condition also permit it. The peer retains
its independent evidence. This affects simulated tickets only.

Local drive-sim checks passed in debug and release (92 simulation cases
each), including 19 separate PHY cases through the C ABI, Clippy, Thumb
release build and Valgrind. LLVM reported 1,331/1,337 lines and 388/402
branch outcomes. Four existing reviewed line references moved with the
guard. No new coverage exception or relaxed limit. Physical qualification
follows the [M2 test plan](../TEST_PLAN.md#m2-read-only-qualification-and-write-safety).

### Two-drive Classic POST response

Baseline `385fb2a`, #30 T-DRV-02 through T-DRV-06 and #31 T-DRV-01,
T-CFG-04. Run `cargo test --frozen --test simulation phy::spindles::paired`
from `mountweazle/crates/drive-sim`. The drive-sim quality check also
replays these turns through the C dispatch fixture.

The [paired fixture](../../../mountweazle/crates/drive-sim/tests/simulation/phy/spindles/paired.rs)
feeds STEP direction and motor outputs back into two independent head and
spindle models every millisecond. Each head starts away from TRACK 0.
Connector 0 starts on track 3 and responds after 4 ms. Connector 1 starts
on track 2 and responds after 9 ms. Both use write protection. Reversing
the schema 2 assignments changes the order of POST while leaving each
mechanism and its calibration evidence on its connector.

| Logical A then B | A motor start | B motor start | Gap | POST complete |
| --- | ---: | ---: | ---: | ---: |
| 80 cylinders at 360 RPM then 40 at 300 RPM | 12 ms | 2,212 ms | 2,200 ms | 3,912 ms |
| 40 cylinders at 300 RPM then 80 at 360 RPM | 18 ms | 2,318 ms | 2,300 ms | 3,732 ms |

The heads reach tracks 48 and 32 respectively and return home after
99 and 66 total pulses including initial homing. The first outward
TRACK 0 release passes at 6 and 9 ms respectively. One millisecond
late stops the affected motor before another STEP. The peer completes
POST and respects the original start gap. A competing start is refused.
Cancelling A permits B to finish. Reset leaves both idle through 6 s.

A mismatched speed produces a warning. Missing INDEX with media present
waits the full 500 ms. An empty second drive completes the same motion
and leaves the INDEX wait on the next tick, saving 499 ms. Both cases
report rotation unavailable. Misplaced evidence removes tested status
only on the affected connector. These are simulated response limits.
Actual drive response, speed and cable mapping still need bench checks.

## Mechanism health during simulated reads

Entry 09bf5e2, #33, ADR-016. Extend the host model only. Use the existing
controller clock, drive profiles, history and privacy projection. A health
observation must never request motion, complete a lease or grant access.

| Issue and tests | Offline acceptance | Outside this package |
| --- | --- | --- |
| #33 T-HLT-01/03, T-DRV-05 | Separate POST from fresh INDEX, check exact timing thresholds, expiry, selection and fault isolation. | Mechanical calibration and real jitter. |
| #33 T-HLT-03/04 | Attribute one result per active read, reject stale work, distinguish repeated failures on one confirmed disk from multiple disks. | Physical read quality and durable history. |
| #33 T-LOG-03, T-SEC-02, T-HW-03 | Preserve uptime ordering, redaction and unavailable signals. | Real clock provenance and public exports. |

### What counts as an observation

The [monitor](../../../mountweazle/crates/drive-sim/src/mechanism.rs)
borrows the simulated controller immutably. Bind one monitor per logical
role for the lifetime of one controller instance and boot. Fixture identity
is trusted input. Use the current connector generation as media session.
Before replacement, archive the history and bind a fresh mechanism model
and monitor. Local ticket numbers can repeat on independent controllers.
Never move a live monitor or a pending observation between them.

Capture the ticket immediately after read admission. Supply the explicit
synthetic result immediately before finishing that lease. Read duration
uses controller uptime between these two calls. This is a fixture interval,
not a measured physical sector time. Report polling, writes, denied starts,
expired leases, controller faults and canceled work supply no read results.
A statistics reset retires pending evidence without restarting the motor
or clearing controller counters.

The simulation distinguishes three kinds of evidence.

* Home and rotation POST are historical. Spin-up measures time from
  motor start to the first observed INDEX. Neither proves current speed.
* Live speed needs a full period during uninterrupted selection. Stability
  needs two periods for jitter, though one contrary period can warn early.
  Losing selection or reaching the profile's INDEX timeout suppresses
  live speed and jitter. The monitor compares whole milliseconds before
  displaying derived microseconds.
* The trend uses completed read results from the same mechanism. The
  fixture can supply one independently confirmed key per session.
  A generation change is insufficient to identify a different disk.
  Multiple failing disks warrant investigation. They cannot establish
  that the mechanism caused the failures.

### Local simulation evidence

The [six integration tests](../../../mountweazle/crates/drive-sim/tests/simulation/phy/spindles/health.rs)
run against the Rust bus and in the linked C PHY suite.

| Synthetic case | Result |
| --- | --- |
| 360 RPM at 1 ms resolution | 166 and 167 ms yield 361 and 359 RPM. A 1 ms jitter limit passes at equality. A zero limit warns. |
| INDEX stops during a read | Speed is available at 499 ms and unavailable at 500 ms. Missing INDEX contributes no disk failures. |
| Same confirmed disk twice, unknown disk, different confirmed disk | With two samples and two failures required, the trend progresses from unknown to marginal, remains marginal, then reports multiple media failures. |
| Clock correction from 9,000 to 100 ms UTC | The 3,028–3,053 ms read interval remains 25 ms. A regressing controller clock blocks a report. |
| Fault, expiry, cancellation, reset and replacement | No synthetic media failure from a stopped lease. No peer fault. Prior totals remain archived. Replacement starts with zero runtime and no prior POST. |

MW-SEC-01/02 review. No new external input channel, persistence, dispatch
authority or outgoing telemetry. The report uses existing redaction
controls. Confirmed keys stay in private history. Never export the raw
history or its debug representation.

Run `bash mountweazle/quality/rust.sh MODE drive-sim` for `check`,
`coverage`, `branches`, `valgrind` and `asan` with the appropriate
toolchain. Local checks passed with 98 integration cases in debug and
release, 25 PHY cases through C, Clippy and a Thumb release build.
LLVM reported 1,480/1,486 lines and 422/436 branch outcomes. The new
module exercised all 126 lines and 30 outcomes. Existing exceptions and
limits are unchanged.

Rust 1.100.1 release layout constants for thumbv7em-none-eabi give 240
bytes per monitor, 224 per report and 664 for the bus. Two monitors and
one report would add 704 bytes excluding stack and the shared timeline.
The simulator allocates these explicitly. No firmware image changed.
Remaining work includes durable statistics, hardware timing and review
of any user-visible export.

## Recovering mechanism statistics after an interruption

Entry 8c49ebb. #33, ADR-015/016/017. Use a host-only pair of independent
synthetic slots per mechanism, outside all deployed flash regions. Reuse
the core CRC and the body-readback-before-marker rule. There is no health
store in the M1 page map. This experiment assigns no address or page.

| Issue and tests | Offline acceptance | Still needs independent evidence |
| --- | --- | --- |
| #33 T-HLT-03/04 | Recover lifetime counts and established correlation only for the same controller and mechanism. Keep replacement, reset and media sessions separate. | Trusted identity provisioning, replacement and retained archives. |
| #33 T-LOG-02/04 | Interrupt first save, updates and statistics reset at every programming boundary. Require readback, bounded generation and unchanged peer. Keep RAM usable on failure. | Flash layout, endurance, scheduling and physical interruption. |
| #33 T-LOG-03, T-SEC-02 | Preserve source boot and attachment. Exclude media keys, session state, pending observations and clock anchors. | User-visible export review. |

### Slot and recovery contract

The [checkpoint model](../../../mountweazle/crates/drive-sim/src/health_checkpoint.rs)
uses two 72-byte arrays per mechanism. Only an explicit checkpoint can
change them. The caller serializes access, supplies a trusted controller
and mechanism identity, and owns a separate pair for each instance.
A live selection prevents a save. Read completion only updates RAM.
Re-saving identical totals leaves both slots and the generation alone.

| Bytes inclusive | Little-endian field |
| --- | --- |
| 0–5 | MWHC magic, version 1, confirmed cross-media flag |
| 6–25 | Nonzero generation, controller and mechanism |
| 26–41 | Boot and attachment that last changed the stored totals |
| 42–49 | Completed read count and failure count |
| 50–65 | Motor starts, steps and powered motor time in ms |
| 66–71 | Core CRC-32 over bytes 0–65, then a separate commit halfword |

Validate both slots and the expected active generation before changing
the inactive slot. Erase, program 35 halfwords and compare all 72 bytes
including the erased marker. Program the marker last and compare again.
An interruption after the marker can leave a valid newer record even
though the caller saw no acknowledgment. A stale writer cannot replay it.
Never wrap the generation, guess between conflicting copies or silently
substitute old counters for a committed record with a bad CRC.

| Observation at boot | Model response |
| --- | --- |
| Both slots erased | Fresh history with no origin |
| Nonblank data without any complete marker | Incomplete. Preserve evidence and keep using volatile observations separately. |
| Valid record beside an unfinished copy | Use the complete generation and flag the unfinished peer. A torn save and a damaged marker cannot be distinguished. |
| Bad committed body, unknown format, foreign identity or conflicting copies | Reject the pair. Preserve both slots for independent inspection. |

Use a new controller boot for recovery. The stored boot and attachment
describe the source, never the current observation. Reusing the source
boot is rejected. A different number alone cannot authenticate a boot.
Current motion starts with the new controller. Lifetime usage adds the
current boot once to the immutable prior baseline, with saturation.
Resetting read statistics clears the failure trend and read counts while
preserving physical usage. Changing roles follows mechanism identity.
Assign a separate blank pair on replacement and retain the old pair.

MW-SEC-01/02. No media key, fingerprint, current media session, ticket,
fault, host time or private read contents are serialized. An established
multiple-media flag can survive reboot. An isolated failure before restart
cannot be combined with a single later failure to infer distinct disks.
The slots include local controller and mechanism identifiers and must
remain private. The CRC checks accidental corruption only.

### Interruption evidence

The [durability tests](../../../mountweazle/crates/drive-sim/tests/simulation/phy/spindles/health/durability.rs)
exercise first save, update and read-statistics reset. The 37 cuts per
case cover the end of erase, every body halfword and commit. All 111 cuts
returned the expected complete generation, blank or incomplete state.
In a separate reset experiment, 560 single-bit changes to the committed
body or CRC were rejected. All 16 single-bit changes to the marker
selected the previous generation with an explicit unfinished-peer warning.
A role swap preserved one step on the original mechanism and zero on its
peer. Two saves after restart yielded 4,080 ms total from a 2,050 ms
baseline and 2,030 ms in the current boot. Saturated counters stayed at
their maxima. Failed readback left volatile monitoring and reads usable.

Use the drive-sim commands in the first package above. Local debug and
release runs each passed 105 simulation cases and 10 health cases. The
linked C fixture passed 32 PHY cases. Clippy, Thumb release, Miri, Valgrind and
AddressSanitizer passed. LLVM covered 1,673/1,679 lines and 476/490 branch
outcomes, including 156/156 lines and 50/50 outcomes in the new module.
No coverage limits or exceptions changed.

Rust 1.100.1 Thumb release layout constants give 240 bytes per monitor,
240 per report and 664 for the unchanged bus. Two monitors plus a shared
report use 720 bytes excluding stack and timeline. Each synthetic slot
pair uses 144 bytes. The simulated operation uses a 72-byte prepared
image. These are type sizes, not a measured stack peak or flash budget.
This model covers operation boundaries and injected readback faults.
It does not establish mid-erase behavior, real wear or safe scheduling
on the V4.1. No production storage layout or firmware binary changed.

## Bounded diagnostic health reports

Entry 885afcc. #33, ADR-015/016/017. Use the existing read-only FAT12
REPORTS directory and its two 512-byte text slots. Keep the producer in
drive-sim. No hardware operation or change to the production volume.

| Acceptance tests | Offline gate | Remaining evidence |
| --- | --- | --- |
| T-HLT-01/02/03, T-HW-03 | Report controller checks, mechanism POST, usage, timing and trends. No fabricated sensor data. | Real sensors and calibration. |
| T-HLT-04, T-LOG-03 | Freeze both files on one tick. Reject mixed origins, stale sessions, clock rollback and truncation. | Physical refresh and host caching. |
| T-SEC-02, MW-SEC-01 | Default redaction, all identifier policies, no keys or stale sector tails. | Review the full production export surface. |

### Snapshot contract and evidence

The [simulated producer](../../../mountweazle/crates/drive-sim/src/health_export.rs)
renders two read-only files for a single mount. Both use tab-separated ASCII
with CRLF and start with the boot ID, snapshot number and uptime in ms.
A drive row refers to logical A or B after profile binding. The simulator
uses the existing FAT reader and regeneration code. Other report slots are
empty in this fixture.

* `STATS.TXT` records the controller checks, attachment, optional host UTC,
  mechanism POST results, current fault and lifetime starts, steps and motor
  time in ms.
* `MEDIA.TXT` separates current-session read counts from lifetime counts.
  It includes the historical trend, last read duration, RPM, INDEX jitter in
  microseconds, spin-up time and threshold outcomes. A multi-disk warning
  records correlation across confirmed media. It cannot diagnose the cause.
* A dash marks an absent or withheld value. NA marks an unavailable check.
  Without a media session, the session counts are absent. Zero means an
  observed count of zero. No current or voltage values are inferred.

Controller, mechanism and media-session identifiers default to hidden and
can be enabled independently in the simulation. Even with all three enabled,
the formatter excludes disk correlation keys and arbitrary host text.
Boot, attachment, sequence, time and usage remain visible. These can link
reports, so redaction does not guarantee anonymity.

A failed render returns no report and leaves the clock unchanged. Callers
using their own buffers must discard partial output on error. Only the
returned slices are valid. A live mount borrows its bytes, so later reads
and mechanism changes cannot silently refresh it.

The [mount tests](../../../mountweazle/crates/drive-sim/tests/simulation/phy/spindles/health/export.rs)
check all eight privacy combinations in reused buffers, zero sector tails,
protected writes, directory regeneration, single and paired drives, stale
and mixed identities, clock rollback and short buffers. The checkpoint
test recovers a two-disk warning and usage through a new mount with no
current session. Maximum-width fixtures used 485 and 493 bytes respectively.
The Thumb release type sizes were 1,024 bytes for the export workspace,
240 each for Monitor and Report, and 664 for Bus. These are object sizes.
Production stack peaks and scheduling still require measurement.

Local verification used `bash mountweazle/quality/rust.sh MODE drive-sim`
for check, coverage, branches, valgrind and asan. Debug and release each
passed 124 Rust tests. The linked PHY ran 37 selected cases plus its control.
The new producer covered 305/305 lines and 14/14 branches. Targeted Miri
passed the seven export tests and the recovery-to-report case. No changes
to production firmware, drive wiring, flash or the published guide.

## Controller measurements in the simulated mount

Entry 4da83e5, #33. T-HLT-02 and T-HW-03 require explicit measurement
sources and units. T-LOG-03, T-HLT-04 and T-SEC-02 require consistent
time, identity boundaries and redaction. Test a single frozen STATUS.TXT,
STATS.TXT and MEDIA.TXT through FAT12, including stale samples, short
buffers, clock corrections and unavailable sensors. Keep this offline.

The [status producer](../../../mountweazle/crates/drive-sim/src/health_status.rs)
uses the existing read-only root STATUS.TXT in the simulator. A caller
supplies the three buffers and one sample. The controller, boot, attachment
and uptime must match the mechanism observations before the timeline
advances. Only returned slices are publishable. An error can leave partial
scratch contents, so discard all three buffers on failure.

| Field | Unit and source | Interpretation |
| --- | --- | --- |
| reset_cause | direct code | Raw flags supplied by the fixture. Multiple bits can be set. |
| idle | derived permille | Floor of idle cycles × 1,000 / total cycles. An empty or inconsistent interval is unavailable. |
| stack_peak | direct bytes | Supplied high-water observation. No inference about unused or future paths. |
| dma_errors, usb_errors, flash_erases | direct counts | Supplied counters. A missing counter differs from zero. No inferred endurance or lifetime. |
| clock | direct Hz | Supplied clock reading. No inference about scheduling deadlines. |
| temperature, supply | unavailable, mC and mV | ASCII mC denotes millidegrees Celsius. No calibrated samples in this model. |

Direct means supplied by the simulation fixture. No peripheral is read.
No filenames, arbitrary strings, disk keys or hardware identifiers enter
STATUS.TXT. All three files include the boot, snapshot and monotonic time.
The optional host anchor records the uptime and UTC at synchronization.
If projection overflows, STATS.TXT withholds projected UTC while STATUS.TXT
retains the anchor. Withdrawal removes both on the next snapshot. A backward
correction changes wall time without reordering or rewriting previous mounts.

The [FAT12 tests](../../../mountweazle/crates/drive-sim/tests/simulation/phy/spindles/health/status.rs)
read all three files on the same mount. They also verify write rejection,
regeneration, stale origins and times, short buffers, absent measurements
and maximum counter widths. A 406-byte fixture plus 41 bytes for wider
uptimes and sequence gives a 447-byte upper bound with the current fields.
Three sectors need 1,536 bytes of caller storage, 512 more than the pair.
Thumb release layout measured 96 bytes for Sample and 80 for Snapshot,
including the borrowed report descriptors. These sizes do not measure
peak stack use. Production integration must preserve existing status and
maintenance messages and qualify actual sampling before deployment.

Local `bash mountweazle/quality/rust.sh MODE drive-sim` passed check,
coverage, branches, valgrind and asan. Debug and release each passed
127 Rust tests, with 40 linked PHY cases and one control also passing.
The new module covered 60/60 lines and 6/6 branches.
Targeted Miri passed ten export cases and the recovered-trend case.

## External clock failure during simulated selection

Entry ff0a238, #92 under #32. Exercise T-HW-02 and T-REL-01 at both
selection positions. Require a running independent watchdog, clean source
and detector readback before enabling outputs. Require release ahead of
acknowledgement, no return to the interrupted selection and independent
restart verification. No live loader, hardware, drive or flash operation.

### Detector and release evidence

The pinned AT32F403A/407/407A RM 2.06, §4.1.4 p.58 and §§4.3.1–3
pp.60–63, describes the HEXT failure event, HICK fallback, NMI and
CFDF clear. Verified the cached PDF against reference-manifest.json,
SHA-256 `b7c44693d70e3b86fe0f56b14ed9c2fcc30f409ac4931de01e144ed259eef84b`.
The V4.1 selection model uses HEXT through the PLL. No assumption here
about fallback latency, oscillator tolerance or an electrical waveform.

Run the [clock-loss regression](../../../mountweazle/probes/drive-sampling/test_clock_loss.py)
in the same environment as test_watchdog_recovery.py. The ARM workflow
includes the following command.

```sh
PYTHONPATH=docs/mountweazle/engineering python3 -B -W error mountweazle/probes/drive-sampling/test_clock_loss.py -v
```

Only the dedicated replay arms the detector after watchdog startup.
It checks source, PLL selection, pre-existing failure and detector readback
before enabling either select output. An invalid observation during
sampling also prevents publication. The non-returning emergency vector
first requests both selects inactive and marks the capture interrupted.
Only then does it inspect CRM_CLKINT. A pending CFDF causes one CFDFC
write retaining bits 12–8 and excluding other clear bits. An unrelated
NMI performs no clear. The watchdog provides the exit even if no further
foreground turn occurs.

| Optimization | Bytes | Replay SHA-256 |
| --- | ---: | --- |
| -Os | 2768 | `4fc657c4f37c87194da5bdfdd4c3496bb92f90f6e6453eee8f67df8b3ff742be` |
| -O2 | 2964 | `387e5d536f56fa3d8a0585e7fe6a0cf4da8191f2da4bbc500e44e6529dca0914` |

Both builds rejected a pending flag, a lost enable, a flag racing
enablement and a flag after selection. The live sampler identity check
rejected both images. Both original select builds retained their digests,
and the guarded input-only -Os image remained 1,748 bytes. The first
development replay stopped at an unmapped write. Reading the volatile
flags into a separate local before comparing the source eliminated that
stop. No new address was mapped. The original stop does not establish a
hardware fault or an emulator defect.

Across two optimization levels, two reset histories, two connector
positions and two NMI sources, all 16 cases passed. The emulator models
completed failover and exception entry. It checks exact load/store order,
the acknowledgement request, untouched guard and stack position, no
return, rejected capture, watchdog expiry and three independent model bank
comparisons across two sessions. Reset history prevents restarting the
fixture. The model does not prove the silicon clears the flag, delivers
the interrupt or releases a connector. Another 12 cases interrupted HardFault after one or both releases or mailbox invalidation. Both releases repeated before the clock acknowledgement. All 71 tests in the nine
drive-sampling scripts passed, including synthetic trace screening.

The independent Rust model's clock_loss event needs no timestamp. It
clears STEP, selection, transfer intent and motor requests and invalidates
both positions. Clock loss stays latched for this controller lifetime.
A later good poll, reset request, new attachment or delayed completion
cannot grant a write. A routine non-passing POST check remains separate.
The Rust model is not called by the Thumb emergency vector. The latter
only operates the simulated select pins. Motor, STEP and write-gate
shutdown still require firmware and hardware evidence under the M2 test plan.

## Checking profiles from the simulated diagnostic disk

For #31 T-DRV-01 and #33 T-HLT-02, STATUS.TXT now maps logical role
to physical unit. ProfileWrite reports the declared write capability.
Matched requires connector-specific evidence for the same instance and
the entire effective mechanism profile. Neither column represents current
write permission. Five read-only FAT12 examples cover a match, replacement,
different test evidence and both matched and unmatched read-only drives.
The report omits names and IDs. The maximum-width bound grows from 447
to 505 bytes, leaving seven bytes. A truncated heading or final row fails
without consuming the sequence. Revisit the layout before adding fields.

Run the drive-sim check, coverage, branches, valgrind and asan modes above.
Debug and release each passed 131 tests plus a separate 44 linked PHY cases
and one control. The status module covered 69 lines and 12 branches with
no misses. Targeted Miri passed eleven export cases, one recovery case and
three oscillator-loss cases (15 total).
No new persistent fields, allocator or deployed binary. Stack peak and
physical timing remain unmeasured.

## Classic drive POST

For #30, #31 and #33, ADR-017, T-DRV-01 through T-DRV-06 and T-HLT-01.
This supersedes the earlier home-only default in the M2 simulator. The
existing fixed-time scheduler and ARM profiling controls explicitly use
Minimal so their sample schedules and comparisons remain meaningful.

### Historical reference

The [IBM PC AT BIOS listing](https://github.com/kaneton/appendix-bios/blob/fa52ed6c6e197b79bcbfc865b9555aabf55adc82/README.md)
identifies itself as version 2, June 10, 1985. Its
[POST setup call](https://github.com/kaneton/appendix-bios/blob/fa52ed6c6e197b79bcbfc865b9555aabf55adc82/src/test2.asm#L1367-L1378)
leads to the [drive loop](https://github.com/kaneton/appendix-bios/blob/fa52ed6c6e197b79bcbfc865b9555aabf55adc82/src/diskette.asm#L1985-L2011).
[DRIVE_DET](https://github.com/kaneton/appendix-bios/blob/fa52ed6c6e197b79bcbfc865b9555aabf55adc82/src/diskette.asm#L1915-L1962)
uses [targets 48 and 10](https://github.com/kaneton/appendix-bios/blob/fa52ed6c6e197b79bcbfc865b9555aabf55adc82/src/postequ.inc#L180-L181)
and checks the home sensor after successive single-cylinder seeks.
This is separate from the earlier drive-zero test at tracks 1 and 34.
The historical code inferred capacity from early arrival at home.
MountWeazle uses the validated physical profile and treats an unexpected
TRACK 0 as a fault. No overtravel, impact or density detection is intended.
The recording motivated the cadence. Its sound cannot identify exact
cylinder numbers, the BIOS revision or the source of the last clunk.

### Policy and sequence

In either supported INI schema, set `post_seek` once in each existing
drive section. The parser accepts case-insensitive values and rejects
unknown or duplicate choices. The default applies independently even
to older files. The mode belongs to the logical role, so switching
connector assignments does not exchange policies. Older firmware may
reject the new key. Remove it before importing into an older parser.

| Mode | Automatic action on startup or genuine fresh attach |
| --- | --- |
| Classic (default) | Bounded home, serialized spin and settling, excursion, verified return, then INDEX check. |
| Minimal | Bounded home, serialized spin and INDEX check without the excursion. |
| Disabled | Skip automatic drive motion. Position stays unknown until an explicit home succeeds. Controller checks and transfer safeguards still apply. |

Use physical cylinders independent of disk geometry and double stepping.
From confirmed zero, head to 48 on mechanisms with at least 80 cylinders,
otherwise 32, capped at the final configured cylinder. A one-cylinder
fixture stays home. Reverse after settling. Run continuously back to
cylinder 10, then settle after each step to zero. A short fixture starts
the incremental return at its actual turnaround point. Check TRACK 0
before each step and again after the final delay. On a local fault,
stop and quarantine that role and let the peer proceed. Ordinary resets
cancel outstanding motion and do not initiate a new POST.

The simulated step interval is the greater of 6 ms and the profile step
interval. Add the configured head settle delay at reversal, on reaching
10 during return and after each remaining step. A cooperative turn changes
direction without emitting a pulse. Emit at most one step per tick and
never catch up by bursting. The excursion deadline covers both legs at
the slowest per-step delay plus scheduler slack. These are simulation
choices, not IBM timings or physical ratings.

### Qualification

Run `bash mountweazle/quality/rust.sh check drive-sim` and the corresponding
core check with the project formatter environment. The
[Classic tests](../../../mountweazle/crates/drive-sim/tests/simulation/phy/classic.rs)
feed TRACK 0 back from an independent count of accepted pulses on the
mapped connector. The C dispatch check runs the same traces. With the
head initially at zero the expected counts are:

| Cylinders | Turnaround | Total steps |
| ---: | ---: | ---: |
| 80 | 48 | 96 |
| 40 | 32 | 64 |
| 8 | 7 | 14 |
| 1 | 0 | 0 |

The reversed 80-cylinder pair starts A at 0 ms and B at 1,601 ms with
1 ms ticks and INDEX at 600, 800, 1,400 and 1,600 ms relative to each
start. The first edge supplies derived spin-up timing. Rotation needs
two fresh edges after settling at zero. Both reports record 96 steps
and successful home and rotation. The test with an initial three-step
home counts 99 steps. Sensor contradictions, safety-only polling,
cancellation, reset and deadline expiry exercise fail-closed behavior.
These traces demonstrate startup ordering and accounting. Mechanical
timing, audible similarity and real connector behavior remain open.

The reference cadence test starts at home with 750 ms spin-up, 15 ms
settling and 6 ms effective step spacing. The first pulse occurs at
766 ms. Cylinder 48 is reached at 1,048 ms. The return starts at
1,070 ms and reaches 10 at 1,292 ms. The final ten steps run 21 ms
apart, ending at 1,502 ms. The controller confirms home at 1,523 ms
before the INDEX window. These are virtual timestamps from the regression
fixture, not predictions of the sound or a required physical boot time.

Compared with 329a81c on thumbv7em-none-eabi using Rust 1.100.1,
`size_of` was unchanged for settings Drive (24 bytes), Candidate (60),
Profile (40) and `Controller<2>` (656). These measurements do not bound
the final linked firmware or stack. The simulation adds no heap or
per-cylinder table. The fixed C job layout is unchanged.

### Classic POST integration checks

The 5457e02 settings change passed the host simulation but failed two
48 KiB stock-layout links. Reproduced on the M2 branch with Rust 1.100.1
and Arm GNU 14.2.1. Run `python3 -B mountweazle/probes/journal-sram/probe_window.py --compare-size`
with the firmware build dependencies. Both failing variants now fit.

| Stock-layout link | Before (bytes) | After (bytes) | Remaining (bytes) |
| --- | ---: | ---: | ---: |
| Production with validation and statistics | 49,236 | 49,108 | 44 |
| Debug with PMA copies and ordinary helpers | 49,268 | 49,036 | 116 |

These are individual integration links. The existing exploratory debug
growth link remains separate. Repeat both link checks whenever changing
the shared settings path. Structure sizes alone cannot predict code growth.

For #31 and MW-SEC-01, the untrusted INI parser checks the entire UTF-8
bundle before scanning ASCII delimiters. It splits at the first equals
sign, borrows the validated drive records and retains all unit, profile,
duplicate and range checks. The regression covers ASCII padding, repeated
equals, non-ASCII text and a lookalike separator. No change to Classic
defaults or physical authority. Run the core and drive-sim suites with
`mountweazle/quality/rust.sh` in check, coverage and branches modes.
Four line references in the drive controller follow the same two defensive
exits as before. The reviewed gap count and coverage limits are unchanged.

### Classic POST maintenance replay isolation

The smaller settings parser also changes the linked maintenance images.
The original M1 permit offsets fell inside other data for three links.
The batch permit stayed in place but the image digest changed. The
following offsets are absolute SRAM addresses from the M2 ELF symbols.

| Packet fixture | M1 permit | M2 permit |
| --- | --- | --- |
| Shadow (caught) | 0x20004A64 | 0x20004868 |
| Physical address model | 0x20004BCC | 0x200049D0 |
| Observer | 0x2000381C | 0x20003638 |
| Batch | 0x20003B24 | 0x20003B24 |

MW-SEC-01 review for #32. The single-threaded emulator pins the digest,
entry, trap and permit for each fixture in `emulate_bank.py`. It checks
the empty permit and image before temporarily binding the packet model
to the pinned fixture. The original host verifier must refuse that fixture
before and after replay. Context exit restores the hardware bindings even
on exceptions. Local checks changed a code byte and a permit byte in each
image and interrupted each binding. All eight mutations were refused and
all four interrupted bindings restored the original pins.

The deployment tools retain the M1 pins. Exporting these M2 images for a
physical run remains blocked pending separate review. No board operation
or change to the flash, stack or coverage budgets is part of this replay.

## Pre-bench transfer and empty-drive POST

Entry `032e1c3c140c7794d77db74df9911743098b56ce`, including dev
`f305c7784c8a0940b07e4706c9251423f3036f9f`. Local package for #30–33,
#92 and #53. M2 simulation only. See the
[bench handoff](M2_EXIT_REVIEW.md#next-bench-session) for remaining decisions.

### Controller-only recovery rehearsal

For T-HW-02, T-REL-01 and T-DRV-06, `test_selection_transfer.py` joins
the packet model, reset clock, monitored selection and independent watchdog.
A complete 919 bank and the staged SRAM cross the model boundary. The
synthetic target runs the bytes that survived the upload. The test advances
the independent oscillator to expiry without fetching the report at the
breakpoint. It reuses the stock GPIO helper and the existing two-session
recovery checks. Two more independent sessions verify stock and read the
retained image, canaries and report. The nominal path compares five whole
banks after expiry. No second reset command or resume is needed.

* Cold and warm histories each returned 256 matching records. With the
  disconnected model, only PA4 at indices 32–95 and PB9 at 128–191
  changed. The ordered windows are 1.28 ms each with 0.64 ms between
  them at the synthetic 20 µs cadence.
* Stalls at counts 32 and 128 recovered stock but produced no acceptable
  capture. Corrupt code, nonce, record, guard or flash, a previous launch's
  intact report, and different readbacks were refused. Reversing both
  select windows failed even with a recomputed checksum.
* MW-SEC-01 boundary review. Test doubles only. The in-memory placement
  temporarily substitutes the local digest in the test process and restores
  the passive binding before execution. The physical adapter refuses the
  image both before and after placement. No deployment digest changed.
  Local -Os image 2,768 bytes, SHA-256
  `4fc657c4f37c87194da5bdfdd4c3496bb92f90f6e6453eee8f67df8b3ff742be`.
  The existing passive sampler and selection image remain byte-identical.
  There is no change to production firmware or its memory budgets.

The separate passive control builds with `reset_replay=True, retention=True`.
It shares the watchdog setup but omits the select code. The build rejects
mixing retention with selection or the clock-loss fixture. The emulator
rejects GPIO writes including preloads. Both histories returned the idle
pattern with distinct nonces. A wrong reload prevented acquisition.
Local -Os image 2,000 bytes, SHA-256
`da73bb75b4d59c50ecea08508b6dcdfa03063292f4a76985f18610d2fe1c6c7d`.
Observed stack extent was 80 bytes against the 256-byte fixture limit.
This control is also excluded from physical deployment.

The model explicitly assumes SRAM retention. It does not execute the full
installed bootloader, prove a real watchdog reset preserves the report,
or observe the connector. A future physical retention run must use a
fresh nonce and independently check the stock bank after expiry. If boot
overwrites or changes any required bytes, classify the capture as missing.
Do not extend the watchdog to make room for debugger transfers.

#### Passive watchdog startup diagnostics

M2 #32, T-REL-01 and T-DRV-06, base `02e7c32`. The first private
passive run returned to running stock with the independent watchdog
flag set. Four complete comparisons matched bank 919 before the host
rejected the capture. An independent read-only session matched the bank
again and recovered two identical reports. Both retained the nonce,
guards and fault 3 with no samples. Missing LICK readiness, a busy update
and an incorrect reload each reproduced the exact report in emulation.
This establishes retention of a failure report only.

The revised passive control reserves two fields **only on fault 3**.
The worst-cycle field gives the stage below. The checksum field holds the
observed value. Treat both as diagnostic hints. A fault never qualifies
a sample, and the successful report and integrity checks are unchanged.

| Stage | Observation |
| --- | --- |
| 0x01 | Clock transition failed before watchdog startup |
| 0x11–0x15 | Initial watchdog checks |
| 0x22, 0x25 | Update status and reset history after LICK wait |
| 0x31–0x35 | Reload synchronization |
| 0x41–0x45 | After reload and configuration lock |
| 0x51–0x55 | After acquisition |
| 0x60 | First failed sample clock check, zero-based sample index |
| 0x61–0x63 | Final clock result, reset history or debug control |

For watchdog checks, low digits 1 through 5 identify the pause mask,
update status, divider, reload and full reset history respectively.
The passive control now compares the full history at each clock check.
See the register references in the watchdog rehearsal above.

MW-SEC-01. The reviewed private launcher pins only the passive image,
checks its entire SRAM placement and preserves the raw report before
decoding. The repository adapter still excludes this image. No drive
selection, physical media, firmware flash changes or production memory
changes. The selection and ordinary sampler images remain byte-identical.
The diagnostic build measured 2,080 bytes (+80), 80 bytes of observed
stack out of 256, SHA-256
`264db80efd6df7606b7ef1ffc34f662e8ff347f1c82637585b8c38860221c861`.
All 79 drive-sampling tests passed, including fault injection with both
reset histories. Two nominal and twelve negative host rehearsals passed.

The supervised V4.1 cold repeat with this diagnostic image isolated the
failure to **0x25**. Both preflight banks matched 919. After the low-first
reset, the passive control started WDT but the final CRM read after the
bounded wait was `0x0C000000`, expected `0x0C000003`. It stopped before
setting the new reload or taking any samples. The watchdog returned the
controller to stock with history `0x2C000000`. Four complete comparisons
matched 919. Both reads of the 2,076-byte report agreed, with matching
nonce and guards. The host rejected the capture and disconnected without
a retry. No drive was connected or selected.

The missing-clock-bits injection reproduced all 2,076 bytes with the
same nonce. The busy and wrong-reload injections did not. RM 2.06
pp. 57 and 72 describes forced oscillator operation and the separate
software enable and ready fields. Watchdog expiry shows the oscillator
ran, but does not establish that forcing it sets both fields within the
wait. The model previously set both immediately. The following revision separates
explicit enable and readiness from watchdog start.

#### Explicit LICK admission

M2 #32, T-REL-01 and T-DRV-06. RM 2.06 §4.3.10 and the pinned BSP
were checked against the reference inventory. After the original clock,
history and watchdog checks, the common startup code writes exactly
`0x00000001` to CRM_CTRLSTS. This sets LICKEN while leaving the reset
flag clear command at zero. During at most 65,536 reads only the original
history plus LICKEN may wait. The same history plus LICKEN and LICKSTBL
admits the watchdog start command. Stage 0x20 reports lost enable or
unexpected history. Stage 0x21 reports timeout. Stage 0x25 still checks
the exact register after WDT starts. Before WDT starts, a fault can
leave the probe halted and requires separate recovery.

The emulator now models enable and delayed readiness separately from
watchdog start. Both reset histories passed immediate and last-poll
readiness. Readiness one poll late issued no watchdog command. All 80
drive-sampling tests and 14 private launcher rehearsals passed.
MW-SEC-01. No new physical selection authority. The pinned passive
control alone is eligible for the supervised session. Its -Os build
uses 2,116 bytes (+36) with 80 bytes observed stack out of 256,
SHA-256 `da8270a36db452dcc5b793d136f58d5dad2972a4560574058088f6b5a460c97f`.
The simulated select and monitored builds now measure 2,652 and 2,796
bytes. No change to production memory or stock firmware.

The supervised passive V4.1 run passed acquisition and retention after
explicit enable. Two cold preflight banks matched 919 with history
`0x0C000000`. The initial host verifier saw reset but stopped before
its first bank comparison because it expected `0x2C000000`. An independent
read-only session found `0x2C000003` with LICK enabled and ready and only
the expected additional WDT reset cause. This is a board observation.
The RM alone does not establish the post-reset state for other boards.

A separately authorized follow-up checked that exact value, the running
stock image and retained data before disabling core debugging. Three
fresh connections confirmed running stock with debugging disabled.
All five post-reset bank comparisons matched 919. Eight saved 2,076-byte
reports were identical. The nonce, guards, checksum, timestamps and idle
levels passed. All 256 timestamps matched the 20 µs cadence at integer
microsecond resolution through 5,120 µs. The maximum GPIO read window
was 39 cycles at 216 MHz. No repeat launch, extra reset, flash operation
or physical drive was involved.

The emulator retains and checks both low bits instead of masking them
off. All 80 tests passed again, including rejection of each missing bit
and both missing together. Cold passive operation is qualified on this
board. Warm operation remains simulated. See the cold selection trial below. Before an
active trial, review the output path and bind its own verification to
the exact expected post-reset register. Do not reuse the old passive
launcher unchanged.

#### Guarded controller-only selection candidate for #32

T-HW-02, T-REL-01 and T-DRV-06. Controller only. No permission
to attach a drive, move a mechanism or write media.
The separate private rehearsal binds the monitored -Os build only, with
the explicit oscillator handshake and HEXT failure detector. It cannot
use the passive digest. The repository's physical adapter continues to
refuse selection images.

Review against the V4.1 routing and watchdog references above found that
PA2 (WRITE DATA) was absent from the earlier sampler mask. The active
fixture now checks it before configuring either output and in both reads
of every sample. The only output mode changes are PA4 and PB9. Both
latches must be high before either output is configured. Neither motor,
STEP, WRITE DATA nor WRITE GATE receives a command. Each must read high.
A contradiction stops advancement. Ordinary exit requests both inactive
and restores the input modes. The exception path requests both inactive
before invalidating the report. Watchdog expiry covers a stopped core
only while its independent clock runs and debug pause remains clear.

| Record index, zero based | Expected GPIOA / GPIOB | Command after the last sample of the interval |
| --- | --- | --- |
| 0–31 | 0x1E / 0x6D8 | Assert PA4 (J1-14) |
| 32–95 | 0x0E / 0x6D8 | Release PA4 |
| 96–127 | 0x1E / 0x6D8 | Assert PB9 (J1-12) |
| 128–191 | 0x1E / 0x4D8 | Release PB9 |
| 192–255 | 0x1E / 0x6D8 | None |

The active report retains its 2,076-byte layout. The timestamp word
holds sample µs in bits 15–0 and the pre-store command time in µs
in bits 31–16 (zero when absent). The full raw words enter the checksum
and cross-session comparison. Only after checking all four commands,
the cadence and the exact masked levels does `selection_trace` extract
ordinary Rust snapshots. The two 64-sample windows and 32-sample handoff
are nominally 1.28 ms and 640 µs respectively. Neither command timestamp
nor sampled feedback establishes a connector edge time. Brief glitches,
attached-drive behavior and physical write inhibition remain unverified.

**Supervised run plan.** Obtain separate approval before operating the
bench. Visually verify the four SWD/reset leads, insulated supply lead,
open jumpers including WRITE ENABLE, and no GW USB, ribbon, drives or
media. After the passive watchdog run, cold restart once to clear the
sticky cause. Safely eject debugger storage and parent before disconnect.
Power down debugger first and GW second. Keep signal leads in place.
After 30 seconds dark, power GW first, reconnect debugger directly and
allow two minutes to settle. No UAC or external waveform equipment planned.

1. Require two independent 919 comparisons, cold history 0x0C000000,
   locked idle controller and running stock. Ask before a low-first
   pin reset. At the verified halt, require separate timed approval for
   one exact proposal binding board, bank, fresh nonce and image.
2. Compare all SRAM before and after staging. Allow only the reviewed
   image at 0x20022000, mailbox at 0x20026000 and guard at 0x20027000.
   Verify entry registers, watchdog defaults and unpaused debug state.
   Release once. Do not poll during acquisition or disable the watchdog.
3. Require the reset edge, exact 0x2C000003 including both oscillator
   bits, stock clock, vectors, tick, idle levels and unchanged bank.
   Disable core debugging only on verified running stock. Compare the bank
   again, then open three independent sessions for five comparisons in
   total. Require the same valid report twice in each of the final two
   sessions. No automatic recovery, reconnect, flag clear or retry after
   a discrepancy. Preserve the first status and ask before diagnosis or
   recovery, particularly for a halt before watchdog startup.

MW-SEC-01 evidence. The pinned candidate is 2,868 bytes, SHA-256
`1283989baae5d7e67e7a2ae4fd139b39e4453859f384daf5b3fe6e68c3f87e69`.
The offline monitored transfer observed 88 stack bytes against 256.
The 83 drive-sampling tests include delayed commands at each transition,
a low PA2 before and during each select, reversed selections with a valid
checksum, ordinary release, exception cleanup, stale reports and watchdog
recovery. Both optimizations passed. The isolated host rehearsed two
nominal histories and 13 refusals including a missing oscillator state.
Windows Python verified the archived recovery inputs offline. No change
to production firmware or either passive image.

**V4.1 cold selection result (2027-01-01 UTC).** Two independent
preflights matched bank 919 with reset history 0x0C000000. After one
low-first reset and separate halted approval, the private launcher ran
the pinned image once at 216 MHz with the ribbon disconnected. The
watchdog returned the board to running stock with 0x2C000003. Five
post-run comparisons matched all 256 KiB of bank 919. Core debugging
was disabled on verified stock and all sessions closed.

Four retained reads across two sessions were byte-identical. The nonce,
checksum, image and guards passed. All 256 samples matched the table
and the 20 µs schedule at integer µs resolution. The widest GPIO read
window was 45 cycles. Pre-store timestamps were 642 and 1,922 µs for
PA4, then 2,562 and 3,842 µs for PB9. Neither select was asserted in
the 32 intervening samples. Both motor lines, STEP, WRITE DATA and
WRITE GATE read inactive throughout. After command validation, Rust
replay with limits of 600, 10 and 22 µs accepted 63 settled samples per
connector. This qualifies the sampled controller sequence only. It
does not establish drive-letter mapping, behavior under load or the
absence of shorter pulses between samples.

#### Interrupting a selected line in ARM emulation

Entry 4dcc8a6, #32 and #92, T-HW-02, T-REL-01 and T-DRV-06. The
previous V4.1 trial released both lines before watchdog expiry. The new
private controls request a software NMI while exactly one line is active.
The existing physical adapter rejects both images. No production build,
loader digest or board state changed.

| J1 pin | Request after record | -Os bytes | -O2 bytes |
| --- | ---: | ---: | ---: |
| 14 (PA4) | 40 | 2,768 | 2,904 |
| 12 (PB9) | 136 | 2,848 | 3,008 |

Each build fixes one pin at compile time. After eight selected samples,
the fixture seals the prefix and writes only NMIPENDSET to ICSR (Arm
DUI 0553B, §4.3, SCB interrupt control and state register). The emulator
observes that store before modeling exception entry. A missing interrupt
cannot advance the sequence. The independent watchdog remains armed.
The handler releases both lines and invalidates the report before
recording the two GPIO inputs, clock flags and exception number in the
last two unused records. A truncated report cannot pass normal capture
verification. The separate interruption check requires the expected
nonce, guards, exact sequence, checksum, unused space, exception 2,
inactive levels and a clear clock failure flag.

Run from the repository root with the ARM replay environment.

```sh
PYTHONPATH=docs/mountweazle/engineering python3 -B -W error -m unittest discover -s mountweazle/probes/drive-sampling -v
```

All 88 tests passed. Both optimizations covered both reset histories.
Negative cases included a lost release store, different exception, clock
failure, stale pin choice, corrupted record and extra data. Each cold
-Os transfer preserved the staged bytes through simulated watchdog
reset. Five whole-bank checks and four retained reads passed per pin.
The normal 2,868-byte control retained its original digest. Emulation
cannot establish physical interrupt delivery, actual oscillator failover,
connector transients or behavior with a mechanism attached.

#### Interrupted selection on the V4.1

2027-01-02 UTC, #32 and #92, T-HW-02, T-REL-01 and T-DRV-06.
The private per-pin launchers used the reviewed `-Os` binaries at
`fe28c12` with the ribbon, drives and GW USB disconnected. Each
proposal binds the board, the complete bank 919, cold history, SRAM
regions, image digest and fresh nonce. The normal sampler rejects both
images. No flash writes, motor commands, STEP pulses or physical media.

The PA4 trial (`fbc15dd3`) retained 40 samples including eight under
selection. The watchdog restored stock. The first verifier stopped
because it expected DEMCR to clear. A fresh diagnostic session found
`0x01000000` with stock vectors, a running tick and `0x2C000003` reset
history. A separate read confirmed DWT_CTRL `0x40000001`, bank 919
and two identical reports with exception 2, both inputs high and CFDF
clear. The NMI never returns to the timing routine's cleanup.

After another bank and report check, supervised cleanup disabled cycle
counting, then trace, then core debugging on running stock. Three fresh
sessions confirmed the same bank and report, for five complete bank
matches in all. No second launch or recovery reset was needed.

The transfer model now carries both debug registers through this
watchdog path. It requires the observed values and ordered cleanup.
Other debug bits, missing trace or an unexpected counter state stop
verification. The ordinary stock check still requires DEMCR zero.

After a cold restart the PB9 trial (`feaa1c9b`) completed normal PA4
selection and release before requesting the NMI with PB9 active. Its
verifier required the retained trace state, exact bank and intact report
before applying the same cleanup. All five full bank checks matched 919.
The four subsequent report reads matched the first 2,076-byte report.
Stock was running with debugging disabled and all sessions closed.
The sample times below are relative
to acquisition start. They do not measure interrupt latency.

| J1 select interrupted | Image bytes | Samples | Last sample | Last masked PA / PB | Masked PA / PB after release |
| --- | ---: | ---: | ---: | --- | --- |
| 14 (PA4) | 2,768 | 40 | 800 µs | 0x0E / 0x6D8 | 0x1E / 0x6D8 |
| 12 (PB9) | 2,848 | 136 | 2,720 µs | 0x1E / 0x4D8 | 0x1E / 0x6D8 |

Both runs used software NMI and the independent watchdog. The raw
post-release readings were 0xE7FF and 0xBFFB, IPSR 2 and clock flags
zero. These are MCU inputs upstream of the connector buffer. This
qualifies the observed shutdown path on an empty controller. It leaves
actual oscillator failure detection, attached mechanisms and physical
write inhibition open. No external clock disturbance was attempted.

### Drive command matrix

T-DRV-01/02/03/04 and T-HLT-01. The scheduler used to ignore INDEX on an
empty drive while still waiting for the full timeout. It now returns
Unavailable on the next foreground INDEX turn without a current medium
generation. Removing a disk after the first edge discards the partial
observation and releases selection. The independent start deadline survives.
A confirmed disk without pulses still takes the bounded timeout path.

The simulator checks all nine policy pairs in both connector orders.
Starting at zero with no disk, Classic moves 48 cylinders out and back,
Minimal stays home and Disabled never starts that motor. The test measures
rising motor bits on the dispatched jobs, checks order and rejects transfer
intent. With 1 ms turns and both drives enabled, the second start follows
the first by 1,236 ms for Classic or 600 ms for Minimal in this profile.
A separate removal at 521 ms leaves B stopped through 599 ms. It starts
at 600 ms. These are fixture values, not drive specifications.

The provisional combo case maps logical A to unit 0 at 360 RPM and B to
unit 1 at 300 RPM, using read-only profiles. Both default to Classic.
Synthetic edges during travel and after settling produce two successful
rotation checks, 96 steps per mechanism and a return to zero. The reversed
unit mapping with identical speeds remains a separate regression. No
physical profile or timing is authorized by either result.

Local verification from repository root with the emulator environment and
the quality workflow's Rust toolchains (stable 1.100.1, nightly 2026-12-09):

```sh
set -e
for test in mountweazle/probes/drive-sampling/test_*.py; do
    PYTHONPATH=docs/mountweazle/engineering python3 -B -W error "$test" -v
done
bash mountweazle/quality/rust.sh check drive-sim
bash mountweazle/quality/rust.sh coverage drive-sim
RUSTUP_TOOLCHAIN=nightly-2026-12-09 bash mountweazle/quality/rust.sh branches drive-sim
```

78 Python tests, 127 Rust integration cases in debug and release, 54 with
the C dispatch fixture. Clippy, Thumb library build and both coverage
gates passed. Six reviewed misses in 2,137 lines and 13 misses in 548
branch outcomes. Only the existing defensive sensor exit moved from
986–987 to 992–993. Its text and all limits are unchanged.

## Scheduled floppy commands

2027-01-01 UTC · Based on `a3dc378`. M2 #30 T-DRV-02 through 06, #31
T-DRV-01 and T-CFG-04, #32 T-HW-02 and T-REL-01. Reuses the M1
[command matrix](command-compliance.csv), restricted forms and reference
vectors from [M1 command coverage](M1_COMMANDS.md). ADR-002/005/009/017.
This is offline evidence for the two synthetic 80-cylinder, two-head profiles
(720 KiB and 1,440 KiB). It grants no physical write permission.

```text
Decoded BOT command + control payload
                 |
       shared SCSI/UFI planner
           /              \
  M1 RAM reference       M2 Engine (one active command)
                              |
                 Bus / Controller, pins and timestamps
                              |
                      per-transfer ticket
                              |
                     Media (one sector at a time)
```

The [planner](../../../mountweazle/crates/core/src/floppy_commands.rs)
checks CDB width and padding, parameters, direction, declared byte count
and address range before issuing work. The synchronous RAM reference
keeps its own execution and storage. It shares the parser, so agreement
checks execution and payloads. The separate M1 rejection vectors remain
necessary for parser coverage.

The [engine](../../../mountweazle/crates/drive-sim/src/bridge.rs) derives
LUN order and presentation from the same settings snapshot as the PHY.
The controller owns selection, motor state, cylinder, generation filtering
and transfer permission. Missing media reports 02/3A/00. An inconsistent
TRACK 0 reading invalidates even a seek to the current cylinder. Only the
affected mechanism is quarantined. A different insertion requires a fresh
backend binding. Identification and sense remain available without media.

Supply fresh inputs in connector order on each turn. Submit is a safety
observation. Only the active key may advance or cancel the command. While
pending, retain one complete 512-byte block and poll with that key. Advance
the buffer only on a sector boundary. The byte count is cumulative.
Reset drops pending work and sense. A failed handoff invalidates the bus.
A completed sector cannot be rolled back. Treat a lost handoff after media
execution as uncertain and never retry automatically. The 500 ms lease
and 60 s command deadline are simulation bounds.

The [media contract](../../../mountweazle/crates/drive-sim/src/media.rs)
allows delayed completion, cancellation, sparse RAM reads, capacity
reservation, verified writes, verification and track formatting. The
backend must verify ordinary writes as well as WRITE AND VERIFY. Every
track in a disk format needs fresh permission for that cylinder and head.
The simulator supplies rotational evidence. A physical backend must obtain
it from the mechanism.

### Reproduction

Run the core and drive-sim quality suites as above. With the pinned
emulator Python and ARM binutils, also run
`python3 -B mountweazle/quality/phy/replay.py` from the repository root.
The isolated Thumb image maps executable code and a guarded fixture stack.
It has no reset vector, peripheral mapping, firmware installer or USB stack.

- The same [vectors](../../../mountweazle/crates/drive-sim/tests/simulation/phy/commands/fixture.rs)
  run against reversed connectors with distinct media generations. Each
  LUN executes 21 transparent SCSI and 19 UFI cases through decoded CBWs.
  Native and Thumb runs match the reference counts and IN data. Both
  also reject two malformed CDBs per valid case, then retrieve and
  compare all 160 per-LUN sense responses.
- Native tests also cover a delayed backend, stale keys, ownership loss,
  reset, held protection, wrong head, missing media, rehoming, write
  reservations, counter progress, and all 160 track authorizations.
  With protection asserted during the second block, only the first
  512 bytes persisted. Readback confirmed the other sector was unchanged.
- The release emulator fixture occupied 64,255 bytes and touched 7,992
  bytes of the 32 KiB test stack. Both numbers include test inputs,
  assertions and the RAM reference. They are not production budgets.
  The production firmware still has no drive-sim dependency.

The caller remains responsible for BOT packet collection, command tags,
residue and status delivery. Only complete sectors enter this model.
Interrupt handling, cable identity and real drive timing still require
qualification. Native flux decoding, changing media and cache integration
belong to M3. Magnetic write-through, recovery and format verification
belong to M4.

## Scheduled USB foreground

For #30, #31 and #32, the [Mount foreground library](../../../mountweazle/probes/usb-pma/scheduled_usb.rs)
links the [scheduled floppy transport](../../../mountweazle/probes/usb-pma/split_scheduled.rs)
into the shared split USB poll. Compile with `split_scheduled` and
`split_probe` to use the C packet memory (PMA) validator. The scheduler
and USB owner must use the same settings, LUN order and media. The
existing M1 fixture keeps its synchronous synthetic path.

### Integration contract

1. Keep one `Split`, `Scheduled` and sector pair across turns. Supply a
   fresh connector frame, the corresponding uptime and a synchronous
   job sink. Serialize the stopped banks against reset. Call the poll
   even without endpoint activity so POST and outstanding work advance.
2. Consume the original completion ticket once. Apply each returned
   register plan once. While work is pending, leave stopped endpoints
   at NAK. An absent plan after an ACK means the ticket was consumed
   and no replacement is ready. Do not replay the ACK.
3. Each turn services at most one packet or drive transition for the
   floppy channel, plus independent diagnostic and CDC service. A write
   reaches the backend only as a complete sector. Only committed OUT
   data and acknowledged IN packets reduce residue. The original host
   allocation remains in the BOT transport even for short replies.
4. Route reset through `Turn::bus_reset` or `Turn::setup` before accepting
   further packets. Discard superseded plans, quiesce the affected banks
   and drain the same owner. A floppy class reset needs both endpoint
   clears in order. A diagnostic class reset leaves floppy work alone.
   A clear observation requires confirmed DATA0 and the EP0 status ACK.
   On dispatch failure stop outputs and drain before reconfiguration.

### ARM evidence

The existing `mountweazle/quality/phy/replay.py` command now also builds a
separate Thumb library and [USB replay](../../../mountweazle/quality/phy/usb.rs).
It uses the AT32F403A core, the CRC peripheral model, the production log
dimensions and `bulk_copy.c`. The host simulator keeps its own dependency
graph. The C routines read a RAM image of stopped endpoints. The replay
injects completion and reset observations without a physical USB host.

- Both LUNs passed 42 SCSI and 38 UFI cases in total, with reply data
  checked against the complete-transfer reference. All 160 malformed
  variants returned failed status and matching per-LUN sense.
- A diagnostic INQUIRY and CDC STATUS exchange completed during a
  two-sector write. Readback matched both distinct sectors. Protection
  asserted during the second lease left the previous second sector
  intact and returned 512 bytes of residue.
- During POST, readiness returned the existing aborted-command sense,
  while INQUIRY remained available. Tests also cover truncated OUT, command cancellation, independent class
  resets, stale tickets after a bus reset, invalid wrapper recovery and
  a 36-byte INQUIRY reply to a 131,072-byte host allocation.
- On the local Thumb build, the engine occupied 1,144 bytes and its
  scheduled wrapper occupied 1,184 bytes including the engine. The
  adapter reuses the existing 528-byte sector per channel. Each
  diagnostic workspace occupied 5,120 bytes outside the test stack.
  The USB fixture used 92,783 image bytes and 25,268 of 32,768 stack
  bytes, including the host, reference and assertions. It consumed 90
  emulated CRC results and left the clock gated.

These figures include the command test harness. The register replay below
measures the recurrent foreground and interrupt stacks separately.

## Scheduled USB interrupt and register replay

The [binding](../../../mountweazle/probes/usb-pma/split_binding.rs) keeps one
scheduler across idle turns, USB completions and resets. The caller supplies
permanent storage, a monotonic clock and pin sampler, and a synchronous job
sink. Use the same attachment and settings as the scheduler. Service idle
turns regularly even when the host sends no packets. Memory monitoring
continues at whole seconds while the controller log uses the finer
scheduler clock. Control packets recheck safety without advancing POST
or pending media operations. A delayed memory scan cannot move log time backwards.

### Platform responsibilities

- Reserve separate aligned, zero-initialized 32-bit words for
  `_scheduled_irq_token` and `_scheduled_arena_peak` before enabling USB.
  Supply both stack guards. Use the default interrupt mapping with CAN
  off and only CTR, RESET and PMA overrun enabled on this controller.
- Route IRQ20 to `mw_split_irq` with the USBD base. The handler masks its
  vector and sources before publishing the saved mask. It never accesses
  the scheduler, packet memory or log.
- Call `mw_split_poll` from one privileged foreground owner. It consumes
  one saved mask or acquires idle ownership under PRIMASK. If an interrupt
  wins between the empty read and acquisition, the foreground leaves its
  token intact. The drive work runs with the caller's mask restored.
- A return of 1 completes a turn. On 2, schedule another turn. On 0,
  stop and drain. Keep outputs inhibited and the interrupt masked until
  the platform has acknowledged the fault, stopped the endpoints and
  restored the PMA table. Drain the same owner through
  `mw_split_bus_reset` before enabling the vector again. Reconfigure
  through EP0. A class reset affects only the addressed storage interface.

### Evidence and limits

The [register replay](../../../mountweazle/quality/phy/irq_replay.py) runs
as part of `python3 -B mountweazle/quality/phy/replay.py` in the ARM
emulator environment. It models endpoint status toggles, completion bits
cleared by writing zero, packet banks and NVIC enable and pending state.
It calls the Thumb handler at controlled instruction boundaries and
preserves a pending neighboring vector.

Both SCSI and UFI passed two-sector transfers interleaved with diagnostic
and CDC traffic, independent data at the same LBA on both drives, and
a completion arriving during pending-bit cleanup. The replay also covers
a preempted idle poll, masked re-entry, malformed handoff, live peer bank,
write protection during EP0 traffic, class reset during a pending write,
bus reset during endpoint rearm, and subsequent address and configuration
requests. An unrelated diagnostic reset preserves the pending floppy IN
ticket. A deferred sector consumes its preceding ACK exactly once.

| Local Thumb measurement | SCSI | UFI |
| --- | ---: | ---: |
| Foreground peak in bytes | 2,520 | 2,520 |
| IRQ20 handler peak in bytes | 8 | 8 |
| Maximum foreground instructions per call | 5,856 | 5,865 |
| Maximum handler instructions per call | 22 | 22 |

The original register link at `be1b9f8` used 79,570 bytes. The vector
link below runs the same direct tests and uses a separate startup stack.
The existing two-handler model charges a 36-byte exception frame and
alignment allowance, leaving 1,540 of 4,096 thread bytes and 972 of
1,024 interrupt bytes free. Both stacks retain their 64-byte guards.
Inlining the scheduled dispatch calls keeps the observed thread peak
below the warning threshold. The board link must measure its complete
call chains again.

The emulator supplies synthetic disks, register events and a virtual
clock. Instruction counts do not establish elapsed time. Physical vector
installation, board startup, live USB timing and drive operation remain
unqualified. No physical media or flash was changed.

## Board startup and USBFS_L vector replay

For #30, #31 and #32, run `python3 -B mountweazle/quality/phy/replay.py`
in the ARM emulator environment. The existing hosted linkage job runs
this command. The direct register tests still isolate the USB calls.
The [board replay](../../../mountweazle/quality/phy/board_replay.py)
additionally enters through the initial stack and reset words, then
executes the foreground loop and IRQ20 vector in the same Thumb image.

### Reset through enumeration

1. [The linker](../../../mountweazle/quality/phy/irq.ld) places the
   512-byte vector table at the V4.1 application base `0x08004000`.
   The emulator maps the 128 KiB application interval read-only for the
   CPU. The bootloader, guard page and persistent store are unmapped.
   Reset register values are supplied at the application boundary. This
   omits the installed bootloader and its handoff.
2. [Startup](../../../mountweazle/quality/phy/board.c) requires an emulator
   marker, a known profile, default interrupt mapping and a quiet controller.
   It reuses the [bounded reset clock transition](../../../mountweazle/probes/drive-sampling/reset_clock.c)
   to run at a modeled 216 MHz. It sets VTOR, checks priority 6, paints
   both runtime stacks, clears the mailbox and binds the synthetic drives.
3. USB uses the internal high-speed oscillator and the stock automatic
   calibration settings. The code verifies the source, comparison values
   and clock gates before releasing USB power-down and reset separately.
   It initializes and reads back the packet descriptor table and eight
   endpoint registers. Address zero is enabled only after interrupt setup.
4. [The reset entry](../../../mountweazle/quality/phy/board.S) switches to
   the process stack for the foreground and reserves the main stack for
   exceptions. Only IRQ20 is enabled. Its vector at offset `0x90` passes
   the USBD address to the shared handler. The emulator models exception
   entry and return, checks the stacked frame and preserved registers,
   and requires return to thread mode on the process stack.
5. A clean bus reset stops the pending job, restores banks, drains the
   existing owner and reopens address zero. A packet memory overrun
   leaves the device disabled. No retry or automatic board reset occurs.

Hardware references are the pinned AT32F403A reference manual Rev 2.06
(interrupt table and CRM_INTMAP §4.3.15), the vendor CRM header and
CMSIS device IRQ list, and the stock
[clock](../../../src/mcu/at32f4/stm32.c) and
[USB initialization](../../../src/usb/hw_usbd_at32f4.c) sequences.
The split interface uses the low-priority vector with CAN off.

### Local evidence

Both SCSI and UFI completed the short and full device descriptor reads,
address assignment after the status ACK, a split 121-byte configuration
descriptor, configuration, notification and GET_MAX_LUN on each storage
interface. The fixture uses Minimal POST and a simulated five-millisecond
scheduler interval. An interrupt after the foreground read an empty
mailbox deferred the command once and delivered it on the next turn.
Both drives preserved distinct data at the same LBA during concurrent
diagnostic and CDC traffic. A bus reset during a write revoked the lease.
After re-enumeration the previous sector was intact.

All 18 startup fault cases stopped with USB delivery disabled. These
cover the marker, profile, reset history, remapping, CAN, GPIO, pending
interrupts before and during startup, stale endpoint state, calibration,
PMA readback, crystal, PLL, clock switch, VTOR, priority, power-down
release and device address readback.

| Local Cortex-M4 replay | GCC C and assembly | Clang C and assembly |
| --- | ---: | ---: |
| Complete image in bytes | 81,878 | 82,354 |
| Startup stack touched in bytes | 10,452 | 10,452 |
| Recurrent thread peak in bytes | 2,520 | 2,520 |
| IRQ20 peak in bytes | 8 | 8 |
| Longest turn including reset handling in instructions | 12,103 | 12,066 |
| Vector and handler in instructions | 24 | 24 |

The standard GCC link grew by 2,308 bytes. Runtime stack peaks were
unchanged. The assembly vector adds two instructions. The emulator
provides a separate 32 KiB initialization stack, a synthetic state arena,
a virtual clock and host packet events. Neither compiler run establishes
real timing, oscillator accuracy, Windows driver behavior or physical
drive safety. The hardware mapping and guarded loader need separate
review before a live run. This test uses no physical USB, flash programming,
drive outputs or deployable USB identity.

## Guarded SRAM relocation for the integrated controller

The [board replay](../../../mountweazle/quality/phy/board_replay.py)
now runs twice, once at the application address and once in an isolated
224 KiB V4.1 SRAM model. Both links use the same Rust entry, clock setup,
assembly vectors and IRQ20 handler. The [linker script](../../../mountweazle/quality/phy/irq.ld)
selects the second placement only when the replay defines `mw_ram`.
There is no flash mapping in the SRAM run.

Copying the first layout would put its fixture at `0x20010000`, inside
the upload window. The 10,452 bytes touched during startup also exceed
the 8 KiB between the control area and the loader's entry stack pointer.
The reset stub masks interrupts and moves MSP before its first call.
The entry value is never used for a push. The post-initialization switch
to PSP for the foreground and MSP for exceptions is unchanged.

| Start | End, exclusive | Owner during this replay |
| --- | --- | --- |
| `20000000` | `2000E000` | Outside the replay, including the stock boot flag |
| `2000E000` | `20026000` | Existing 96 KiB image window, including 128 vectors |
| `20026000` | `20026020` | Eight control words, including synthetic time and the IRQ token |
| `20026020` | `2002602C` | Reserved at `aa1b114`, timer state in the timed follow-up |
| `2002602C` | `20028000` | Reserved, no entry stack use |
| `20028000` | `20030000` | Fixture reservation, 17,048 bytes used by both drives, workspace, log and controller |
| `20030000` | `20030040` | Startup guard |
| `20030040` | `20034040` | 16 KiB startup stack, retired before normal polling |
| `20034040` | `20035000` | Reserved |
| `20035000` | `20036040` | 64-byte guard and 4 KiB thread stack |
| `20036040` | `20036480` | 64-byte guard and 1 KiB IRQ stack |
| `20036480` | `20038000` | Reserved |

Addresses are hexadecimal. This model owns upper SRAM exclusively.
It cannot coexist with the stock stream ring, a previous SRAM probe or
a retained report in that space. Preserve any required evidence before
a future transfer. The emulated guard checks do not provide hardware
memory protection.

### Placement and replay checks

Run `python -B mountweazle/quality/phy/replay.py` in the ARM emulator
environment. The [SRAM replay](../../../mountweazle/quality/phy/sram_replay.py)
checks all handlers, the Thumb entry, linker symbols and the Rust fixture
size before boot. It stages only the image, eight control words and startup
guard using the existing 14-word write and 15-word read limits. Transfers
restart at each 1 KiB boundary. The complete 168 KiB from the vector base
through the last byte of SRAM must match the independently constructed
expectation, including every gap. Poison and stack paint are emulator
initial conditions, not extra transfer permissions.

The image becomes read-only before execution. Attempts to execute vectors
or constants are trapped separately from data permissions. The emulator
watches forbidden write ranges and compares the unused fixture space,
image and guards. A no-op Unicorn write callback covering legitimate
fixture stores changed conditional Thumb execution during initialization
and led to a bad return. Restricting callbacks to forbidden ranges kept
the nominal replay consistent with the uninstrumented run. A separate
virtual CPU executes real Thumb stores to verify the exclusions.

| Local link | Application and SRAM bytes each | Free in 96 KiB | Startup bytes touched | Foreground / IRQ peak bytes |
| --- | ---: | ---: | ---: | ---: |
| GCC | 81,908 | 16,396 | 10,452 | 2,520 / 8 |
| Clang | 82,384 | 15,920 | 10,452 | 2,520 / 8 |

The shared reset and symbol changes add 30 bytes to the preceding GCC
application link. Each SRAM build rejects 28 invalid cases, including
use of the old M1 loader, and catches 17 forbidden stores. Both profiles
repeat enumeration, two independent disks, CDC and diagnostic traffic,
preemption, cancellation of an in-flight write at USB reset and the
terminal overrun stop. All 18 startup fault cases still block enumeration.

### Controller-only handoff

This is an offline placement proof. The M1 payload identities remain
unchanged. At `aa1b114` the emulator supplied time and the descriptor had zero
VID/PID. The [timed follow-up](#timed-sram-controller-rehearsal) below
adds the private alternative and recovery rehearsal. A live session
still requires a separately reviewed image pin and transfer path. A fresh halt requires an exact proposal and
operator approval. A failed comparison stops the session.

Keep the ribbon and mechanisms disconnected. Start with GW USB out,
verify stock and the idle controller first, and require a separate
prompt before any USB connection. No physical media, write enable,
flash programming or UAC is needed for this proposed synthetic trial.

## Timed SRAM controller rehearsal

2027-01-01 UTC · Base `aa1b114`. M2 #30 T-DRV-02 through T-DRV-06,
#31 T-DRV-01 and T-CFG-04, #32 T-HW-02 and T-REL-01. The scope is the
V4.1 controller, two simulated drives and a diagnostic volume. No GPIO
drive job leaves the mailbox. The application-address link remains the
independent virtual-time control.

### Scheduler time and failure handling

The [SRAM clock](../../../mountweazle/quality/phy/board_time.h) polls the
24-bit SysTick downcounter at 27 MHz after the 216 MHz transition.
It takes no timer interrupt. The three words following the control area
hold the previous count, fractional ticks and consecutive stationary reads.
They are initialized on entry and retained across USB bus resets. A reset
cannot shorten a simulated motor delay by clearing accumulated time.

The startup check requires a decreasing nonzero value within 256 reads.
Each foreground turn checks the source, reload and elapsed ticks. The
replay allows 50 ms inclusive between polls. The next tick beyond that,
1,024 stationary polls, bad control or reload, and millisecond overflow
stop the instance with USB disabled and the job output withdrawn. Time
never wraps back to zero during a run. The 32-bit millisecond limit is
about 49.7 days. The counter wraps in about 621 ms. COUNTFLAG cannot
distinguish multiple full laps, so this check cannot replace an independent
watchdog or prove physical timing.

The [counter model](../../../mountweazle/quality/phy/time_replay.py)
supplies register values, including a rollover between VAL and CTRL
reads. It independently sums ticks and compares the published time.
Other cases include fractional carry, exact zero and reload, frozen
startup, missing timer enable, a full lap and a clock fault during a
pending write. Reviewed against the M1 HCLK/8 setup and rechecked the
pinned digests for AT32F403A/407 RM Rev 2.06 (system timer), Arm Cortex-M4
generic user guide §4.4 and USB 2.0 chapter 9, especially §9.6.7.

### Private enumeration

Run from the checkout with the ARM replay Python environment. The first
command is the ordinary CI path. The second is for isolated local use only.

```sh
python -B mountweazle/quality/phy/replay.py
MW_PRIVATE_SRAM=1209:0001 python -B mountweazle/quality/phy/replay.py
```

Follow the [private test exception](USB_IDENTIFIER_REQUEST.md#private-test-exception-2026-12-21).
Do not export the variable. The opt-in invocation rebuilds the scheduled
adapter and board objects for the temporary SRAM link only. The default
and application controls keep zero IDs. The root Makefile rejects the
variable. Wrong values are rejected by the script and by the individual
C and Rust compilation gates. The shared test pair confers no production
authorization. #66 remains separate.

The private device advertises the product `MountWeazle PRIVATE SRAM TEST`
and the 24-character controller serial. The existing domain-separated
serial function receives three synthetic factory words at startup.
Blank or erased words block attachment. The model independently computes
the expected serial, checks language, product and serial replies including
partial requests, and traps any UID read after initialization. Unknown
strings, unsupported language and zero-length reads stall. Reset and
re-enumeration must preserve the serial. No Windows binding is inferred.

### Transfer and independent recovery

The [packet rehearsal](../../../mountweazle/quality/phy/controller_recovery.py)
uses the existing in-memory Treedix model and a synthetic reconstruction
of the 919 page history. It never discovers devices. Each proposed transfer
binds the cold history, synthetic UID, bank, load address, control words and
image. The model enforces a single attempt, a low-first reset catch, exact
halted comparison, full 224 KiB SRAM comparison including adjacent bytes,
and readback of VTOR, PRIMASK, MSP, Thumb state and PC. The observed bytes
and entry state feed the Cortex-M4 replay.

Separate recovery sessions cover interrupted and short packets, corruption
outside the window, wrong PC, a frozen timer before USB startup and a lost
session during a simulated write. Recovery uses a fresh host session
against the surviving target model. Each case requires three matching
bank reads before one recovery pulse and two around stock resume, with
unchanged upload count. Wrong proposal, reuse, unexpected reset history
and corruption of any one of those five reads must stop at that check.
No interrupted job resumes. Hardware reset effects and stock execution
are modeled. The local test digest is not an operator approval.

| Local SRAM link | Image bytes | Window free | Fixture bytes | Startup stack | Longest turn, instructions |
| --- | ---: | ---: | ---: | ---: | ---: |
| GCC, timed zero IDs | 82,212 | 16,092 | 17,048 | 10,460 | 12,149 |
| GCC, timed private | 83,548 | 14,756 | 17,096 | 10,460 | 12,149 |
| Clang, timed private | 84,140 | 14,164 | 17,096 | 10,452 | 12,121 |

The 12 timer bytes are separate from the fixture. Both profiles retained
the 2,520-byte thread and 8-byte handler peaks. The assembly vector and
handler still took 24 instructions. The ordinary and private runs each
reject 29 invalid placement inputs and 17 forbidden stores in addition
to the 18 startup controls.

Before any physical trial, independently pin the exact bench build,
review the real loader and fresh-session recovery boundary, and verify
the current board, reset history, two 919 reads and host identity conflicts.
The model assumes a cold start. A previous watchdog flag requires a
coordinated restart. No physical action follows from this rehearsal.

## Controller-only SRAM trial review

2027-01-01 UTC · M2 #30, #31 and #32 · T-DRV-06, T-HW-02, T-REL-01.
Reviewed the private host path against the timed replay at
`191e7d2824b0142bef134049f68e8affb7fd8998`. The following candidate
includes the local transparent SCSI correction described below.
The trial remains pending. No board was accessed during this review.

### Windows request discovered in rehearsal

After a blocked WRITE(10), a six-byte REQUEST SENSE succeeded. The
equivalent zero-padded 12-byte envelope captured from Windows during M1
stalled bulk IN. The read-only planner normalized that envelope after
routing, but the scheduled foreground consumes the routed command directly.

[Split::command](../../../mountweazle/crates/core/src/split_usb.rs) now
applies the existing read-only opcode allowlist after interface and LUN
routing. Both planners see the same command. UFI, writes, nonzero tails
and unsupported widths retain their declared lengths. The
[host test](../../../mountweazle/crates/core/tests/split_usb.rs) checks
both LUNs, SCSI and UFI, including preservation of tag and host transfer.
The [ARM replay](../../../mountweazle/quality/phy/sram_replay.py) checks
both FAT12 boot sectors, a halted write on each LUN, endpoint clear,
failed status with the full 512-byte residue, then an 18-byte response
with sense key 07h and ASC/ASCQ 27h/00h. These write attempts are confined
to the simulator. The planned Windows session uses reads only.

### Image and loader boundary

* Rebuild in isolation with the private opt-in above. Only the GCC flat
  image is eligible. Its SHA-256 is
  `9441e17d37324b7e290e399d5b9a8a4b91f6f839d3610137eaa8ffdc85c3d9e6`.
  Independently check all 128 vectors and the three spans below. Stop on
  any build difference. The previous timed image, Clang variant and
  zero-ID controls cannot substitute. The M1 transfer allowlists stay intact.
* Never load the ELF by program header. The first LOAD describes 212
  bytes of headers at `0x20000000`, overlapping the stock boot flag.
  The checked flat image begins at `0x2000E000`. Require the flag to
  remain zero and compare **all 224 KiB** of SRAM with a pre-upload
  snapshot amended only at the three spans.
* A synthetic replay can assign Thumb state directly. The host reads it
  back from the halted CPU. Require VTOR `0x2000E000`, MSP `0x20028000`,
  PC `0x2001FFAA`, xPSR `0x01000000`, PRIMASK 1 and other packed special
  bits clear. Verify reset catch has been cleared before release. The
  startup code rejects a nonzero DEMCR. Leave debug enabled for this run
  so a fault breakpoint is observable.
* The private launch adapter and operator comparison are local session
  tools. No launcher, raw board ID, USB image or recovery dump enters a
  distribution. Approval binds the UID, bank, cold history, fresh nonce,
  exact span hashes and entry state. An image hash alone grants no release.

| Start | Bytes | Purpose |
| --- | ---: | --- |
| `0x2000E000` | 83,180 | Vectors, code and read-only data |
| `0x20026000` | 32 | SCSI control words, protection asserted at offset 12 |
| `0x20030000` | 64 | Boot stack guard |

The private packet exercise sent 83,276 bytes in 1,547 blocks. Each
block uses at most 14 words and stays within one 1 KiB MEM-AP window.
It joined two read-only preflights, the upload, the linked Cortex-M4
foreground, CDC status and diagnostic inquiry, and independent return
to stock. Separate checks rejected ten malformed images or containers,
stopped ten bad launches and rejected their reuse. Five partial or invalid
placements recovered separately. Unexpected history and corruption of
each of five recovery comparisons stopped the recovery sequence.
Fresh-session recovery never retries a transfer. The transport model
does not measure Windows HID latency or physical USB timing.

| Local build | Image bytes | Spare in 96 KiB | Startup stack bytes |
| --- | ---: | ---: | ---: |
| GCC zero IDs | 81,840 | 16,464 | 10,460 |
| GCC private | 83,180 | 15,124 | 10,460 |
| Clang private | 83,772 | 14,532 | 10,452 |

Both profiles retained 2,520 thread and 8 handler bytes in the replay.
The private fixture uses 17,096 bytes plus 12 timer bytes outside the
image. Existing stack and flash limits apply unchanged.

### Supervised sequence

1. Reconcile the candidate, Treedix path, saved UID and recovery package.
   Reconstruct 919 from the pristine pair and operations 911–915 and
   917–919. Compare with both 921 captures and the last selection read.
   Check for an existing private USB identity and record Windows baseline
   devices. Do not open an unrelated drive or port.
2. Confirm external GW power, direct debugger, GND, SWCLK, SWDIO and the
   verified orange RESET lead. Keep red insulated, USB 5V ENABLE, WRITE
   ENABLE, DFU and TXO–RXI open. No GW data cable, ribbon or drives yet.
   If the previous watchdog session is still powered, obtain approval
   for a cold start. Save work, eject DAPLINK and safely remove the
   debugger parent. Verify removal before disconnecting debugger USB,
   then turn off GW power. Wait 30 seconds dark. Power GW first, check
   its LED, then reconnect debugger USB. Allow two minutes to settle.
3. Require two independent read-only stock checks, cold `0x0C000000`,
   exact 919, locked idle controller and adequate throughput. For this
   trial allow at most 49 seconds per check. The rehearsal used 54,112
   host exchanges from launch preflight through idle verification. At
   the same mean cost per exchange as a full read, allow roughly eight
   minutes plus the decision within the existing 600-second limit.
   Actual packet costs differ. Do not extend deadlines to force a pass.
4. Ask before one low-first reset and halt. Verify stock vectors, history,
   identity and full bank. Ask separately at the exact proposal within
   90 seconds. Recheck the bank and halt before any upload. After release,
   verify clock, advancing scheduler, USB idle state, GPIO input modes,
   unchanged image, all three guards and controller lock. No drive job
   reaches GPIO. There is no watchdog fallback in this image.
5. Only after those checks and a separate prompt, connect GW data USB.
   Decline disk prompts. Identify the new composite parent by path, private
   product and expected controller serial. Match child interfaces, drivers
   and LUNs before reads. Expect 1.44 MB and 720 KB synthetic disks with
   Minimal POST, a separate diagnostic volume and CDC. Check protection,
   boot sectors, diagnostic reads and CDC status together. Do not rely on
   drive letters. No format, write, driver change or elevation is planned.
6. Close handles and safely eject, then confirm GW USB is disconnected.
   Obtain separate recovery approval. Use a fresh debugger session,
   three full matches to 919 before one low-first reset, unchanged history
   and two further matches around stock resume. Confirm running stock,
   locked controller and debug disabled. Stop on any discrepancy. A halt,
   timeout or unexpected reset requires diagnosis before proceeding.

## Controller-only startup stop

On 2027-01-01 UTC the private protected SCSI trial at `0a649a0` stopped
before GW USB attachment. Both cold preflights matched bank 919 in 48.32
and 48.31 seconds with history `0x0C000000`. The approved proposal
`2a7b6952` passed the halted checks, full SRAM comparison and entry checks.
The first running-state check failed. The GW data cable, ribbon and both
drives remained disconnected throughout.

The independent diagnostic found the deliberate `board_stop` breakpoint
at PC `0x2001FF9E`, LR `0x2001FE05`, after the call to `banks()`. CFSR and
HFSR were clear. The clock registers matched 216 MHz. CNTR, DADDR, BTABLE
and all eight endpoint registers were zero. ISTR read `0x0D00` (SUSP,
RESET and ESOF). That sample was taken after the halt. It cannot establish
which flags were present at the branch or exclude a packet memory check
failure. The 83,180-byte image, three guards and full 256 KiB bank matched.

An offline ARM replay with the byte-identical protected image reached the
loop with clear status. Injecting `0x0400`, `0x0800`, `0x0100` or `0x0D00`
separately on release of peripheral reset reproduced the startup stop
with the same LR. Before another trial, distinguish startup flags from
live bus events, test late arrivals and unexpected errors, and review
the host's zero-status idle check. Windows enumeration, protected disk
reads, diagnostics and CDC remain open.

The separately approved recovery matched bank 919 three times before
one low-first reset and twice around stock resume. Cold history stayed
unchanged. Stock ran with core debugging disabled and the session closed.
There was no flash write or second SRAM launch.

## USBFS startup status and disconnected idle

The V4.1 AT32F403A check uses the digest-verified Artery RM 2.06,
§24.5.3, pp. 441–442 ([pinned manual](reference-manifest.json)). USBFS
can report lost SOF after 1 ms and suspend after 3 ms without traffic.
Both can recur while waiting for the operator to connect the data cable.

With IRQ20, CNTR and DADDR off, sample status once. At startup accept
only RESET, suspend and lost SOF. For a live drain require RESET and
permit accompanying suspend, lost SOF, SOF and wakeup. Write zero only
to sampled flags. Reject remaining RESET, transfer, error, overrun or
unexpected status before arming. Only suspend and lost SOF can remain
during the disconnected idle checks, including both host observations.
A second event on an already-set bit cannot be counted separately.

The GCC and Clang ARM replays cover each startup flag alone, the observed
combination, idle recurrence, a subsequent bus reset with frame and wakeup
flags, and 25 negative startup cases. These include reset and error
arrivals during acknowledgement, stuck reset and reset during arming.
The protected GCC image is 83,280 bytes with 15,024 bytes spare. The
independent host comparison binds its exact digest, entry, vectors,
protected SCSI setup and guards. Earlier image approvals do not carry over.

Proposal `03e9cf83` passed two consecutive cold 919 captures (48.31
and 48.32 seconds), the halted checks, full SRAM comparison and entry
checks. The running-state check stopped the trial before GW USB attachment.
The first diagnostic found PC `0x20020002` at the deliberate breakpoint,
LR `0x2001FE79` after the call to `banks()`, clear HFSR and CFSR, cold
history unchanged, all endpoint registers zero and ISTR `0x0D00`.
The image, three guards and all 256 KiB of 919 matched.

A second session confirmed the same halt and bank. All 32 low halfwords
of the packet table matched. At the failed comparison, R1 still held
`0x3220` and R2 pointed two bytes past the start of the endpoint array.
In this exact GCC image the first endpoint store at `0x2001FBA2` was
followed by the read at `0x2001FBA4` and the mismatch branch at
`0x2001FBA8`. R4 had already been restored, so the later zero reading
cannot establish the original readback value. A reset during setup and
a dropped write can both explain the observation.

Separate emulator cases drop the EP0 write or apply USB reset immediately
after it. Both stop with no address or enabled interrupt and a correct
packet table. The offline GCC rebuild matched the exact hardware image.
Capture the first EP0 readback and status on either side of the store
before changing the initialization order. Never replay a toggle write
blindly.

The approved independent recovery passed three full comparisons before
a single low-first reset and two around stock resume. Reset history stayed
at `0x0C000000`. Stock ran with core debugging disabled and the debugger
session closed. No retry, flash write, GW USB attachment or drive action.

## First EP0 store and readback trace

The timed SRAM fixture records eight words at `0x2002602C–0x2002604B`,
after the SysTick state. The loader writes no additional bytes. At startup
the CPU invalidates the marker, checks the empty endpoint and samples
ISTR. It writes `0x3220` once, reads EP0 immediately, samples ISTR again
and rereads EP0. A mismatch adds a bounded settling interval before the
last EP0 and ISTR samples. The first mismatch still blocks enumeration.

| Word | Meaning |
| --- | --- |
| 0 | Completion marker `0x45503031`, published last |
| 1–2 | ISTR before the store and the requested endpoint value |
| 3–4 | Immediate EP0 readback and ISTR |
| 5–7 | Second EP0, final EP0 and final ISTR |

Live bus reset does not replace the startup record. The emulator checks
the exact words on success, dropped write, intervening reset and delayed
visibility, plus preservation across bus reset. The trace can distinguish
these modeled cases. It cannot establish the ordering of events within a
single sampling interval.

On 2027-01-02 UTC the GCC and Clang replays passed. The pinned GCC image
used 83,420 bytes, leaving 14,884 bytes free. The disassembly places a
single EP0 store at `0x2001FC2A`, the load at `0x2001FC2E` and the next
status load at `0x2001FC32`. Both preflight captures matched bank 919
in 48.37 seconds each. Proposal `eb29615d` passed halted admission, full
SRAM placement and entry checks. Running-state verification stopped
before GW USB attachment.

The independent capture at the deliberate stop (`0x2002008E`) found
`45503031 00000000 00003220 00000000 00000000 00000000 00000000 00000000`
in word order. All three EP0 reads returned zero. No sampled status showed
RESET. ISTR read `0x0D00` later while halted. This matches the dropped-store
model, without establishing why the register stayed zero. The image,
three guards, cold history and bank 919 matched.

The digest-verified [AT32F403A references](reference-manifest.json)
give a sequencing lead. RM 2.06 §§24.3.1–2 and 24.5.5 describe core
enable and EP0 setup. In the Artery library at `ff2e35be`,
`usb_dev_init` enables CEN before interrupts and `usbd_reset_handler`
opens EP0 on bus reset. Stock `src/usb/hw_usbd_at32f4.c` also configures
EP0 on reset, but writes DADDR afterwards. This fixture expected EP0
to work with CEN clear before a host reset. Compare gated startup with
CEN enabled and defer endpoint activation to bus reset before relying
on that assumption. Retain single-store and readback checks.

Independent recovery matched all 256 KiB of bank 919 three times before
one low-first pin reset and twice around stock resume. Cold history stayed
at `0x0C000000`. The debugger session closed with stock running and core
debugging disabled. No flash writes, physical drive actions or retries.

## USB core enable and first host reset

The scheduled V4.1 adapter prepares the PMA table with interrupts off
and verifies all eight endpoint registers are empty. It enables the
USB core at address zero before arming IRQ20. The foreground services
the clock while waiting for the first interrupt token. On RESET it
initializes and verifies the endpoints with CEN set. Subsequent resets
preserve the first EP0 trace. A failed drain disables the core. The
unscheduled adapter still requires DADDR zero during drain.

The ARM model ignores endpoint writes before enable and RESET as a
conservative approximation. The experiment changed both conditions
together, so it cannot establish which was necessary. A peripheral
RESET indication can precede cable attachment. Replay covers that case,
a subsequent host reset, eight endpoint writes per successful reset,
idle masking and restoration, and delayed, dropped and interrupted EP0
readbacks. Both ARM replays passed.

The protected 83,544-byte SRAM image for proposal `fab7bfe2` had SHA-256
`6787d7f27d9089a0a6e090ef34eb640855d548f59350a163cc93f78d1b6ce7d3`.
Two independent preflights matched bank 919 in 48.33 and 48.34 seconds.
Placement and running checks passed. The original idle check stopped
at NVIC ISER0. A separate capture found all endpoints initialized while
GW USB was disconnected. The EP0 trace was
`45503031 00000000 00003220 00003220 00000000 00003220 00003220 00000000`.
The foreground parks IRQ20 and USB sources during polling. A second
read-only session observed IRQ20 enabled in 40 of 128 samples and USB
sources enabled in 34 of 128 separate samples. Both showed transitions
from masked to enabled. These asynchronous reads do not measure duty
cycle. Future admission checks should distinguish the two idle states
and require restoration during polling.

Windows bound usbser and both USBSTOR interfaces before any storage
children appeared. With the cable attached, the first snapshot showed
DADDR `0xC2`, ISTR `0x0300`, EP0 `0x5250`, EP6 `0x0016` and EP7
`0x5007`. Both diagnostic directions were stalled. The timer advanced,
EP0 later read `0x7220`, the trace held, and the image, three guards and
bank 919 matched. Windows eventually showed A: and B: and two healthy
sfloppy children (LUN 0 1.44 MB, LUN 1 720 KB). MI_03 reported Code 10
with status `0xC0000001` and no disk child. The snapshots do not identify
the triggering command. Capture the first diagnostic wrapper and the
control and recovery sequence before attributing the delay to a specific
request. No volume content, write protection or CDC traffic was qualified
on Windows. Normal composite eject succeeded on the first attempt.

After cable removal, independent recovery matched all 256 KiB of 919
three times before a single low-first reset and twice around stock
resume. Reset history stayed at `0x0C000000`. Stock is running with core
debug disabled. No flash writes, drive actions or retries occurred.

## Diagnostic storage enumeration and recovery

| Issue | Offline check | Remaining controller evidence |
| --- | --- | --- |
| #30 | T-SYS-02 protected A/B survive independent diagnostic recovery | Both Windows floppy nodes and readable media |
| #31 | T-SYS-03 separate diagnostic and floppy LUN identities | Measure attachment delay separately from motor timing |
| #32 | T-REL-01 controller-only SRAM, guarded trace and bank recovery | MI_03 binding, no drive actions, five bank comparisons |

Compared the digest-verified [Artery library](reference-manifest.json)
for AT32F403A/407 v2.2.3 at `ff2e35be`. The composite CDC/MSC example
has one storage interface. MountWeazle has two, with separate recovery
state and local LUN numbering.

* `usbd_int.c:usbd_reset_handler` opens both EP0 directions on RESET.
  The board adapter now follows this ordering after core enable.
* `cdc_msc_class.c:msc_class_setup_handler` handles GET_MAX_LUN and BOT
  reset. Its CLEAR_FEATURE path closes and reopens the endpoint.
  `usbd_core.c:usbd_clear_stall` clears the direction's data toggle and
  can rearm OUT immediately. Our transport verifies stopped DATA0 and
  waits for the control status ACK before rearming. Preserve the latter
  ordering so an aborted clear cannot release pending data.
* `msc_bot_scsi.c` checks wrapper length, signature, LUN and command
  length. Its stall policy depends on transfer direction and state.
  Keep the project's strict interface-local LUN limits and distinguish
  invalid framing from a phase-error status. A padded SCSI CDB still
  travels inside a 31-byte wrapper.

The opt-in private link reserves 128 bytes at control offset 80.
Words 0–1 count diagnostic wrappers and report the halt (1 IN, 2 OUT,
3 both). Words 2–9 and 10–17 retain the first and latest wrapper up to
31 bytes with the received length in byte 31. A dual halt freezes these
fields. Words 18–31 retain the latest seven SETUP packets across reset.
Read only on the isolated synthetic fixture. No sector data is logged.

The ARM replay reproduced the dual halt with unsupported diagnostic LUN 1.
An additional 30-byte wrapper matched EP6 `0x0016` and EP7 `0x5007`
exactly. A no-data INQUIRY phase error produced `0x0056` and `0x5007`
after status ACK. The toggle difference depends on previous traffic.
All three recovered after BOT reset and the two endpoint clears.
A 12-byte zero-padded INQUIRY succeeded. None of these synthetic cases
identifies the actual Windows request.

The private verifier checks either a pre-RESET wait with all endpoints
empty or the exact initialized bank, EP0 trace and sampled IRQ20 and
USB mask restoration. Both paths passed host rehearsals. Seven negative
cases rejected invalid states. The private link used 83,796 image bytes
and 17,096 fixture bytes. The trace takes 128 bytes of reserved SRAM.

### Captured diagnostic wrapper and packet memory mapping

On V4.1 the 83,796-byte protected SRAM build (proposal `6e9cd7de`)
passed idle verification. The two cold preflights took 48.44 and 48.39 s.
The first diagnostic OUT count was 31. All 31 bytes seen by the parser
were zero, including the signature. The invalid wrapper led to a dual
halt. Four samples agreed. EP6 and EP7 read `0x0016` and `0x5007`.
The SETUP history included a clear of endpoint 0x86 and another
configuration attempt. This trace describes CPU-visible data only.
It cannot establish the bytes Windows sent on the wire.

Windows recorded both storage interfaces at 04:39:41 UTC on 2027-01-02.
The only new USBSTOR children were the two synthetic floppies at
04:41:43.099 and 04:41:43.106. No diagnostic disk appeared. The 122 s
delay is consistent with the host waiting on recovery. The exact timeout
is unknown. Eject succeeded on the first attempt. The timer advanced,
image, guards and 919 matched and no CPU fault was reported.

The measured CRM_MISC1 was `0x02000000`. The pinned Artery v2.2.3
CRM header (offset 0x30, bit 24) and USB packet buffer mapping routine
show that USBBUFS was clear. The previous board adapter used the
512-byte region at `0x40006000` for a 592-byte layout. EP6 IN occupied
logical bytes 464–527 and EP7 OUT occupied 528–591. An intact descriptor
table therefore did not prove payload access. Earlier emulation mapped
a whole page at that address and missed the overflow.

Independent recovery passed three 919 comparisons before a low-first
reset and two around stock resume, preserving cold history. Core debug
was disabled and the session closed. No flash writes or physical drives.

The corrected image follows Artery `usb_usbbufs_enable` and the earlier
[expanded memory check](STOCK_BENCH.md). It selects USBBUFS with CAN
clocks off and uses `0x40007800` consistently in C and Thumb assembly.
The ARM model keeps the expanded page inaccessible until selection and
clock readback, traps accesses outside the layout and rejects a stuck
default mapping before enumeration. The previous default page is unmapped.
The private host verifier also checks CRM_MISC1 at idle.

Offline, replaying the CPU-visible zero wrapper reproduced both stalls
and the trace prefix exactly. A valid diagnostic READ(10) transferred
eight packets with the final 55 AA signature beyond the old bank.
Both idle rehearsals, 26 startup fault cases and 42 SCSI / 38 UFI
cases passed. The corrected protected image remained 83,796 bytes
(14,508 free), SHA-256
`341a282c888ad8db9898f08085e0887d352e7d95537775f5e058f57b28ec7564`.

### Expanded packet memory on Windows

On 2027-01-02 UTC the same V4.1 ran the corrected image above from
SRAM at revision `7cbb5ef` (proposal `89adcc90`). Both independent
preflight reads matched bank 919 with cold history `0x0C000000`.
The user saw A: and B: promptly. Relative to the Windows composite
parent arrival, CDC appeared at +44 ms and the two storage interfaces
at +58 and +73 ms. The 1.44 MB, 720 KB and diagnostic disk children
arrived at +319, +323 and +325 ms respectively. These timestamps
measure device arrival, not when Explorer painted the icons.

With CRM_MISC1 at `0x03000000`, the first diagnostic wrapper had the
USBC signature, 31 bytes and an INQUIRY for 36 bytes. The last of
141 recorded commands was READ(10) for sector 2051. The heartbeat
advanced through the attached read, the image and three guards matched
and the entire flash bank still matched 919. This supports the packet
memory diagnosis for the previous delay on this host.

Both floppy handles reported ERROR_WRITE_PROTECT. Windows reported
512-byte sectors, with 2,847 single-sector clusters on A: and 713
two-sector clusters on B:. CDC STATUS returned journal pending.
Windows mounted the read-only 4 MiB GPT diagnostic disk's MOUNTWEAZLE
volume without a letter. The first STATUS.TXT check read three bytes
but expected `synthetic` from the wrong fixture. ARM replay of the
exact image returned `irq` at sector 2051.
The host recorded only the length, so the three live bytes remain
unconfirmed. Normal safe eject passed on the first attempt and
Windows reported the controller held for removal.

After GW USB disconnection, independent recovery passed three full
bank 919 checks before one low-first reset and two around stock resume.
Reset history remained `0x0C000000`. Stock was verified running, core
debug was disabled and the debugger session closed. No flash writes
or physical drives were involved.

### Concurrent reads across a USB reset

M2 #30–32, T-DRV-06, T-HW-02 and T-REL-01. At `e8270b1` the
protected SRAM replay holds CDC STATUS and both storage replies
unacknowledged before host reset. After reconfiguration it checks
that no old IN packet remains ready. It alternates floppy and
diagnostic packets with the CDC reply held, checks both completion
tags and consumes the pending console reply last. The two completed
rounds verify both boot sectors, the STATUS.TXT root entry, cluster
and size, and the three bytes `irq` with zero sector padding.

Standard and private ARM replays passed, including 26 startup fault
cases, 42 SCSI and 38 UFI cases each. The private candidate remained
byte-identical to the 83,796-byte image above. No physical drive
commands or flash writes are part of this package.

The same continuously powered V4.1 passed two new independent bank
919 reads in 48.31 and 48.32 seconds with cold history `0x0C000000`.
Proposal `9dba15d6` passed SRAM readback, idle and guard checks.
Windows again showed A: and B: promptly. After verifying the private
composite, both USBSTOR interfaces, the CDC port and all three children,
the host sent one STATUS query. Before reading the reply it matched
all three bytes of STATUS.TXT to `irq` on the letterless read-only
MOUNTWEAZLE volume and confirmed both floppy mappings, write protection
and filesystem geometry as above. CDC then returned `journal pending`.
Normal safe eject succeeded on the first request.

The Windows test confirms application-visible results. Windows may
buffer the serial reply and cache filesystem reads. Only ARM replay
held packets at the endpoint, inspected raw boot sectors and injected
a reset during the transfers.

After cable removal the independent recovery verified three full bank
919 matches before one low-first reset and two around stock resume.
History remained `0x0C000000`. Stock was running, core debug disabled
and the session closed. No physical media or flash writes.
