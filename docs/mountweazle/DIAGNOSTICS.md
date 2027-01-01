# Diagnostics, configuration and live maintenance

## Delivery sequence and logical volume
Minimal MSC/BOT → diagnostic LUN, structured logging and config → synthetic floppy identity probes → physical integration. CDC debug fallback early if MSC inaccessible. Diagnostics enabled default; normally no assigned Windows letter, user-configurable visibility/automatic assignment/disablement with independently accessible recovery. Proposed fixed-disk LUN with small GPT/FAT volume and NO_DRIVE_LETTER attribute; empirically validate. Stable identity and explicit topology changes. A FAT label is at most 11 characters; `MOUNTWEAZLE` (11) proposed. Diagnostic sectors must never map arbitrary user writes to executable flash, raw journal or active config. Separate protected stores, bounded staging and generated snapshots. Ordinary Notepad/editor save, temp file, rename, Explorer and inbox tools must work. Protect generated files with policy, not only FAT attributes; robust handling of metadata changes. No global read-only flag because staging writable. Acknowledge staging writes only according to durable backing semantics; Windows may cache writes beyond device control.

Proposed visible files (names/layout can evolve): `README.TXT`, `CONFIG.INI` (candidate), `ACTIVE.INI` (active), `CONFIG.ERR`, `COMMAND.INI`, submission/confirmation record, `RESULT.JSON`, `EVENTS.LOG`, `EVENTS.BIN`, `STATUS.TXT`, `STATUS.JSON`, `STATS.JSON`, `MEDIA.JSON`, `CRASH.TXT`, `VERSION.TXT`, profile definitions directory. Generated files read-only to firmware policy. Use coherent snapshots with generation IDs rather than live arbitrary per-sector generation that invalidates host FAT caches; explicit refresh at safe boundary and separate live CDC telemetry. FAT corruption triggers regeneration while preserving independently stored active config/logs/telemetry; report loss of uncommitted staging if relevant. Prevent recursive diagnostic logging; diagnostic I/O tracked separately. Design must reconcile host caching, file editor behavior and safe regeneration; see validation backlog.

## Configuration
Atomic **set** of config plus referenced user profiles and overrides, candidate generation, validate syntax → schema/type/range → semantic dependency → board/profile compatibility → non-overridable safety. Unknown keys warn according to version policy; reject entire invalid candidate, retain last known-good and explain errors. Default safe recovery/factory reset independent of diagnostic FAT. Versioned schemas, migration with rollback/export, CRC and atomic dual-slot or equivalent journal commit. No silent partial activation. Portable export/import with controller/mechanism telemetry provenance; never adopt unrelated controller lifetime counts silently. Distinguish stored candidate vs active generation and pending activation. Explicit live reload where safe; startup/reconnect apply where required; topology changes may need reenum. Do not force USB reconnect for essential live maintenance submission. Schema descriptor should include name/type/default/range/units/activation/requires idle/dependencies/docs; generate docs/validation tables when useful.

### Diagnostic visibility

[INI schema 2](engineering/M1_SCHEMA_2.md) uses one optional setting under
`[diagnostics]`. Choose exactly `Letterless` (default), `AutoLetter` or
`Disabled`. The first two request a host mount policy. Disabled removes
the diagnostic storage interface and requires independent recovery.
Existing schema 1 files retain their boolean keys. Never mix the two
syntaxes. Opening a file does not convert it.

[M2 startup policy](engineering/M2_SIMULATION.md#classic-drive-post) accepts optional
`post_seek=Classic` (default), `Minimal` or `Disabled` per logical drive
in schema 1 and 2. Mechanical behavior is currently simulated.

The longer example below also includes future sections. It is a design
illustration and cannot be loaded as a complete M1 configuration.
```ini
[system]
schema_version=2
[drive_a]
physical_unit=0
presentation=Floppy
post_seek=Classic
profile=teac_fd505_525
instance_id=fd505-original-525
[drive_b]
physical_unit=1
presentation=Auto
post_seek=Minimal
profile=teac_fd505_35
[drive_b.overrides]
# head_settle_ms=<validated value>
[diagnostics]
visibility=Letterless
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

### Floppy interface command set (M1 host prototype)

Optional CONFIG.INI section for the [split USB experiment](engineering/M1_SPLIT_USB.md).

```ini
[usb]
floppy_subclass=SCSI
```

Omission selects SCSI. Values SCSI and UFI are ASCII case-insensitive.
Both drives share the choice. UFI remains experimental. The split USB
planner is read-only. [Writable command tests](engineering/M1_COMMANDS.md)
use disposable simulated sectors. Leave
presentation at Floppy on both drives for UFI. Auto and Generic require
SCSI. Diagnostics always use SCSI. Transport stays BOT. Duplicate or
unsupported values invalidate the candidate. Use ordinary spaces or tabs
around the equals sign throughout the file. The compact parser now trims
ASCII whitespace at key and value edges. Previously accepted Unicode
padding such as nonbreaking spaces can cause rejection. Revalidate old
snapshots before use. Apply topology changes only at safe reattachment.

### Per-drive presentation (M1 synthetic prototype)

In CONFIG.INI, put one optional `presentation` line in each logical drive
section, as illustrated above. It stays with that drive even when Windows
changes its letter. Keep the mechanism profile and instance ID separate.
Both INI schemas accept these values without regard to case.

| Value | Request at USB attachment |
|---|---|
| Floppy (default when omitted) | Answer READ FORMAT CAPACITIES with the real current block count and 512-byte sector size. |
| Generic | Request removable disk handling by declining that optional command on transparent SCSI. |
| Auto | Choose Generic for known 360 KB or 2.88 MB media at attachment. Otherwise use Floppy, including when empty or unknown. |

An invalid or duplicate setting rejects the candidate. Backups retain the
validated bytes. Older parsers can reject the new key. Omit it for the old
default. Only active settings at a fresh attachment select the policy.
Changing media updates capacity without reselecting the policy. Never
disconnect automatically to change drivers. Safely eject the whole controller
before reconnecting. Windows chooses the driver and letters. Even Floppy can
yield a generic disk. Neither presentation grants write or format access.

In a [Windows 11 SRAM trial](engineering/M1_DIRECT_IDENTITY.md#per-drive-presentation-on-windows-11),
Generic made the synthetic 1.2 MB disk appear as USB storage. Auto restored
floppy handling for that disk and selected generic handling for 360 KB.
With [Auto on both drives](engineering/M1_DIRECT_IDENTITY.md#auto-on-an-empty-drive-and-ed-media),
Windows recognized an empty floppy and read a synthetic 1.2 MB disk
after insertion without reconnecting. The 2.88 MB disk appeared as USB
storage. These results are limited to one Windows 11 host.
The [dispatcher](../../mountweazle/crates/core/src/scsi.rs) keeps diagnostics
and UFI separate. The host validated and embedded the settings. On-device
activation and physical media transitions still need qualification.
No released firmware exposes this setting.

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
