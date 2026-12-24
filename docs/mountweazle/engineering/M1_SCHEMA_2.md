# Settings schema 2 proposal

**Decision requested.** Use one diagnostic visibility policy in place of
two independent booleans. Retain schema 1 as the shipping candidate until
the new reader, converter, backup workflow and downgrade path are approved
and qualified together. This is a design for review under #28, MW-CFG-01/02
and ADR-012. Only the host rehearsal accepts the proposed syntax.

## Proposed file

```ini
[system]
schema_version=2
[diagnostics]
visibility=Letterless
[usb]
floppy_subclass=SCSI
[drive_a]
physical_unit=0
instance_id=left
profile=bench
presentation=Floppy
```

BENCH.INI still supplies the profile input `head_settle_ms` for
validation against the independently established mechanism limits. Preserve
both drive sections, overrides, identifiers, presentation, USB subclass
and profile dependencies. A settings edit must never expand an envelope.
No new clock, motor, write, journal or transport controls are implied.

## Compatibility contract

The INI schema, MWCF storage record and MWBK backup envelope have distinct
version numbers. Changing one does not change either of the others. Keep
the current 2,030-byte assembled limit and UTF-8 text rules. Use exactly
one schema declaration. Reject malformed versions, unknown keys, repeated
assignments and mixed visibility syntaxes before reserving an erase slot.
Schema 2 accepts the exact tokens below. Omission means Letterless.

| Schema 1 enabled | Automatic letter absent | Automatic letter false | Automatic letter true |
|---|---|---|---|
| Absent | Letterless | Letterless | AutoLetter |
| true | Letterless | Letterless | AutoLetter |
| false | Disabled | Disabled | Disabled |

* **Letterless** requests a visible storage interface without automatic
  drive-letter assignment. The host controls the actual mount policy.
* **AutoLetter** requests automatic assignment.
* **Disabled** omits diagnostic storage. Recovery must remain available
  independently of that volume.

On downgrade, emit `enabled=false`, `enabled=true` or
`auto_assign_drive_letter=true` for Disabled, Letterless or AutoLetter
respectively. Preserve an omitted setting as omitted. The conversion
preserves effective behavior. A dormant letter preference under Disabled
is lost. Re-enabling uses Letterless unless explicitly changed. Keep the
original backup for exact recovery, including comments and old choices.

## Deployment order

1. Verify a fresh off-device schema 1 backup with the source controller.
   Keep the original bytes. Opening, inspecting and mounting never migrate.
2. Install a dual-reader build only after the separate release and recovery
   gates. Have it continue writing schema 1 until explicit conversion.
3. Validate the entire source against its declared schema. Pin the directory
   revision and active generation. Translate in separate bounded scratch,
   validate the complete result against current board limits and report
   any size or dependency error without truncation.
4. Show the before and after choices. After explicit approval, commit the
   inactive settings copy using the next local generation. Verify readback
   and marker. Retain the current USB identity until a safe new startup.
   After an interrupted save choose the newest valid committed generation.
   Never reinterpret an unsupported newer schema as an empty store.
5. Before returning to schema-1-only firmware, explicitly commit and verify
   a compatible schema 1 set using the dual reader. Preserve an independent
   backup. A version-number edit or silent fallback can change behavior.

## Evidence and limits

The [review converter](../../../mountweazle/crates/core/tests/support/schema_review.rs)
runs only in host tests. It maps all nine combinations, handles omitted
sections and CRLF comments, checks stable canonical round trips and rejects
mixed syntax, invalid versions and size growth. A reverse conversion goes
through 4,099 erase, programming and marker cut points. Its dynamic strings
are host-only. A production implementation needs bounded caller-owned
scratch, measured stack and latency and explicit owner approval.

The [shared writer tests](../../../mountweazle/crates/core/tests/support/shared_store.rs)
build both MWBK envelope versions without the exporter. Each imports source
generation 42 into local generation 7 as generation 8, checks all 4,099
cut points and re-exports a local v2 backup. Source bytes remain unchanged.
A v1 opaque source can supply a portable candidate but cannot prove
same-controller rollback. A v2 origin from another controller also fails
that check. Origin metadata and CRC are not authentication. Reject untrusted
sources. Invalid destination limits, stale generations, unknown INI or
envelope versions and contention do not authorize an erase.
