# Open technical validations (not unresolved product decisions)

| ID | Question / evidence needed | Gate |
|---|---|---|
| EXP-01 | Pin stable upstream tag/SHA vs master; exact stock toolchain, source paths, license and command inventory | M0 |
| EXP-02 | Actual V4.1 MCU/flash/SRAM, app and packer/bootloader limits, erase map, persistent-region survival, recovery path | M0 |
| EXP-03 | C/Rust ABI/linkage, staticlib sections, panic/reset safety, memory/stack/timing; no change to selected hybrid policy without approval | M0 |
| EXP-04 | Endpoint/USB RAM capacity for BOT+CDC, class dispatch and separate Flux mode channel, stable identifiers | M1 |
| EXP-05 | Actual Windows GenSFloppy vs GenDisk binding and UFI/SCSI/CBI/BOT combinations, format track semantics and capacity handling; [paired Windows observations](engineering/M1_DIRECT_IDENTITY.md), reference drive optional | M1 |
| EXP-06 | Multi-LUN driver classification and A/B assignment, diagnostic GPT/FAT fixed disk NO_DRIVE_LETTER and user recovery across OSes | M1 |
| EXP-07 | Diagnostic snapshot coherence, writable FAT staging and editor temp/rename, durable ACK, corruption recovery and flash budgets. [Metadata comparison and follow-ups](engineering/M1_OS_METADATA.md) | M1 |
| EXP-08 | Live committed file command transaction using inbox tools with host caching/reordered writes, confirmation/idempotence; prototype early; mandatory V1 | M1/M5 |
| EXP-09 | FD-505 select/motor wiring, shared pin34 latch/noclick, density/step mode, 5.25 RPM/data rate, WP/INDEX behavior; actual profile restrictions | M2 |
| EXP-10 | True fresh attach vs bus reset/resume with external power; detach detection capability and POST trigger | M2 |
| EXP-11 | Measure startup inrush serialization timing, head settle, homing bounds, index jitter, safe abort, native temp/Vref availability | M2 |
| EXP-12 | Host TUR/polling/media-change UA and remount behavior without reconnect; no repeated spin/click | M3 |
| EXP-13 | PC codec detection confidence, weak/duplicate ID handling, track buffer size and recovery/host deadline | M3 |
| EXP-14 | Sector-local magnetic write vs whole-track RMW preservation, independent verify, WP/change race, Windows full/quick formatting | M4 |
| EXP-15 | Safe host release procedure across affected LUNs; mode transition reenum if needed; raw safety enforcement vs original command coverage | M5 |
| EXP-16 | Flash batching/wear/erase stall and power-loss journal/config/command commit behavior; crash capture limitations | M1–M8 |
| EXP-17 | Public VID/PID authorization, project name clearance as needed, exact MIT original-contribution notice/owner, upstream numeric version compatibility | M8 |
| EXP-18 | Linux/macOS behavior of storage, diagnostics, native mounting and safe release; exploratory only V1 | F1 |

Proposed additions from the [external UFI review](EXTERNAL_UFI_REVIEW.md#test-inventory-and-proposed-regressions):

| Proposed ID | Validation | Gate |
|---|---|---|
| EXP-19 | Account for USB packet memory by variant and personality, including descriptor tables, padding, RX rounding and buffers. Check default and alternate mappings, reset and allocation bounds before prototype selection. | M0 |
| EXP-20 | Test BOT phase matrix and recovery, including aborted Data-IN/OUT, premature CSW, malformed CBW, direction mismatch, HALT and reset. Compare UFI and transparent SCSI host identity after diagnostics are available. | M1 |
| EXP-21 | Differential FM/MFM decode and encoding, fixture provenance, per-drive latch/cooldown and per-LUN sense and generation tests. | M2/M3 |
| EXP-22 | Bound write-to-read settling and verification. Inject interrupted OUT, failed flush/format, media change and neighbor corruption, including the full-track fast path. | M4 |

## Proposed media trust validation

**EXP-23 · M1, M3 and later regressions.** [Untrusted floppy data and controller isolation](engineering/MEDIA_TRUST.md) tracks T-SEC-01 across diagnostic separation, native decoding, passive metadata, memory protection feasibility and Flux mode safety. Review the boundary before M3 integration. No physical result or architecture change is implied.

The [M0 assessment](engineering/M0_EXECUTION.md) records the pinned host/firmware command inventory, repeat stock builds and mixed-link proof. EXP-02 has a saved board-family/SRAM capture, official rollback artifact and packer/bootloader analysis. Exact installed flash density, persistence placement and physical recovery remain open. EXP-03 has passed host and ARM link checks; production fault handling, stack high-water and runtime timing remain open. The [variant and endpoint budget](engineering/M0_RESOURCE_BUDGET.md) supports EXP-19. EXP-04–08 still require the appropriate M1 tests.

Maintain test evidence and outcomes, update architecture/ADRs with measured data. None of these are authorization to silently relax requirements. No guarantee of native classification, resource fit or reliable live filesystem commands until demonstrated. Technical blockers must be reported with options and owner decision if scope changes.
