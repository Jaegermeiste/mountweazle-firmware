# M2 hardware-independent preparation

The owner authorized parallel simulation for [#30](https://github.com/Jaegermeiste/mountweazle-firmware/issues/30),
[#31](https://github.com/Jaegermeiste/mountweazle-firmware/issues/31),
[#32](https://github.com/Jaegermeiste/mountweazle-firmware/issues/32) and
[#33](https://github.com/Jaegermeiste/mountweazle-firmware/issues/33).
M1 takes priority. [M1 exit](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11)
still blocks integration and qualification. M5 is deferred. Keep all timing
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
