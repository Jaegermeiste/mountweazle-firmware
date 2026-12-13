# MountWeazle — repository instructions for Codex and contributors

**Baseline 1.0 approved 2026-12-10.** Independent firmware extension for Greaseweazle V4.1. Windows 11 native floppy storage (A:/B: where available), full upstream legacy functionality with safety policies, diagnostics and preservation. Hybrid C/Rust is decided, not up for silent reconsideration.

## Session startup and checkpoints

At every start or resumption read the latest valid local checkpoint and recovery summary, inspect the actual checkout, reconcile Git and GitHub, then refresh the checkpoint. Follow the [session recovery procedure](docs/mountweazle/engineering/SESSION_RECOVERY.md) throughout execution. Save meaningful artifacts incrementally and preserve existing work and approval boundaries.

## Read first
- [Start and status](docs/mountweazle/START_HERE.md) then [requirements](docs/mountweazle/REQUIREMENTS.md) and [decisions](docs/mountweazle/DECISIONS.md).
- [Roadmap](docs/mountweazle/ROADMAP.md), [architecture](docs/mountweazle/ARCHITECTURE.md), [open technical validations](docs/mountweazle/VALIDATION_BACKLOG.md).
- Read relevant subsystem specification and [engineering standard](docs/mountweazle/engineering/CODING_STANDARD.md) before edits. Use [traceability](docs/mountweazle/TRACEABILITY.csv) to associate work with requirement and test IDs.

Use the [pinned reference library](docs/mountweazle/REFERENCES.md#pinned-engineering-library) before relying on external hardware or protocol claims. Verify the applicable artifact digest and record the revision, section and target variant in the evidence. Keep publisher files in the ignored cache.

## Mandatory operating rules
1. Inspect actual checked-out source, hardware docs and toolchain; never fabricate symbols, measurements, test runs or API compatibility. Record exact upstream and project commits. Check worktree and existing instructions; do not undo user work.
2. Start with M0: inventory, stock build, C/Rust linkage and flash/recovery constraints. Do not begin physical disk writes or native identity claims until corresponding gates. Build/test locally when permitted. Diagnostics MUST precede synthetic floppy identity probes after minimal BOT.
3. No hardware flashing, bootloader alteration, destructive media tests, external publication, Git push or significant commits without explicit user authorization; ask before operating on hardware. Never select a real disk by guess. Use disposable media and verify device/unit/medium identity. Do not use actual historical media for destructive tests.
4. Never weaken physical WP, board write-enable, preservation, media-generation checks, verified write default, physical write-through, safe host release, or timeout/safety envelopes to make tests pass. Fail closed for unsafe writes. No unsolicited raw protocol bytes. No auto replay of interrupted commands.
5. Retain upstream C where practical; new higher-level logic in safe `no_std` Rust, host-testable where applicable; narrowly audited C ABI. Keep stock build and upstream diff minimal. No gratuitous global formatting or refactors.
6. Prefer clear names/units, explicit state machines and contracts. Static memory by default. No unbounded retries/allocations, unchecked external lengths, unsafe blocks without documented invariants, unreviewed dependencies, fabricated placeholders or swallowed errors. Optimize only from measurement.
7. Mandatory tests/lint/format/budgets for new code. Run available appropriate checks; explicitly list not-run tests and blockers. Never mark requirement satisfied merely because implementation exists.
8. Keep changes scoped and traceable. Record significant deviations as proposed ADRs, not silently changed requirements. Approved requirement changes need owner approval and baseline revision; implementation details may evolve with rationale. Update traceability/status/evidence and documentation with each milestone.
9. Do not replace upstream README or license. MIT applies to original contributions only; preserve existing notices and inventory third-party licenses. No public USB identifier without authorization.
10. Finish each work item with summary, changed files, requirement IDs, executed commands/results, measured resource impact (or unavailable), risks, deviations, next gate. Never claim hardware behavior from host simulation alone.

## Build guidance
Start with [setup](docs/mountweazle/DEV_SETUP.md). Exact commands and paths must be checked at pinned baseline. Do not automatically flash generated artifacts. Keep USB under Windows ownership for Windows validation. Keep user data/credentials/captures out of public Git unless sanitized and explicitly approved.

## GitHub traceability
Follow the [project-management procedure](docs/mountweazle/engineering/PROJECT_TRACKING.md) for requirement, ADR, issue and verification links. Audit the mapping against ratified documentation before live updates. Record evidence separately from implementation status and preserve human-authored project decisions.
