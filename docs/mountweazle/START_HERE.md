# MountWeazle | Codex handoff

**Requirements Baseline 1.0 — approved December 10, 2026**  
*From flux to filesystem.*

MountWeazle is an independent open-source extension of Greaseweazle firmware. It targets native removable floppy storage, intelligent media/drive management, diagnostics, live driverless maintenance and preservation while retaining upstream raw flux access. V4.1 and Windows 11 are the primary V1 targets. Linux/macOS are intended future formally supported targets.

## Firmware modes

**Mount mode** is the planned cold-start default for operating-system storage.
**Flux mode** is the explicitly selected mode for Greaseweazle tools.
In ADR-001 and MW-LEG-02 the earlier names Native and Legacy refer to Mount and Flux respectively.
See [safe mode transitions](ARCHITECTURE.md#state-and-mode-transitions).

## Install into the fork
Extract the archive into a temporary directory. Copy `AGENTS.md` and `docs/mountweazle/` into the **root of the firmware fork**, reviewing any existing AGENTS.md before merging. Do not overwrite upstream README/license. Open that root in Codex under WSL. No firmware source or executable binary is included. The package is not a firmware release.

For an installed checkout, the introductory reading sequence is maintained in the engineering execution procedure. The archive installation instructions above apply only when integrating the original handoff package.

## Current checkpoint

The firmware 1.8 stock builds passed at `e6396e9`. See [status](STATUS.md) for the open M0 gates and [stock build evidence](engineering/M0_STOCK_BUILD.md) for reproducible inputs and outputs.

## Document map
| Document | Purpose |
|---|---|
| [Requirements](REQUIREMENTS.md) | Normative SHALL requirements and acceptance criteria |
| [Decisions](DECISIONS.md) | Approved decisions, defaults, release boundary, ADR register |
| [Architecture](ARCHITECTURE.md) | Module boundaries, state/ownership/FFI design |
| [Hardware](HARDWARE.md) | Actual setup, profiles, electrical/timing limits, POST |
| [USB and host](USB_HOST.md) | BOT, SCSI/UFI, Windows identity experiment, OS portability |
| [Media and storage](MEDIA_STORAGE.md) | Detection, codecs, caching, writes, recovery, FS |
| [Diagnostics/config/maintenance](DIAGNOSTICS.md) | LUN, snapshots, atomic config and live commands |
| [Telemetry](TELEMETRY.md) | Events, journal, health, metrics, privacy |
| [Engineering standard](engineering/CODING_STANDARD.md) | Clean code, C/Rust, contracts, AI rules |
| [Quality and release](engineering/QUALITY_RELEASE.md) | CI, budgets, upstream sync, licensing, versioning |
| [Setup](DEV_SETUP.md) | WSL/Windows setup and reproducible baseline |
| [Upstream analysis](UPSTREAM_ANALYSIS.md) | Source areas to inspect and constraints to verify |
| [Roadmap](ROADMAP.md) | Incremental gates and first stable release |
| [Tests](TEST_PLAN.md) | Test methods, fixtures, acceptance and evidence |
| [Traceability](TRACEABILITY.csv) | Requirements, milestones, test IDs, status |
| [Validation backlog](VALIDATION_BACKLOG.md) | Unresolved empirical questions, not requirements gaps |
| [References](REFERENCES.md) | Primary source pointers and provenance |
| [Status](STATUS.md) | Starting state, evidence template and change control |

## Interpretation
Requirements are approved behavior or constraints. Defaults are configurable where explicitly stated. Subsystem examples, proposed file names, data schemas, numeric thresholds and implementation topology are design proposals unless expressly normative. If a requirement is infeasible on V4.1, report evidence and seek a documented owner decision; do not quietly redefine success. No implementation, local build, flash or hardware validation was performed in creating this handoff. Earlier user-reported stock flux reads are not equivalent to verified write/format support.
