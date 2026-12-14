# Status and evidence ledger

Updated 2026-12-14. Requirements Baseline 1.0 was approved 2026-12-10. The owner accepted the M0 software feasibility gate. M1 host-side transport work has started. The GitHub M0 milestone is closed with all eight items complete. Thirteen open destination issues retain the outstanding qualification work. [Closeout and verification checklists](https://github.com/Jaegermeiste/mountweazle-firmware/issues/2#issuecomment-7712565279) User-reported stock flux reads on GW A/B remain preliminary.

## M0 — Baseline and feasibility

The firmware 1.8 baseline is pinned at `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. Independent stock `prod-at32f4` and `debug-at32f4` builds passed with all five artifact formats and no compiler or linker warnings. See the [stock build record](engineering/M0_STOCK_BUILD.md). Requirements with partial evidence remain open.

The [formal M0 assessment](engineering/M0_EXECUTION.md) records the individual gates, command inventory, recovery artifact and M1 dependencies. Issue #20's mixed C/Rust proof passed for production and debug with +60 B flash and identical static SRAM. Host tests passed. Hosted stock CI passed at `509a781`; the [hosted M0 mixed-link run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49148401548) for development head `7e7ca5a` reproduced the local results for both AT32F4 configurations. The [resource budget](engineering/M0_RESOURCE_BUDGET.md) distinguishes captured board data, measured linker values, peripheral limits and pending experiments.

The installed MCU marking establishes 256 KiB nominal flash. The owner approved the 2 KiB update guard and verified-backup recovery policy with an explicitly confirmed factory reset fallback. The [layout and host checks](engineering/FLASH_UPDATE_ENVELOPE.md#approved-layout-and-host-acceptance) document the tested erase boundaries and settings recovery cases. The hosted M0 workflow passed the recovery, persistence and mixed-link checks at development head `fdd3604`. [Owner acceptance](https://github.com/Jaegermeiste/mountweazle-firmware/issues/10#issuecomment-7710516860) · [Hosted check](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49367443253) Runtime stack, timing, Windows identity and physical recovery remain unqualified. The saved stock capture identifies the development MCU, SRAM and USB personality under firmware 1.6.

## M1 — Transport and early observability

Issue #24 starts with a bounded command block wrapper decoder in the [host-testable Rust core](../../mountweazle/crates/core/src/bot.rs). It checks framing and wrapper fields, preserves the opaque tag, and borrows the declared CDB slice. The follow-up below adds software phase ordering and reset recovery. Subclass semantics, SCSI dispatch and endpoint I/O remain pending. This increment adds no linked firmware or hardware behavior. MW-USB-01, MW-SCSI-01, MW-SEC-01; ADR-004/018. The pinned USB MSC BOT 1.0 reference, sections 5.1 and 6.2, supplied the field and framing rules. [Reference library](REFERENCES.md)

At base `fdd3604`, four host tests cover short/long frames, bad signature, little-endian transfer lengths, zero-length direction, opaque tags, CDB padding, all flags and command lengths, and all LUN encodings for each supported maximum. From `mountweazle/crates/core`, run `cargo test --locked --offline`, `cargo fmt -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo build --locked --release --target thumbv7em-none-eabi`. The pinned Rust 1.100.1 host tests, lint/format checks and ARM library build passed. The decoder was published in `dfcda48`.

At base `dfcda48`, the [transport state machine](../../mountweazle/crates/core/src/transport.rs) and [host tests](../../mountweazle/crates/core/tests/phase_order.rs) model BOT 1.0 sections 5.3 and 6. A command remains active through confirmed CSW transmission. Early data termination uses endpoint HALT and clearance before status. Phase errors require reset recovery. The model counts relevant IN bytes and processed OUT bytes for residue, rejects premature successful completion, and discards command state on class reset. Recovery requires clear-HALT on IN followed by OUT. The endpoint adapter must quiesce pending transfers before reset and serialize completions; cancellation on the physical controller remains unverified.

All eight host tests passed, including the thirteen host/device intent cases, interrupted data in both directions, CSW bytes and reset ordering. The same format, Clippy and target build commands above passed with Rust 1.100.1. A target object containing a byte array sized by `size_of::<Transport>()` measured 20 bytes with `arm-none-eabi-nm -S --radix=d`. The production firmware has no linked instance. The phase ordering, reset recovery and PR checks were published at `a33e8aa`. [Hosted run](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49372965312)

The [synthetic SCSI integration tests](../../mountweazle/crates/core/tests/synthetic_scsi.rs) at development base `a33e8aa` drive one volatile direct-access scratch LUN through two RAM endpoint slots. The fixture implements TEST UNIT READY, standard INQUIRY, fixed-format REQUEST SENSE, READ CAPACITY(10) and bounded READ/WRITE(10). Each endpoint holds at most one 64-byte packet. Unconsumed data and CSWs apply backpressure; class reset cancels both slots. The scratch medium and staged replacement each occupy 1,024 bytes of host memory. A partial OUT never commits the staged replacement. The fixture lives exclusively under Cargo integration tests and adds zero production firmware bytes.

Rust 1.100.1 passed six new integration tests and all eight prior tests, format, Clippy and the ARM release library build. The new transcripts cover command failure/sense, last-block access, neighboring-block preservation, partial OUT and reset, direction mismatch, packet-slot backpressure and cancellation of a queued CSW. Reproduce with `cargo test --frozen --test synthetic_scsi` in `mountweazle/crates/core`. Only the core library is cross-compiled. Actual endpoint completions, multi-LUN behavior, diagnostic FAT, Windows binding and physical media remain separate work.

### M1 software evidence on development base `b4dff03`

The 98-byte experimental configuration groups diagnostic ACM interfaces 0/1 and one transparent-SCSI BOT interface 2. A descriptor walk checked class bindings, endpoint types and maximum packets against [candidate C](engineering/USB_PMA.md). Calculated usage is 464 of 512 PMA bytes including BTABLE and both EP0 banks. RAM tests covered BOT GET MAX LUN, class reset with a queued CSW, and independent ACM control-line and line-coding requests. Runtime PMA placement, notification scheduling, actual enumeration and host binding are open. The owner chose to leave the native identity unassigned pending review of the [identifier request](engineering/USB_IDENTIFIER_REQUEST.md). MW-USB-01/03/05 and ADR-004 apply.

The initial event dictionary distinguishes USB lifecycle, BOT reset, controller fault and journal failure. The bounded queue reserves one fault slot; two 18-byte events fit in the tested 64-byte record. Loss counters saturate. A journal failure can reach runtime diagnostics without recursively requesting persistence. An integrity envelope with store ID, version, generation, CRC and final commit marker isolates event batches and opaque settings/profile sets. Tests exercised 65 programming-prefix cuts, 512 individual bit flips, readback selection and conflicting equal generations. Semantic profile validation, format migration, rotation/wear, physical readback and restore remain open. This is local evidence for MW-LOG-01/02 and MW-CFG-01/02 under ADR-012/015.

Rust 1.100.1 passed all 22 host tests in both debug and release, formatting, all-target Clippy with warnings denied, and debug/release library builds for `thumbv7em-none-eabi`. Repeat with the frozen Cargo commands above in both profiles. Target object symbols sized by Rust layout measured 20 bytes for BOT state, 8 for the diagnostic port, 24 per in-memory event, 3 per filter and 208 for the eight-entry queue. Firmware has no linked instances. Device stack, timing and wear remain unmeasured. Three hosted jobs passed for the published M0 closeout SHA. [Hosted stock and mixed build](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49383858271)

### Candidate settings and profile validation

Development base `f2b122c`. The [validator](../../mountweazle/crates/core/src/settings.rs) parses an immutable schema-1 INI snapshot and resolves named mechanism profiles before exposing a candidate. This M1 subset supports drive A/B unit bindings, distinct instance IDs, profile references, and profile or per-drive head-settle times. The test bundle embeds named profile sections so a replacement includes the definitions it references. Timings are checked against caller-supplied per-unit limits. The [host fixtures](../../mountweazle/crates/core/tests/settings.rs) use synthetic limits. Unknown settings produce an explicit unsupported error in this subset. Production file assembly, broader schema, migration, activation boundaries and physical persistence remain open under MW-CFG-01/02 and ADR-005/012.

The experiment bounds input at 2,030 bytes and eight profile definitions. A validated candidate view occupies 56 bytes on thumbv7em and borrows its source. These are prototype bounds; the parser has no linked production instance. The tests rejected missing profiles, conflicting units or instances, malformed INI, unsupported schema, unavailable units and unsafe overrides before modifying the candidate slot. Recovery across all 257 byte-prefix cuts of a 256-byte replacement exposed exactly one complete generation. A committed, correctly checksummed payload containing a missing reference produced an explicit recovery error. Across the crate all 26 tests passed in debug and release; formatting, all-target Clippy with warnings denied and both ARM library builds passed. Reproduce from the crate with the frozen Cargo commands above and `cargo test --frozen --release`. Board timing, parser stack high-water and power-loss behavior on silicon remain unmeasured.

## External UFI reference

Jamie Craig's pinned implementation was inspected in a separate checkout. The [reference review](EXTERNAL_UFI_REVIEW.md) records source observations, author reports and independent host checks. The default PMA budget reproduces the reported 576-byte composite allocation. Hardware and host compatibility gates remain open.

## Licensing evidence

The repository has separate MIT terms for original MountWeazle contributions and preserved upstream terms and notices. The [engineering inventory](engineering/QUALITY_RELEASE.md#upstream-and-licensing) records the inherited LGPL-marked build script and installed Python dependency licenses. T-DIST-01 has partial evidence. Hosted source ZIP and tar.gz verification passed for all 149 exported files at `509a781`. The eventual release candidate requires its own dependency and artifact inventory.

## Evidence template
```
Date / operator:
Requirement IDs / test IDs:
Milestone:
Upstream SHA / project SHA / dirty status:
OS / compiler / tools / board / media fixture:
Authorization (if hardware/destructive/publish):
Command / procedure:
Expected:
Observed:
Status: PASS | FAIL | BLOCKED | NOT_RUN
Evidence path / checksum:
Resource impact:
Risks / deviations / ADR:
Next step:
```
Store sanitized evidence or local references; update TRACEABILITY.csv status only with actual evidence, retain history in repo. New requirement ID never reuse old ID; revise baseline with owner approval. Record open experiments and resolution; note any unrun tests in each change report.
