# M1 Windows identity without a reference drive

2026-12-20 · [#29](https://github.com/Jaegermeiste/mountweazle-firmware/issues/29)
and [#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11).
MW-USB-02, T-USB-02, MW-USB-01/03, MW-SCSI-01, MW-SEC-01,
EXP-04–06, ADR-004/018/019. Local tests based on `d213412e835957640d3f1173a0c39d09814645db`.

## Decision and scope

The owner has retired the FD-05PU from the current work plan. Do not wait
for it or buy a replacement. The FD-505 combo mechanism remains in scope.
The original T-USB-02 TEAC comparison is deferred pending acceptance review.
It has no passing result. The proposed refinement is to require direct
Windows 11 observations for MountWeazle and make comparison with a known-good
USB floppy optional. Keep all existing classification, identity, format and
letter evidence. A reference drive can explain differences but cannot
establish MountWeazle behavior. Retaining the comparison as mandatory
would leave gate closure dependent on separate hardware.

## Direct measurement plan

1. Complete the diagnostic and CDC prerequisites. Obtain USB identifier
   authorization and separate bench approval. Use an isolated controller
   and generated sectors only. Pin the Windows 11 build, firmware hash,
   descriptor variant, controller, host port and device topology privately.
2. Start with diagnostics, then a single synthetic floppy, then two synthetic
   drives with diagnostics. Hold firmware and layout constant within each
   before/after pair. Run separate pairs for reconnect, reset, restart and
   resume. Compare different descriptor variants in separate runs.
3. Use the [collector](../../../mountweazle/probes/windows/inspect_identity.ps1)
   with exact storage and USB instance paths. Correlate each role independently
   using the protocol trace, role-specific serial where available, capacity
   and observed parent. Never infer a role from its letter or LUN position.
   Keep raw JSON, traces and hardware IDs private. Verify inbox provider,
   actual loaded stack and driver version in Windows. Record unavailable
   attributes explicitly. Keep hardware identity and inbox driver evidence
   even if a matching token appears.
4. Record actual letter assignments with A/B free and occupied, diagnostic
   visibility and ability to assign and recover it. Check format support
   separately using the [Windows experiment](../USB_HOST.md) and an approved
   synthetic target. Never redirect tests to an available real disk.
   Record generic-disk fallback or ambiguous binding as unresolved.
5. For each layout compare the same roles across the two sessions. Preserve
   the private observations, timestamps and any unexplained differences.
   A preliminary match does not demonstrate unique identities, mounting,
   repeatability on other hosts, formatting or physical drive safety.

## Offline checks

Run on existing files only, from the checkout root. Each pair is ordered
before then after. Omit roles absent from the selected layout.

```sh
engineering=docs/mountweazle/engineering
python3 -B "$engineering/repeat_identity.py" \
    --drive-a "$FIRST_A" "$SECOND_A" --drive-b "$FIRST_B" "$SECOND_B" \
    --diagnostics "$FIRST_DIAG" "$SECOND_DIAG"
.venv/bin/python -B -m unittest discover -s "$engineering"
(cd mountweazle/crates/core && cargo test --frozen --test synthetic_scsi)
```

The checker requires distinct schema-1 files, one reported build and
non-overlapping capture times. It compares ordered hardware and compatible
IDs, class, service, driver version, status and exact leaf tokens, without
printing private values. Exit 0 means the supplied pairs matched these
screens. Exit 1 requests review and 2 indicates unusable input. Copied files,
incorrectly labelled roles and the Windows edition cannot be authenticated
by this schema. Inspect the original evidence. The pinned [Microsoft USBSTOR
identifier table](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/identifiers-generated-by-usbstor-sys)
allows GenDisk and GenSFloppy for direct access. Checked cached
`win-usbstor.md` at c779498a against the [manifest](reference-manifest.json).
The expected tokens are experimental filters.

## Results and limits

The transparent SCSI RAM fixture enumerated all 3 single, 6 paired and
6 triple ordered layouts twice from cold state. GET MAX LUN, role-specific
VPD serials and capacities matched. Each synthetic floppy rejected writes
before data. Reading sense in reverse request order kept protection errors
separate from diagnostics. No actual USB controller, UFI binding or Windows
mount was exercised. The fixture assumes a known role map and does not
select a production LUN order.

Local validation passed 123 Rust tests each in debug and release, 25 in the
synthetic suite, 41 engineering Python tests including four new repeat tests,
Clippy, formatting, actionlint, Valgrind and ASan. The dated nightly download
failed. Local ASan used installed nightly 4d56d8a17. Line coverage 97.38%,
regions 95.21%. No target code, flash, PMA, SRAM or dependency changes.
Codex reviewed usb-lifetime, usb-packet-capacity and media-authority. The
reordered slot map is confined to a fresh host fixture with bounded roles.
Evidence in ignored `.session/m1-direct/`. Hosted results for the preceding
commit do not cover these changes. No supported user-facing behavior changed.
