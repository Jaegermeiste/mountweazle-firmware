# Validation and acceptance

Every requirement in REQUIREMENTS.md has a unique test ID and proposed acceptance in TRACEABILITY.csv. The stock-build portion of T-HW-01, T-ENG-04, T-ENG-06, T-TST-01 and T-DIST-04 has [recorded evidence](engineering/M0_STOCK_BUILD.md). Full acceptance and hardware tests are pending. Record test ID, requirement ID, exact SHA/toolchain/OS/build, fixture/hardware, expected vs observed, command/log/capture paths, pass/fail/blocked/not run, date and operator. Reproduce failures. No simulated test claims hardware success. Use read-only tests first; owner explicit permission for flashing/destructive tests, confirmed target and disposable media; retain recovery images. Do not store private disk contents in Git.

## M2 read-only qualification and write safety

Owner decision for [#32](https://github.com/Jaegermeiste/mountweazle-firmware/issues/32),
2027-01-01 UTC. This supersedes the proposed meter and connector capture
prerequisites. No continuity test, logic analyzer or independent waveform
capture is required. The [V4.1 setup guide](https://github.com/keirf/greaseweazle/wiki/V4.1-Setup)
documents the WRITE ENABLE jumper. Record its position visually.

1. Keep WRITE ENABLE open for all read-only work. Review the loader,
   shutdown and independent recovery before enabling outputs. Obtain
   separate approval for hardware work, drive attachment and motion.
2. Record timestamped firmware commands and GPIO observations for select,
   motor, STEP, write data and write gate. Correlate them with SWD checks
   of configuration, reset cause and return to stock. Exercise fault
   containment and verify that interrupted work never resumes. Stop on
   conflicting evidence, unsafe outputs or failed recovery.
3. Use expendable, physically write-protected disks for initial mechanism
   trials with media. Verify write-protect recognition for each mechanism
   before proceeding. Record drive identity, responses and media integrity.
4. Record brief connector pulses as **unverified**. Controller samples
   cannot exclude glitches between samples or beyond the output buffers.
   Neither unchanged media nor the open jumper alone proves firmware
   write inhibition.
5. Keep physical write authority withheld. T-HW-02 still requires fault
   injection and separately approved sacrificial-media hardware tests
   showing the gate remains inactive in every prohibited condition.
   T-LOG-04 and T-REL-01 still require journal fault containment and
   bounded recovery. Missing evidence leaves the relevant check open.

## Host-native tests
- Core Rust common logic (same compiled functions as firmware): CRC golden vectors, FM/MFM recorded/synthetic flux including jitter/duplicate IDs/deleted/missing marks, geometry/LBA/double-step/overflow, cache generation/quality, BPB malformed bounds, configuration/profile set migration/atomic validation, maintenance state/ID replay/confirmation, sense and BOT phase cases, journal CRC/torn writes and retention, scheduling/timeouts and counter reconciliation.
- C HAL mock and FFI ABI layout/alignment/ownership tests, no simultaneous DMA/CPU access, error mapping and panic/safe reset. ASan/UBSan host-compatible C; Rust fuzz for CBW/CDB, INI, FAT, flux, profile, journal and commands, retained minimized regression fixtures; deterministic seeds/time bounds.
- Simulation fault injections: stuck TRACK0, missing/unstable INDEX, write protect toggled, change between staging and write/readback, reset mid-write, partial track failures, DMA timeout, queue full, journal erase failure, malformed FAT, corrupted config, reordered/duplicated command writes, interruption and stale confirmation, disconnect/resume. Assert write gate safe, no stale success, other units available, bounded work.

See [EXP-23 media trust validation](engineering/MEDIA_TRUST.md#proposed-validation-and-evidence) for proposed controller isolation checks and the limits of existing fuzz coverage.

## Windows 11 hardware matrix
Record exact Windows build, board/firmware/host tool versions, driver stack/class IDs, LUN layout, actual letters and mount settings. Compare [synthetic identities across enumerations](engineering/M1_DIRECT_IDENTITY.md). A known-good USB floppy may be compared for context. Direct Windows 11 evidence is required regardless. Test attach absent media, both LUNs, diagnostic default/assign/disable/recover, insert/remove/reinsert without reconnect, unknown/unformatted/ambiguous media, WP, occupied A/B letters, reboot, USB reset, suspend/resume and detach with external power. For Mount mode reads, compare known file/block hashes; format and write only disposable disks. Record actual Windows format request sequence, quick vs full, verify post-format sector IDs/CRC/geometry and independent reference reads. Test safe eject/dismount with pending host writes, reject unsafe transitions to Flux mode, cold start in Mount mode, return to Mount mode, full official GW command inventory with safety restrictions and actual Greaseweazle protocol traces. Diagnostic ordinary editor save/rename, corruption recovery, atomic candidate, live maintenance no reconnect, progress/cancel, duplicate submission and interrupted no replay; test host-cached/reordered writes. Confirm no unsolicited CDC bytes in Flux mode.

## Format compatibility template
| Format / mechanism | Read | Write | Format | Restrictions/evidence |
|---|---|---|---|---|
| FD-505 3.5 720K | Not run | Not run | Not run | Verify DD |
| FD-505 3.5 1.44M | Not run | Not run | Not run | Verify HD |
| FD-505 5.25 1.2M | Not run | Not run | Not run | Verify RPM/density |
| FD-505 5.25 360K | Not run | Restricted | Restricted | Double-step read only initial |
| Genuine 48-TPI 360K | Not run | Not run | Not run | Mechanism not confirmed available |
Add each PC format/codec claimed. Use reference disk hashes, known bad/weak media and protected originals for read-only tests. Readback on independent conventional drive when practical. Do not infer write capability from stock flux reads.

## Resource and release acceptance
Measure flash/map/stack/DMA/CPU/latency/erase wear and motor overlap with relevant instrumentation. Regression of stock build, old host commands, recovery image, version wire compatibility, reproducible artifacts and SHA-256. Validate license and authorized USB identity before distribution. Linux/macOS exploratory only V1; future formal support requires own matrix. Mark blocked if host classification, capacity, live commands or resources fail. V1 complete only if all normative requirements pass or owner explicitly revises baseline. Traceability status records progress. Verify acceptance against the linked evidence.
