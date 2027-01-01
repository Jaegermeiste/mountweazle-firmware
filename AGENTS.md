# MountWeazle — repository instructions for Codex and contributors

**Baseline 1.0 approved 2026-12-10.** Independent firmware extension for Greaseweazle V4.1. Windows 11 native floppy storage (A:/B: where available), full upstream legacy functionality with safety policies, diagnostics and preservation. Hybrid C/Rust is decided, not up for silent reconsideration.

## Mandatory startup

After this file, read and follow [Engineering execution](docs/mountweazle/ENGINEERING_EXECUTION.md). Its startup sequence orders all remaining introductory reading, checkpoint recovery and reconciliation of the checkout and fork. Save meaningful work as it is produced, refresh checkpoints throughout execution and leave a recoverable handoff. Maintain GitHub traceability and preserve the authorization boundaries below.

Use the [pinned reference library](docs/mountweazle/REFERENCES.md#pinned-engineering-library) before relying on external hardware or protocol claims. Verify the applicable artifact digest and record the revision, section and target variant in the evidence. Keep publisher files in the ignored cache.

## Firmware mode names

Use **Mount mode** for host storage and **Flux mode** for exclusive Greaseweazle raw-flux access. In earlier documents Native means Mount and Legacy means Flux when naming these modes. Preserve stable identifiers, digest inputs, protocol values, upstream quotations and historical evidence. Terms such as host-native tests and native OS drivers retain their ordinary meanings.

## Mandatory operating rules
1. Inspect actual checked-out source, hardware docs and toolchain; never fabricate symbols, measurements, test runs or API compatibility. Record exact upstream and project commits. Check worktree and existing instructions; do not undo user work.
2. Start with M0: inventory, stock build, C/Rust linkage and flash/recovery constraints. Do not begin physical disk writes or native identity claims until corresponding gates. Build/test locally when permitted. Diagnostics MUST precede synthetic floppy identity probes after minimal BOT.
3. No hardware flashing, bootloader alteration, destructive media tests, external publication, Git push or significant commits without explicit user authorization; ask before operating on hardware. Never select a real disk by guess. Use disposable media and verify device/unit/medium identity. Do not use actual historical media for destructive tests.
4. Never weaken physical WP, board write-enable, preservation, media-generation checks, verified write default, physical write-through, safe host release, or timeout/safety envelopes to make tests pass. Fail closed for unsafe writes. No unsolicited raw protocol bytes. No auto replay of interrupted commands.
5. Retain upstream C where practical; new higher-level logic in safe `no_std` Rust, host-testable where applicable; narrowly audited C ABI. Keep stock build and upstream diff minimal. No gratuitous global formatting or refactors.
6. Prefer clear names/units, explicit state machines and contracts. Static memory by default. No unbounded retries/allocations, unchecked external lengths, unsafe blocks without documented invariants, unreviewed dependencies, fabricated placeholders or swallowed errors. Optimize only from measurement.
   Name parameters, const generics and local variables by their domain role and units. Apply the same standard in tests and probes. Limit single-letter indexes to obvious short loops. Follow the [naming rules](docs/mountweazle/engineering/CODING_STANDARD.md#parameter-and-variable-names) and run the host naming checks.
   Follow the [whitespace rules](docs/mountweazle/engineering/CODING_STANDARD.md#appropriate-use-of-whitespace) for local and global declarations, struct fields, parameters, repeated calls, assignments, conditions and tables. Use the isolated Tree-sitter environment described there. Finish formatting with `"$MW_FORMAT_PYTHON" -B mountweazle/quality/readability.py --write`, review the diff and rerun without `--write`. Run `"$MW_FORMAT_PYTHON" -B mountweazle/quality/test_readability.py` to check conformance. New formatting rules need an expected layout and a repeat-pass test.
   Use named compile-time constants for hardware capacities, addresses, protocol values and repeated sizes. Derive related limits from one definition with explicit units. Prefer scoped Rust `const` or C enums/macros over mutable globals. Keep independently specified test vectors literal when sharing constants would hide regressions.
   Follow the [stack and memory rules](docs/mountweazle/engineering/CODING_STANDARD.md#stack-and-memory). For Mount-mode stack, queue, ABI or call-path changes run the split ARM profiles, review peak chains and account for caller and exception frames. Keep production guard checks active. Prefer borrowing caller-owned storage. Preserve subscription isolation and keep routine memory samples out of flash.
7. Follow the [host quality gates](docs/mountweazle/engineering/QUALITY_RELEASE.md#host-quality-checks) for new or changed code. Extend CI coverage for new modules. Treat warnings as errors, preserve checks under NDEBUG and document narrow exceptions. Retain failing inputs and add deterministic regressions. Compare resource budgets. Run available appropriate checks; explicitly list not-run tests and blockers. Never mark requirement satisfied merely because implementation exists.
   Apply [Controller Security Assurance](docs/mountweazle/engineering/CONTROLLER_SECURITY.md) to each change. Record boundary review and evidence under MW-SEC-01. Revisit open checks at every milestone.
   Follow the [SSDF framework](docs/mountweazle/engineering/SECURITY_BASELINE.md). Consult and maintain the [preventive lessons register](docs/mountweazle/engineering/security-lessons.csv) on affected changes and at gates. Route reports through [SECURITY.md](SECURITY.md) and keep confidential evidence out of public records.
   For [verified documentation-only pushes](docs/mountweazle/engineering/QUALITY_RELEASE.md#documentation-only-changes), use the docs push checker. Never wait or poll for managed CodeQL on those changes. Report its current status separately and surface failures. Honor required merge checks.
   Follow [managed security checks](docs/mountweazle/engineering/MANAGED_SECURITY.md) at resumption, on PRs and at gates. Verify exact-SHA analysis evidence, review both Dependabot queues privately and hold affected work on unresolved high-priority findings. Never execute suspected malware.
8. Keep changes scoped and traceable. Record significant deviations as proposed ADRs, not silently changed requirements. Approved requirement changes need owner approval and baseline revision; implementation details may evolve with rationale. Update traceability/status/evidence and documentation with each milestone.
   Follow [continuous user guide review](docs/mountweazle/engineering/PROJECT_TRACKING.md#continuous-user-guide-review) on each change. Maintain a beginner guide task for every milestone, including future work. Keep original guide media under [mountweazle/wiki/media](mountweazle/wiki/README.md) and shared branding under mountweazle/brand. Check wiki drift before handoff. Apply the [guide review boundaries](docs/mountweazle/engineering/PROJECT_TRACKING.md#checking-for-drift) by content for every author. Keep security and compatibility checks for internal dependency updates. Never refresh the guide record solely for a routine pin update.
9. Do not replace upstream README or license. MIT applies to original contributions only; preserve existing notices and inventory third-party licenses. No public USB identifier without authorization.
10. Finish each work item with summary, changed files, requirement IDs, executed commands/results, measured resource impact (or unavailable), risks, deviations, next gate. Never claim hardware behavior from host simulation alone.

## Upstream tracking

Review the weekly Upstream watch and check both fork branches against Greaseweazle master before integrating changes. Inspect missing commits, licensing, compatibility and tests. Obtain authorization before publishing merges. Keep the validated stock baseline pinned until separately requalified.

## Build guidance
Start with [setup](docs/mountweazle/DEV_SETUP.md). Exact commands and paths must be checked at pinned baseline. Do not automatically flash generated artifacts. Keep USB under Windows ownership for Windows validation. Keep user data/credentials/captures out of public Git unless sanitized and explicitly approved.

## GitHub traceability
Follow the [project-management procedure](docs/mountweazle/engineering/PROJECT_TRACKING.md) for requirement, ADR, issue and verification links. Audit the mapping against ratified documentation before live updates. Record evidence separately from implementation status and preserve human-authored project decisions.

## Engineering references

Follow the [source review procedure](docs/mountweazle/ENGINEERING_EXECUTION.md#source-review)
when selecting command semantics or updating evidence. Check the
[reference inventory](docs/mountweazle/REFERENCES.md#revision-review)
at milestone entry and exit and investigate outstanding review alerts.
Keep the exact command, source revision, applicability and regression
test linked. Continue supported work when a document is unavailable.

## M2 simulation branch

M1 was accepted for private engineering. Use the
[package workflow](docs/mountweazle/ENGINEERING_EXECUTION.md#working-in-packages-from-m2-onward)
for shared acceptance, verification and bench planning. Follow the
[simulation scope and synchronization procedure](docs/mountweazle/engineering/M2_SIMULATION.md)
on `mountweazle-m2-drive-simulation`. Check its ancestry after dev advances.
Do not merge simulation work into M1, change milestone gates or operate hardware.
