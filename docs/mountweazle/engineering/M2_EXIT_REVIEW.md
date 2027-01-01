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
