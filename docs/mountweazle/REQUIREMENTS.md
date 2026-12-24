# Requirements Baseline 1.0

Approved 2026-12-10. Normative requirements below use SHALL semantics. V1 means required for first stable release; Future means accepted direction, not a V1 gate. All implementation and test statuses are unverified. Acceptance criteria are proposed operationalizations of approved requirements; refine via review, never weaken the requirement silently. See [scope and decisions](DECISIONS.md), [test plan](TEST_PLAN.md), and [machine-readable traceability](TRACEABILITY.csv).

**T-USB-02 amendment 1 · Owner approved 2026-12-20.** Direct Windows 11 evidence replaces the mandatory TEAC comparison. The [measurement plan](engineering/M1_DIRECT_IDENTITY.md) records the rationale and limits. MW-USB-02 and all other requirements retain their original scope.

## SYS

### MW-SYS-01 — Native storage

**V1 · M3** — Expose physical floppy media through inbox Windows 11 storage drivers, targeting genuine A:/B: floppy behavior without custom drivers, host shims or compulsory companion software.

**Acceptance (T-SYS-01):** Demonstrate driver binding, two independently mountable physical disks, actual drive letters A/B when available, read/write/format and media changes on Windows 11; record any deviation as a blocker.

### MW-SYS-02 — Platform

**V1 · M2** — GW V4.1 first; two configured physical mechanisms initially; address and LUN architecture extensible beyond two subject to board resources.

**Acceptance (T-SYS-02):** Simulated third unit uses generalized mappings; actual V4.1 two-unit mapping passes; unsupported hardware rejected.

### MW-SYS-03 — Portability

**V1 · M2** — Keep host presentation separate from codecs and drive management; use standards-based USB and documented compatibility profiles; Linux and macOS future formal targets.

**Acceptance (T-SYS-03):** No Windows-specific dependencies in common Rust logic; OS compatibility observations recorded separately.

### MW-SYS-04 — Identity

**V1 · M8** — Independent MountWeazle identity, full upstream attribution; no implied endorsement.

**Acceptance (T-SYS-04):** Product metadata, documentation and release manifest identify both projects.

## HW

### MW-HW-01 — Baseline

**V1 · M0** — Preserve upstream C MCU startup, clocks, timer/DMA, low-level USB and flux operations wherever practical; keep stock build and recovery path.

**Acceptance (T-HW-01):** Build stock and native targets; compare legacy capture timing and recover stock firmware with approved procedure.

### MW-HW-02 — Safety

**V1 · M2** — Honor physical WP, board write-enable and validated mechanical/electrical limits in all modes.

**Acceptance (T-HW-02):** Fault injection plus sacrificial-media hardware tests show write gate inactive under every prohibited condition.

### MW-HW-03 — Resource envelope

**V1 · M2** — No assumed additional sensors; only report measured or derived data supported by V4.1 hardware.

**Acceptance (T-HW-03):** Unavailable metrics marked unavailable; no fabricated current or voltage measurements.

## DRV

### MW-DRV-01 — Profiles

**V1 · M2** — Separate configurable mechanism profiles from media and filesystem profiles; support validated user definitions without recompile and overrides.

**Acceptance (T-DRV-01):** Load built-in and custom profile; reject unsafe and inconsistent values; report declared versus verified capability.

### MW-DRV-02 — Spindles

**V1 · M2** — Independent motor state and serialized startup with configurable delay/settling; avoid overlapping inrush.

**Acceptance (T-DRV-02):** Instrument motor signals under concurrent requests, reset and cancellation; no overlapping startup windows.

### MW-DRV-03 — POST

**V1 · M2** — Sequential A then B non-destructive mechanism POST on genuine startup/fresh attach, not ordinary suspend/resume or bus reset.

**Acceptance (T-DRV-03):** Capture sequence; no media is skipped/unavailable for media-dependent checks; one failing drive does not disable other.

### MW-DRV-04 — Homing

**V1 · M2** — Check TRACK0 first, bounded seek/home within profile, avoid end-stop abuse; optional limited edge verification.

**Acceptance (T-DRV-04):** Simulate stuck sensor and out-of-range seek; time out safely; hardware home test.

### MW-DRV-05 — Motor telemetry

**V1 · M2** — Measure index periods, spin-up, RPM stability/jitter when media/index available; no absent-media conclusion solely from missing index.

**Acceptance (T-DRV-05):** Known RPM fixture and no-index cases produce appropriate metrics/status.

### MW-DRV-06 — Isolation

**V1 · M2** — Serialize shared physical flux engine and select bus; independent idle timers, safe abort and shutdown.

**Acceptance (T-DRV-06):** Concurrent work, cancellation, reset and faults never leave write gate asserted or wrong drive selected.

## MED

### MW-MED-01 — Detection

**V1 · M3** — Automatic physical media/encoding/data rate/geometry detection with explicit overrides; distinguish observed from declared.

**Acceptance (T-MED-01):** Fixtures and hardware cover formatted, unformatted, absent, ambiguous, unreadable and override cases.

### MW-MED-02 — Generation

**V1 · M3** — Track media changes per unit via validated DISK CHANGE semantics and bounded probes; invalidate caches and pending operations.

**Acceptance (T-MED-02):** Remove/replace during reads and writes; no stale data or stale write authorization; no polling-induced incessant spin/seek.

### MW-MED-03 — Compatibility

**V1 · M3** — Validate drive/media read, write and format compatibility independently of filesystem; unknown FS permits raw block write if safe.

**Acceptance (T-MED-03):** Test compatible unknown FS, ambiguous geometry, mismatched TPI/density and physical WP; unsafe writes rejected.

### MW-MED-04 — Capability

**V1 · M3** — Classify block RW/RO, format-only, translated RO/RW (future), raw-flux-only and unsupported media.

**Acceptance (T-MED-04):** Duplicate IDs/weak bits/ambiguous layout never silently presented as safe writable blocks.

### MW-MED-05 — Fingerprint

**V1 · M3** — Configurable media fingerprint/history correlation enabled by default; never treat fingerprint as unique or substitute for change signal.

**Acceptance (T-MED-05):** Opt-out, clones, modified disks and collision cases tested; provenance recorded.

### MW-MED-06 — Formats

**V1 · M3** — Support applicable IBM PC floppy formats on V4.1; profile-specific read/write/format matrix, MFM first and PC FM where applicable.

**Acceptance (T-MED-06):** Acceptance matrix for 720K/1.44M/1.2M and 360K read, other claimed PC formats; do not claim unsupported 48-TPI writes.

### MW-MED-07 — Codecs

**Future · F1** — Extend modular codec/profile system to non-PC recordings and exotic formats.

**Acceptance (T-MED-07):** New codec can register without rewriting USB or drive layers.

## USB

### MW-USB-01 — BOT

**V1 · M1** — Implement compliant USB MSC Bulk-Only Transport, CBW/data/CSW, reset recovery, stalls, residue, phase rules and GET MAX LUN.

**Acceptance (T-USB-01):** Protocol tests for valid/malformed CBWs, all applicable phase cases, reset and endpoint recovery.

### MW-USB-02 — Identity

**V1 · M1** — Experimentally establish Windows inbox floppy classification and stable device/LUN identities; do not assume descriptor combination works.

**Acceptance (T-USB-02):** Capture direct Windows 11 observations of MountWeazle synthetic LUNs across enumerations. Document actual hardware IDs and inbox driver binding plus stable device and LUN identities, A:/B: behavior and format support. Comparison with a known-good USB floppy drive is optional.

### MW-USB-03 — Composite

**V1 · M1** — Preserve independent CDC telemetry/legacy transport without intermixing unsolicited bytes into GW stream.

**Acceptance (T-USB-03):** Enumeration and simultaneous supported endpoint activity test; raw GW tools parse unmodified protocol.

### MW-USB-04 — Media status

**V1 · M3** — Report removable-media state per LUN with standards-based sense/UNIT ATTENTION; host-initiated polling, not invented push notifications.

**Acceptance (T-USB-04):** Insertion/removal and change observed without USB reconnect in native mode; capture OS behavior.

### MW-USB-05 — Identifiers

**V1 · M1** — Use stable unique identifiers and authorized VID/PID for public release; verify descriptor and serial stability.

**Acceptance (T-USB-05):** Record authorization and collision review before release; repeated attach preserves identity where expected.

## SCSI

### MW-SCSI-01 — Commands

**V1 · M1** — Implement required SCSI/UFI inquiry, readiness, sense, capacity, modes and block operations with strict validation.

**Acceptance (T-SCSI-01):** Golden CDB and malformed-input tests; host trace confirms required command coverage.

### MW-SCSI-02 — Format

**V1 · M4** — Support physical formatting via validated OS command semantics and read format capacities; verify track results.

**Acceptance (T-SCSI-02):** Windows format path on sacrificial media demonstrated, including error and WP cases; do not conflate quick format with full surface verification.

### MW-SCSI-03 — Sense

**V1 · M3** — Maintain per-LUN sense and unit-attention state; translate meaningful domain errors without fabricated success/error.

**Acceptance (T-SCSI-03):** Two-LUN interleaved sense/readiness tests, including reset and medium change.

### MW-SCSI-04 — Deadlines

**V1 · M4** — Bound regular host requests and recovery within measured host deadlines; extended recovery explicit offline.

**Acceptance (T-SCSI-04):** Faulted media cannot monopolize host transport indefinitely; timeout tested.

## BLK

### MW-BLK-01 — Mapping

**V1 · M3** — Map LBA to physical cylinder/head/sector via validated geometry, including double-step and sector ID mapping.

**Acceptance (T-BLK-01):** Boundary, overflow, interleave, unsupported duplicate ID tests.

### MW-BLK-02 — Cache

**V1 · M3** — Configurable bounded read cache keyed by mechanism and media generation; invalidate on change, write and relevant reset.

**Acceptance (T-BLK-02):** Cache hit/miss, bypass, eviction and stale generation tests; no dirty acknowledged cache.

### MW-BLK-03 — Quality

**V1 · M3** — Verified-only caching default; optional unverified caching with explicit quality/provenance and normal I/O eligibility; never silently promote or satisfy write verification.

**Acceptance (T-BLK-03):** Invalid CRC and reconstruction cached only under explicit configured policy; normal read fails rather than claiming verified success; write verification rejects cached evidence.

## INT

### MW-INT-01 — Write-through

**V1 · M4** — Physical write-through mandatory, no successful host acknowledgement for dirty data solely in RAM.

**Acceptance (T-INT-01):** Interrupt power/reset before commit; host success only after physical operation and configured verification.

### MW-INT-02 — Verify

**V1 · M4** — Readback verification default always, configurable adaptive/never; warn when weakened; compare actual payload and valid native ID/data CRC on physical reread.

**Acceptance (T-INT-02):** Inject bit error, wrong sector, stale cache and media change; default write fails or retries correctly.

### MW-INT-03 — Neighbor safety

**V1 · M4** — Prefer affected sector data-field writes, track-local grouping; whole-track RMW only when all affected neighbors safely preserved.

**Acceptance (T-INT-03):** Sentinel neighboring sectors remain unchanged; unsafe RMW rejected.

### MW-INT-04 — Partial writes

**V1 · M4** — Track committed, verified, failed, possibly modified and unattempted blocks and host result; no rollback claim.

**Acceptance (T-INT-04):** Multi-track injected failure yields correct partial completion records and host error.

### MW-INT-05 — Protection

**V1 · M4** — Configurable global/per-drive software WP and global preservation mode; non-overridable physical protection; all modes honor policy.

**Acceptance (T-INT-05):** Raw flux, erase, format and native writes denied when relevant protection active.

### MW-INT-06 — Recovery

**V1 · M3** — Balanced configurable bounded recovery; extended offline scans/archival recovery separate from normal host I/O.

**Acceptance (T-INT-06):** Retries, reseek, deadlines and cancellation tested; no indefinite normal request.

### MW-INT-07 — Reconstruction

**Future · F1** — Explicit archival-only speculative reconstruction with provenance; never silently return guessed data as verified normal I/O.

**Acceptance (T-INT-07):** Conflicting bad-CRC reads produce labeled archival result only.

## FS

### MW-FS-01 — Ownership

**V1 · M3** — Host owns mounted filesystem; passive safe metadata probing only; no autonomous filesystem changes.

**Acceptance (T-FS-01):** Host-mounted volume not mutated by parser, cache or health subsystem.

### MW-FS-02 — FAT12

**V1 · M3** — Passive modular BPB/FAT metadata interpretation; distinguish observed vs declared geometry and metadata.

**Acceptance (T-FS-02):** Malformed BPB bounds tests; legitimate FAT12 metadata exported without filenames/content by default.

### MW-FS-03 — Defects

**V1 · M4** — Report physical and logical defect locations and actions; rely on native FS/host bad-block conventions; never arbitrarily mark allocated clusters.

**Acceptance (T-FS-03):** Format and bad sector fixtures verify LBA/CHS/cluster reporting and no unauthorized FAT mutation.

### MW-FS-04 — Translation

**Future · F1** — Foreign FS translation initially read-only, preserve metadata where possible; per-filesystem write support later.

**Acceptance (T-FS-04):** Translation tests show no mutation and document lossy metadata mappings.

### MW-FS-05 — Repair

**Future · F1** — Offline FS-native repair only with exclusive ownership and explicit destructive confirmation.

**Acceptance (T-FS-05):** Fault-injected repair and allocated-cluster handling verified before release.

## LEG

### MW-LEG-01 — Compatibility

**V1 · M5** — Retain full upstream V4.1 GW command functionality with documented safety restrictions and mode-specific verification limitations.

**Acceptance (T-LEG-01):** Regression suite against pinned official host tool command inventory, documented restrictions, approved destructive tests only.

### MW-LEG-02 — Mode

**V1 · M5** — Native default on cold startup; explicit native/legacy transitions, no simultaneous raw access and mounted host FS.

**Acceptance (T-LEG-02):** Cold reboot returns native; raw commands fail until safe transition; host release test.

### MW-LEG-03 — Ownership

**V1 · M5** — Require host safe release/dismount/eject or equivalent before exclusive takeover; reject unsafe/uncertain transition.

**Acceptance (T-LEG-03):** Pending host I/O, failed eject and media replacement cannot allow takeover; successful safe release documented.

## DIAG

### MW-DIAG-01 — Early diagnostics

**V1 · M1** — Deliver diagnostics and observability immediately after minimal MSC, before fake floppy identity experiments; CDC fallback when MSC unavailable.

**Acceptance (T-DIAG-01):** First synthetic-floppy probe has observable logs/status/config errors.

### MW-DIAG-02 — Volume

**V1 · M1** — Driverless diagnostic LUN enabled and normally letterless in Windows; visibility/letter policy/enablement configurable; guaranteed recovery.

**Acceptance (T-DIAG-02):** Default and opt-in behavior tested on Windows; disabled LUN can be restored without access to it.

### MW-DIAG-03 — Filesystem

**V1 · M1** — Writable diagnostic FAT volume for config/commands, protect generated files/internal regions; allow ordinary editor saves/temp/rename; consistent snapshots plus CDC live telemetry.

**Acceptance (T-DIAG-03):** Explorer/editor tests and malicious block writes cannot damage internal flash; snapshot coherence tested.

### MW-DIAG-04 — Regeneration

**V1 · M1** — Automatically rebuild corrupted diagnostic FAT while retaining independently stored active config and telemetry; report recovery.

**Acceptance (T-DIAG-04):** Corrupt FAT and reset; recover volume without losing active config/internal logs.

### MW-DIAG-05 — Files

**V1 · M1** — Expose README, active/candidate config, validation errors, commands/results, status, stats, media, event/crash/version snapshots.

**Acceptance (T-DIAG-05):** Required artifacts readable; generated files protected; provenance and snapshot generation visible.

## LOG

### MW-LOG-01 — Events

**V1 · M1** — Structured stable event IDs/severity TRACE through CRITICAL, subsystem runtime and persistent thresholds, essential persistence flags.

**Acceptance (T-LOG-01):** Filtering, overrides and forced lifecycle records tested; stable schema and event dictionary.

### MW-LOG-02 — Journal

**V1 · M1** — Bounded RAM ring and batched wear-aware flash journal, CRC/torn-record recovery, priority retention for faults, drop counters.

**Acceptance (T-LOG-02):** Power-cut simulation and full storage test; no per-sector flash writes or unbounded logging.

### MW-LOG-03 — Time

**V1 · M2** — Monotonic uptime, boot ID and sequence; optional driverless UTC synchronization with provenance, no invented timestamps.

**Acceptance (T-LOG-03):** Unsynced/clock change/reboot event records truthful and ordered.

### MW-LOG-04 — Isolation

**V1 · M2** — Logging failure degrades to available volatile telemetry; do not block safe reads; fail closed when integrity depends on failed service.

**Acceptance (T-LOG-04):** Injected journal failure leaves safe operations and diagnostics usable.

## HLT

### MW-HLT-01 — Controller POST

**V1 · M2** — Separate controller POST from sequential mechanism POST; PASS/FAIL/WARNING/SKIPPED/UNAVAILABLE granular results.

**Acceptance (T-HLT-01):** Config/storage faults and absent media produce correct statuses without destructive RAM test.

### MW-HLT-02 — Controller metrics

**V1 · M2** — Native capabilities only: resets, CPU/idle, stack/memory, DMA/USB errors, clock, flash, optional native temperature/Vref estimates if supported.

**Acceptance (T-HLT-02):** Units, direct/derived/unavailable and limitations documented; no extra sensors assumed.

### MW-HLT-03 — Health

**V1 · M2** — Controller, mechanism and media namespaces; SMART-inspired stable attributes, configurable qualitative thresholds, cross-media failure correlation not diagnosis.

**Acceptance (T-HLT-03):** Threshold and correlation fixture tests; no arbitrary percentage or unsupported diagnosis.

### MW-HLT-04 — Lifetimes

**V1 · M2** — Separate boot, attach, controller, mechanism instance and media sessions; replacement retains history with new instance.

**Acceptance (T-HLT-04):** Replace mechanism and reset stats explicitly; old records keep provenance.

### MW-HLT-05 — Performance

**V1 · M3** — Track host-visible versus physical I/O bytes/counts, latency, retries, cache hits/misses, verification and per-session/lifetime totals; exclude diagnostic I/O.

**Acceptance (T-HLT-05):** Known workloads reconcile counters; bounded rolling metrics and checkpoint behavior.

## CFG

### MW-CFG-01 — Atomic sets

**V1 · M1** — Validate complete candidate config/profile dependency set atomically; invalid candidate rejected, last known-good retained and errors reported.

**Acceptance (T-CFG-01):** Malformed file and missing profile leave all active values unchanged; power-cut recovery.

### MW-CFG-02 — Persistence

**V1 · M1** — Versioned INI schema, defaults/types/ranges, migration, CRC/atomic active storage, factory recovery and portable export/import with provenance.

**Acceptance (T-CFG-02):** Round-trip, invalid candidate, migration, torn commit and restore tests.

### MW-CFG-03 — Activation

**V1 · M5** — Startup/reconnect activation plus safe explicit live reload architecture; activate only at documented safe boundary; topology change may require reenum.

**Acceptance (T-CFG-03):** Logging changes live, profile changes quiesced, topology not silently changed while mounted.

### MW-CFG-04 — Safety

**V1 · M2** — Syntax/schema/semantic/board envelope checks, bounded user profiles, no unsafe override; distinguish declared and tested capabilities.

**Acceptance (T-CFG-04):** Malicious parameters and overflow tests cannot cause unsafe seek or write.

## MNT

### MW-MNT-01 — Live commands

**V1 · M5** — Essential operations executable live with ordinary files and inbox OS tools, no mandatory reconnect or companion utility.

**Acceptance (T-MNT-01):** On mounted diagnostic volume submit and execute valid request without USB reconnect, observe result; malformed/partial requests rejected.

### MW-MNT-02 — Commit

**V1 · M5** — Explicit staged submission, integrity, request IDs and duplicate suppression; do not infer file-close or rely on inactivity.

**Acceptance (T-MNT-02):** Reordered, repeated, partial and cached host writes cannot trigger unintended operation.

### MW-MNT-03 — Confirmation

**V1 · M5** — Separate confirmation for destructive/admin operations as appropriate, bind exact operation/target/media generation; local host trust, not authentication.

**Acceptance (T-MNT-03):** Stale confirmation after disk replacement and modified request rejected.

### MW-MNT-04 — Lifecycle

**V1 · M5** — Progress and cancellation at safe physical boundaries; interrupted commands reported, never automatically replayed/resumed.

**Acceptance (T-MNT-04):** Cancel mid scan/write-safe boundary; power-cut marks interrupted; explicit resubmit required.

### MW-MNT-05 — Registry

**V1 · M5** — Provide read-only surface scan, rescan, POST, snapshot refresh, config reload, mode switch, cancel, export, reset/clear, mechanism registration, factory reset, time sync with explicit prerequisites.

**Acceptance (T-MNT-05):** Each essential operation tested for valid request and policy rejection; no destructive operation without authorization.

## SEC

### MW-SEC-01 — Threat model

**V1 · M1** — Treat USB, media, config, flux, journal and maintenance input as untrusted; bounded parsing and safe failure.

**Acceptance (T-SEC-01):** Fuzz malformed inputs; no crashes, uncontrolled movement or unauthorized writes.

### MW-SEC-02 — Privacy

**V1 · M2** — Local-only telemetry; no internet/cloud/reporting; labels/serial/fingerprint configurable; no filenames/content by default.

**Acceptance (T-SEC-02):** Review outbound interfaces and log fixtures; opt-outs effective.

## REL

### MW-REL-01 — Containment

**V1 · M2** — Isolate failures by subsystem and drive; fail closed for unsafe writes; preserve diagnostics and unaffected reads where possible.

**Acceptance (T-REL-01):** Inject drive, parser, storage and logging faults; verify bounded recovery and safe fallback.

### MW-REL-02 — Recovery

**V1 · M0** — Preserve stock bootloader initially, verify flash layout/update bounds and recoverability before flash changes; do not overwrite persistent regions.

**Acceptance (T-REL-02):** Document stock recovery and test approved recovery; flash/linker guard checks, reject unsafe image.

## ENG

### MW-ENG-01 — Language

**V1 · M0** — Hybrid C/Rust selected: safe no_std Rust new higher-level logic, narrow audited C ABI, retain proven upstream C; no unwind across boundary.

**Acceptance (T-ENG-01):** Link representative library, inspect ABI/linker/stack/size, host tests; document unsafe invariants.

### MW-ENG-02 — Code quality

**V1 · M0** — Project-specific Clean Code/CERT/BARR-C/JPL-inspired rules; descriptive names/units, contracts, meaningful comments, soft review thresholds; preserve upstream style.

**Acceptance (T-ENG-02):** Review new modules; Doxygen/Rustdoc contracts and justification for threshold exceptions.

### MW-ENG-03 — Memory

**V1 · M0** — Static allocation default, justified exceptions only, bounded work and no uncontrolled recursion; explicit DMA/interrupt ownership.

**Acceptance (T-ENG-03):** Budget reports and fault tests; review unsafe/pointer code and allocation exceptions.

### MW-ENG-04 — Quality gates

**V1 · M0** — Mandatory automated checks, warning-free builds, format/lint, host tests, fuzz where applicable, sanitizer and resource regression tracking.

**Acceptance (T-ENG-04):** CI required gates for new modules; retain build/test evidence, no fabricated results.

### MW-ENG-05 — Reuse

**V1 · M0** — Hardware-independent Rust logic builds for host-native tests where applicable.

**Acceptance (T-ENG-05):** Host fixtures exercise same logic as embedded build.

### MW-ENG-06 — Resources

**V1 · M0** — Formal flash, SRAM, stack, DMA, CPU, latency and wear budgets; optional compile-time extensions; no silent loss of essential features.

**Acceptance (T-ENG-06):** Measured budget table and CI checks; resource blockers escalate, not hidden.

### MW-ENG-07 — Agent governance

**V1 · M0** — Mandatory AGENTS.md rules, scoped changes, no fabricated APIs/tests, no unauthorized flash/push/destructive work; readability-first optimization by measurements.

**Acceptance (T-ENG-07):** Review change reports and approval boundaries.

## TST

### MW-TST-01 — Testing

**V1 · M0** — Host unit/integration/fault injection, fuzz, hardware validation, stock regression; distinguish planned versus run.

**Acceptance (T-TST-01):** Traceability and evidence records for all V1 requirements, no untested release claim.

### MW-TST-02 — Platforms

**V1 · M8** — Windows 11 formal validation; Linux/macOS future formal support, preserve standard behavior and record compatibility observations.

**Acceptance (T-TST-02):** Windows validation matrix complete; secondary OS claims only with evidence.

## DIST

### MW-DIST-01 — License

**V1 · M0** — MIT for original contributions, preserve upstream license/authorship and third-party notices; verify dependency compatibility.

**Acceptance (T-DIST-01):** License inventory and attribution review; do not overwrite upstream license.

### MW-DIST-02 — Version

**V1 · M8** — Follow upstream version with -mw.N plus dev/alpha/beta/rc suffixes; separate schema versions, record upstream/project commits; preserve numeric wire/update compatibility.

**Acceptance (T-DIST-02):** Manifest and version report consistent; official tools continue to recognize legacy protocol/update fields.

### MW-DIST-03 — Release

**V1 · M8** — Public source, reproducible pinned builds, binaries, SHA-256, manifests, recovery docs, compatibility matrix, optional signing; no mandatory secure boot V1.

**Acceptance (T-DIST-03):** Clean build reproduction, checksum verification, release checklist and known limitations.

### MW-DIST-04 — Upstream

**V1 · M0** — Maintain fork relationship, pinned baseline, buildable stock target, minimal inherited changes, compatibility regression and deliberate synchronization.

**Acceptance (T-DIST-04):** Upstream diff inventory, stock builds, documented merge policy and regression results.
