# Approved decisions and ADR register

All entries accepted in discussion through 2026-12-10. ADR identifiers below are assigned for documentation, not upstream IDs. Superseded suggestions (C-only, reconnect-only maintenance, mandatory verified-only cache, independent semver) are not the baseline.

| ADR | Accepted decision | Rationale / consequence |
|---|---|---|
| ADR-001 | Native storage default; explicit raw-flux legacy mode; full V4.1 command compatibility subject to safety | Preserve GW value and host-native disk access; exclusive ownership and safe release mandatory; cold start returns native |
| ADR-002 | V4.1 initially, two mechanisms, expandable architecture; Windows 11 first; future Linux/macOS | Avoid fixed two-drive and Windows-only coupling; do not imply formal secondary OS support |
| ADR-003 | Hybrid C/Rust committed | Retain upstream C hardware/legacy where practical; safe no_std Rust for new higher-level logic; linkage experiment validates rather than selects language |
| ADR-004 | Diagnostics front-loaded | Minimal BOT then diagnostic LUN, logging/config and CDC fallback before fake floppy identity probes |
| ADR-005 | Independent mechanism/media/filesystem profiles; user-defined profiles and overrides; automatic detection | Declared vs observed capability, hardware bounds, no auto manufacturer identification assumption |
| ADR-006 | Physical write-through mandatory; configurable readback verification default always | Adaptive/never explicit and logged; no dirty acknowledged data; partial writes not rolled back |
| ADR-007 | Balanced configurable recovery; long recovery offline; speculative reconstruction archival only | Bounded host latency, no guessed data masquerading as verified |
| ADR-008 | Verified-only normal cache default; optional configurable unverified cache | Preserve provenance/normal I/O eligibility; never use unverified cache for write verification; uncertain medium identity never cache |
| ADR-009 | Global preservation mode and configurable per-drive WP; safety enforced in legacy | Physical WP and hardware limits non-overridable; raw write verification semantics documented |
| ADR-010 | Unknown filesystem raw blocks allowed if physical geometry/write compatibility safe; capability classifications | No arbitrary filesystem gating; unusual media raw-flux escape path; foreign translation initially RO post-V1 |
| ADR-011 | Normally letterless diagnostic LUN, configurable enable/letter/visibility and recovery; snapshots + CDC | Standard inbox tools; coherent FAT snapshots; automatic regeneration preserving internal stores |
| ADR-012 | Atomic candidate config/profile set, last known-good; safe live reload architecture | Reject entire invalid set; migration/versioning; explicit reload where safe and reconnect for topology |
| ADR-013 | Live driverless maintenance required V1 | Staged committed requests, IDs, integrity, separate destructive confirmation; no reconnect-only implementation; ordinary OS tools |
| ADR-014 | Maintenance progress/cancel at safe boundaries; no replay after interruption | Persist outcome, explicit resubmission; confirmation tied to exact request/medium |
| ADR-015 | Persistent structured logging with preferential critical retention, portable config and provenance | Bounded wear-aware journal; independent namespaces and opt-outs |
| ADR-016 | SMART-inspired controller/mechanism/media health, qualitative thresholds, replacement history, fingerprint on by default | Correlation across media is evidence not diagnosis; local telemetry only; optional UTC sync |
| ADR-017 | Fault containment, controller POST plus sequential mechanism POST, motor-start serialization | Independent failure handling; safety and data integrity take precedence |
| ADR-018 | Local host trust; formal threat model; no authentication/secure boot mandate | Confirmation prevents accidents, not hostile host; treat external data as malformed |
| ADR-019 | Clean Code/CERT/BARR-C/JPL-inspired project standard; soft complexity thresholds; contracts | Mandatory gates, static by default, host reuse, tests/fuzz, readable code, measured optimization, AI rules |
| ADR-020 | Public MIT original contributions; preserve upstream/dependency notices; selective libraries | Stable stock build, upstream sync, reproducible releases/checksums and optional signatures |
| ADR-021 | Upstream-aligned versioning with `-mw.N` and prerelease suffixes | Preserve numeric protocol compatibility, independent schema versions and exact commits |
| ADR-022 | Canonical V1 boundary; optional compile-time future modules | No essential feature silently removed for budget; report blockers |

## Defaults and precedence
Native at cold startup; automatic detection with override; balanced recovery; physical write-through always; readback always (adaptive/never configurable); verified-only cache (unverified cache opt-in); preservation disabled unless set; software WP configurable (physical WP absolute); diagnostics enabled, normally no Windows letter, recovery guaranteed; fingerprints enabled with opt-out; no filenames/content in default logs; local only; configuration candidate failure retains last known-good. Safety order: physical board/media protection and validated limits > active preservation/soft WP > ownership and media generation > requested operation. Mode does not override safety. Exact defaults for timing, thresholds, capacities and retry limits are engineering parameters to validate, not arbitrary constants to freeze.

## V1 boundary
V1 includes native Windows inbox storage, full upstream command coverage in legacy, two physical mechanisms, IBM PC media support subject to compatibility, automatic media detection and change handling, physical formatting, verified write-through/cache, controller and mechanism POST, motor serialization, preservation/WP, user profiles, diagnostic LUN, persistent logs/health, live driverless maintenance, read-only scan, CDC telemetry, recoverable updates, hybrid C/Rust, tests and reproducible public releases.

Post-V1: foreign filesystem translation (initially RO), non-PC codecs, advanced statistical reconstruction, offline FS repair, formal Linux/macOS validation, optional Event Viewer bridge and GUI, more GW hardware variants. Additional sensing hardware out of scope for V4.1. Design extension points now, do not implement deferred capabilities prematurely.

## Change control
Propose ADR-023+ with date, problem, alternatives, impact on IDs/tests, owner decision, superseded ADRs and migration implications. Change requirements only with approval; version the baseline and retain history. Engineering proposals can change with recorded justification and tests.
