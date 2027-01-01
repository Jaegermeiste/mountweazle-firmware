# M2 offline exit review

**Open.** Parent #4, exit #12. Review baseline
[ff0a238](https://github.com/Jaegermeiste/mountweazle-firmware/commit/ff0a2381f0b6d7fadd56dc0867e917dfbbf405f1)
plus this offline package. Apply the [M2 gate](../ROADMAP.md) to
independent operation, non-overlapping motor startup and safe failure.
None of the simulation results establish connector voltage, drive timing,
inrush, transfer integrity or media safety.

## Acceptance map

| Issue | Tests | Reproducible evidence | Remaining acceptance |
| --- | --- | --- | --- |
| #30 | T-SYS-02, T-DRV-06 | [Routing and ownership](M2_SIMULATION.md#integrated-simulated-drive-results), third simulated unit, invalid topology, cancellation and stale ticket rejection. | Trace each physical select, motor and shared line against role and connector. |
| #30 | T-DRV-02, T-DRV-03 | [POST and handoff](M2_SIMULATION.md#drive-ownership-at-post-handoff), serialized start, cancellation, missing INDEX and isolated failure. | Trace the ordered motor commands and startup windows during POST, concurrent requests, cancellation and reset. Verify either mechanism can remain available independently. |
| #30 | T-DRV-04, T-DRV-05 | [Recovery](M2_SIMULATION.md#interrupted-motion-and-bounded-recovery) and [independent spindles](M2_SIMULATION.md#independently-timed-spindles). Bounded travel, stuck sensor, 300/360 RPM, lost and delayed edges. | Confirm safe homing bounds and step timing, then measure speed, settle time and jitter on known expendable media. |
| #31 | T-SYS-03, T-DRV-01, T-CFG-04 | [Profiles](M2_SIMULATION.md#checking-profiles-from-the-simulated-diagnostic-disk). Portable no_std core, catalog and custom values, override bounds, conflict rejection, unit and instance matching. | Confirm the actual model, revision, wiring and supported limits. Lab profiles are synthetic. |
| #32 and #92 | T-HW-02, T-REL-01 | [Selection shutdown](M2_SIMULATION.md#interrupted-selection-and-electrical-inhibition) and [clock loss](M2_SIMULATION.md#external-clock-failure-during-simulated-selection). C and Rust reject unsafe intent. Thumb replay releases select pins and cannot resume work. | Independent electrical captures, real detector and watchdog behavior and separate sacrificial-media approval. No physical write authority. |
| #32 | T-LOG-04 | [Journal loss](M2_SIMULATION.md#journal-loss-and-repeated-resets). Reads and diagnostics survive degradation while writes are denied. | Verify with the integrated target under load. |
| #33 | T-HLT-01, T-HLT-02, T-HW-03 | [Controller POST](M2_SIMULATION.md#controller-post-combinations-and-fault-containment) and [measurements](M2_SIMULATION.md#controller-measurements-in-the-simulated-mount). Source, units and unavailable states are explicit. | Connect target measurements and compose existing maintenance status without losing errors. |
| #33 | T-HLT-03, T-HLT-04 | [Mechanism observations](M2_SIMULATION.md#mechanism-health-during-simulated-reads) and [checkpoints](M2_SIMULATION.md#recovering-mechanism-statistics-after-an-interruption). Synthetic interruptions, replacement, reset and correlation. | Qualify real timing thresholds, identity provisioning, replacement history, physical persistence and wear. |
| #33 | T-LOG-03, T-SEC-02 | [Report snapshots](M2_SIMULATION.md#bounded-diagnostic-health-reports). Boot-relative order, corrected and absent UTC, all eight identifier policies, no raw correlation keys. | Check host refresh and every production export surface, including logs and restored identity. |

## Staggered startup for #30

See [Classic POST qualification](M2_SIMULATION.md#classic-drive-post) for the simulated sequence, drive settings and health evidence.

The owner clarified that the purpose of T-DRV-02 is to spread startup
load by sequencing the drives as a BIOS would. On cold startup or genuine
fresh attachment, check logical A first. Confirm TRACK 0 or attempt bounded
homing if needed. Complete its checks or safely isolate a local failure
before checking B. Skip media-dependent checks when no disk is present.
A USB reset or ordinary resume must not restart POST.

Record timestamped motor control changes at the hardware interface,
logical roles, physical units, settling deadlines and POST outcomes.
Check that competing requests cannot start both motors together or bypass
the configured startup interval. Both may spin once startup is complete.
This verifies command timing without measuring current. It makes no claim
about peak amperage or the shape of either drive’s current transient.

## Guide review for #53

Compared the [local page draft](M2_DRIVE_GUIDE_DRAFT.md) with
wiki revision `ede1ba2d5fce968d2af6f83ad8d2031a91deaaeb`,
[Hardware setup](https://github.com/Jaegermeiste/mountweazle-firmware/wiki/Hardware-setup)
and [Understanding settings](https://github.com/Jaegermeiste/mountweazle-firmware/wiki/Understanding-settings).
Use the draft as a wiki page with the existing wiki-relative destinations.
It remains unpublished.

| Reader question | Walkthrough and remaining check |
| --- | --- |
| Which drive do I choose? | Follow the ribbon illustration, check the physical label and unique unit and instance settings. Supply the release-specific profile catalog before publication. |
| Why is one light on? | Follow the startup diagram. Spinning and selection are distinct. Confirm actual lamp behavior by model before adding any promises. |
| Why is only one drive visible? | Compare Explorer’s main pane, active bindings, controller status and per-drive checks. A missing INDEX alone cannot identify the cause. |
| What if a profile fails? | Follow the settings, backup and help links. Confirm override removal and previous-set recovery against the supported activation procedure. |

At publication, link from Home, Hardware setup, Understanding settings
and the sidebar. Check diagram rendering and accessible text on GitHub.
Repeat the beginner walkthrough against supported firmware before closure.

## Consolidated remaining evidence

1. **No actuation.** Use the [connector plan](M2_SIMULATION.md#watchdog-recovery-and-connector-observation)
   for the unpowered checks and stock baseline. Retain the earlier 256
   idle samples separately. Record the actual drive labels, cable and
   available equipment. This stage involves PC USB and bench power.
2. **Independent measurement.** Resolve EXP-09 and EXP-11 with
   instrumented firmware and actual drive responses where applicable.
   The proposed independent connector recording for #32 remains a separate
   review item. No recorder is available on this bench. A multimeter and
   SWD cannot rule out brief cable-side pulses. Review the loader, reset path, electrical
   inhibition and independent recovery first.
3. **Drive and media evidence.** Separate approval is required before
   attaching drives, running motors, moving heads or using sacrificial
   media. Keep the ordinary read-only and fault-containment work together
   where safe. Physical writes and real clock disturbance remain separate
   decisions. No physical experiment follows automatically from this review.
4. **Integration and sign-off.** Recheck the production resource budgets,
   telemetry retention, user-facing status, privacy and documentation.
   Link the reviewed revision and evidence to #12 and #4. No UAC is expected
   for current offline checks. Any live host changes need separate review.

## Next bench session

[Offline transfer and POST evidence](M2_SIMULATION.md#pre-bench-transfer-and-empty-drive-post)
supplements the acceptance map. No live action is authorized by this plan.

| Stage | Evidence to collect | Boundary |
| --- | --- | --- |
| #31 inventory | Photograph controller revision, U3/U4 markings, both sides of the twist, marked pin 1, FD-505 label, select and motor straps, and power arrangement. | Inspect loose parts without changing straps. No cable or power change until explicitly coordinated. |
| #32 unpowered checks | Record shorted-lead baseline, open WRITE ENABLE, routing and continuity results per the [meter plan](M2_SIMULATION.md#staged-plan-for-the-available-multimeter-and-treedix). | Only on confirmed de-energized, accessible connections. Unknown readings stay unknown. |
| #30/#32 baseline | Record two independent stock matches to 919, reset history, identity and debug release. | No drive or ribbon attached. No active image. |
| #32/#92 later passive rehearsal | Review the 2,000-byte passive watchdog control, retained capture and stock recovery for physical use before considering any active loader. | Current sampler is passive. The monitored select fixture is excluded. A missing report cannot count as a pass. |
| #30–33 later mechanism session | Capture role, unit, model, policy, media state, timestamped starts, TRACK 0, step count, return, INDEX period, status and peer availability. | Separate approval for attachment, motion and expendable media. Keep physical writes separate. |

For the [reported FD-505 102-U](../HARDWARE.md), first confirm whether
the existing 5¼-inch A and 3½-inch B mapping still applies. The TEAC
FD-505-000 archive includes installation diagrams on PDF pages 11–12
and 21–22 showing how one connector serves both units. The diagrams
describe alternatives. Do not transpose jumper settings to 102-U by
analogy. Keep cable placement, select and motor pairing, logical role
and Windows letter as separate observations. Test one role at a time by
policy on the same assembly after authorization. Never assume that
disabling one role electrically isolates half the combo drive.

Reference check against the pinned manifest, `reference_cache.py board.zip
teac.pdf`, passed for GW_V41_231112 and the TEAC scan. The exact 102-U
strap and timing limits remain open under EXP-09. EXP-11 startup spacing
uses motor command timestamps. No current trace is required for T-DRV-02.

**Decision still needed for #32.** The available meter can check static
routing. It cannot rule out transient pulses. Keep the existing inhibition
gate until the owner reviews the acceptable evidence for read-only
attachment. A possible limited scope is to record open-link continuity,
physical write protection and controller fault traces separately, leaving
connector transients explicitly unverified. This would need an approved
change to the current connector gate. It cannot close T-HW-02 or authorize
physical writes. The sacrificial-media requirement remains separate.
