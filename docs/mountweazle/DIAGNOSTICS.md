# Diagnostics, configuration and live maintenance

## Delivery sequence and logical volume
Minimal MSC/BOT → diagnostic LUN, structured logging and config → synthetic floppy identity probes → physical integration. CDC debug fallback early if MSC inaccessible. Diagnostics enabled default; normally no assigned Windows letter, user-configurable visibility/automatic assignment/disablement with independently accessible recovery. Proposed fixed-disk LUN with small GPT/FAT volume and NO_DRIVE_LETTER attribute; empirically validate. Stable identity and explicit topology changes. A FAT label is at most 11 characters; `MOUNTWEAZLE` (11) proposed. Diagnostic sectors must never map arbitrary user writes to executable flash, raw journal or active config. Separate protected stores, bounded staging and generated snapshots. Ordinary Notepad/editor save, temp file, rename, Explorer and inbox tools must work. Protect generated files with policy, not only FAT attributes; robust handling of metadata changes. No global read-only flag because staging writable. Acknowledge staging writes only according to durable backing semantics; Windows may cache writes beyond device control.

Proposed visible files (names/layout can evolve): `README.TXT`, `CONFIG.INI` (candidate), `ACTIVE.INI` (active), `CONFIG.ERR`, `COMMAND.INI`, submission/confirmation record, `RESULT.JSON`, `EVENTS.LOG`, `EVENTS.BIN`, `STATUS.TXT`, `STATUS.JSON`, `STATS.JSON`, `MEDIA.JSON`, `CRASH.TXT`, `VERSION.TXT`, profile definitions directory. Generated files read-only to firmware policy. Use coherent snapshots with generation IDs rather than live arbitrary per-sector generation that invalidates host FAT caches; explicit refresh at safe boundary and separate live CDC telemetry. FAT corruption triggers regeneration while preserving independently stored active config/logs/telemetry; report loss of uncommitted staging if relevant. Prevent recursive diagnostic logging; diagnostic I/O tracked separately. Design must reconcile host caching, file editor behavior and safe regeneration; see validation backlog.

## Configuration
Atomic **set** of config plus referenced user profiles and overrides, candidate generation, validate syntax → schema/type/range → semantic dependency → board/profile compatibility → non-overridable safety. Unknown keys warn according to version policy; reject entire invalid candidate, retain last known-good and explain errors. Default safe recovery/factory reset independent of diagnostic FAT. Versioned schemas, migration with rollback/export, CRC and atomic dual-slot or equivalent journal commit. No silent partial activation. Portable export/import with controller/mechanism telemetry provenance; never adopt unrelated controller lifetime counts silently. Distinguish stored candidate vs active generation and pending activation. Explicit live reload where safe; startup/reconnect apply where required; topology changes may need reenum. Do not force USB reconnect for essential live maintenance submission. Schema descriptor should include name/type/default/range/units/activation/requires idle/dependencies/docs; generate docs/validation tables when useful.

Illustrative INI (not implemented):
```ini
[system]
schema_version=1
[drive_a]
physical_unit=0
profile=teac_fd505_525
instance_id=fd505-original-525
[drive_b]
physical_unit=1
profile=teac_fd505_35
[drive_b.overrides]
# head_settle_ms=<validated value>
[diagnostics]
enabled=true
auto_assign_drive_letter=false
[cache]
enabled=true
unverified_caching=false
retain_quality_metadata=true
[writes]
verification=always
[preservation]
enabled=false
[recovery]
policy=balanced
[media]
fingerprint_enabled=true
[logging.runtime]
threshold=INFO
[logging.persistent]
threshold=WARNING
```
Additional sections: usb, maintenance, post, motors, profile definitions, per-drive WP, media detection overrides, cache budget/bypass, logging subsystem overrides, telemetry sampling, health controller/drive/media thresholds and privacy options. Exact defaults for physical values measured. Settings activation: log threshold/sampling explicit live reload; motor timeout idle boundary; cache changes after quiescence; drive profile next safe initialization; USB topology reenum; persistent layout firmware migration only.

## Live maintenance contract (V1 hard gate)
Use ordinary files and inbox OS operations (Explorer, PowerShell/terminal) without custom driver/application or reconnect. Host writes blocks, not file-close events. Do not trigger from inactivity, timestamp alone, a partial INI or repeated cached writes. Prototype explicit staged immutable request + submission record with schema, request ID, payload length/hash (CRC for accidental corruption; not authentication), operation/target, relevant config/media generation. Define exact user procedure and safe flush/commit semantics based on observed filesystem behavior; validate complete payload from coherent staging before dispatch. Host may reorder/retry writes; journal accepted request IDs and terminal states sufficiently to avoid unintended duplicate execution. Bind destructive confirmation to exact immutable request and media generation; separate explicit action, reject stale/mismatched/replayed token. Local trust model; malicious host can still submit, not password security. Do not automatically replay interrupted work on boot. If file-only commit cannot be made robust with chosen FAT implementation, escalate as V1 blocker, not reconnect-only workaround.

Lifecycle: STAGED → VALIDATING → AWAITING_CONFIRMATION (if applicable) → QUEUED → RUNNING → COMPLETED/FAILED/CANCELLED/INTERRUPTED/REJECTED. Cancellation at safe physical boundary, report partial completion; no claim rollback. Progress and result snapshots include ID, timestamps/provenance, phase, completed/total if known, units, result/error, affected drive/media generation and partial action. Safe host release required before exclusive operations. No blocking entire USB loop for long maintenance. Separate CDC may optionally give live status but cannot be mandatory for essential operations.

| Operation registry (proposed names) | Class / prerequisites |
|---|---|
| refresh_snapshot, export_telemetry, status | RO; coherent snapshots |
| reload_config, rescan_media, rerun_post | operational; idle/exclusive as needed |
| surface_scan | RO; explicit exclusive ownership, cancellable, no write |
| switch_mode | operational; safe host release, no simultaneous ownership |
| cancel | operational; target valid running ID |
| time_sync | administrative; UTC and provenance, no invented historical time |
| clear_logs, reset_stats, register_mechanism, factory_reset | administrative; separate confirmation when destructive to records/config |
| erase/format maintenance, write-based scan, FS repair | destructive; explicit exact confirmation, physical safety; write-based scan/FS repair deferred |
| advanced reconstruction | RO archival future; explicit, labeled output |

In Mount mode, host formatting or writing is ordinary host storage operation under write policies, not mandatory file-command confirmation on each SCSI write. Explicit destructive maintenance is separate. Flux mode commands retain compatibility subject to safety and documented policy, not arbitrary new host shim.
