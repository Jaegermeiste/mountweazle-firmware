# Engineering execution and handoff

**Procedure version 1.7 · 2026-12-20.** Applies to human-assisted and autonomous work on the MountWeazle fork. Revision 1.7 scopes guide review by content. Revision 1.6 integrates managed security checks. Revision 1.5 adds continuous user guide review. Revision 1.4 adopts SSDF 1.1, preventive lessons and release provenance planning. Revision 1.3 adds controller security review. Revision 1.2 adds repeatable host quality checks. Revision 1.1 adds source review. Revision 1.0 brought session startup, work selection, evidence and handoff into one procedure under MW-ENG-07, MW-TST-01 and ADR-019. “Must” identifies a required action. “Should” identifies a recommendation where the engineer may document a better fit.

## Authority and session startup

Requirements Baseline 1.0 and subsequently ratified amendments govern product scope and acceptance. Accepted ADRs govern design decisions. Follow their safety precedence and change control. The roadmap defines milestone gates. Use current user authorization for operations. For questions of fact, inspect the checkout, live remote objects and reproducible evidence for the exact revision. GitHub tracks execution. A checkpoint is a local recovery hint. Conversation may clarify intent but must never be necessary to reconstruct project state. Report conflicting evidence or substantive document conflicts, retain both records and pause affected decisions pending owner review.

At every startup or resumption, complete these steps in order:

1. Read the root [AGENTS.md](../../AGENTS.md).
2. Read this procedure.
3. Read [Start and status](START_HERE.md), [requirements](REQUIREMENTS.md), [decisions](DECISIONS.md), [roadmap](ROADMAP.md), [architecture](ARCHITECTURE.md) and [open validations](VALIDATION_BACKLOG.md), in that order. Read the applicable subsystem specification, [coding standard](engineering/CODING_STANDARD.md), [traceability matrix](TRACEABILITY.csv) and relevant evidence before edits. Use the [status ledger](STATUS.md) to locate milestone evidence.
4. Run the [recovery procedure](engineering/SESSION_RECOVERY.md). Read both representations of the latest valid generation. A fresh clone can start from the ledger, published evidence and issues. Record any missing local-only artifacts.
5. Inspect repository identity, branch, HEAD, index and working tree. Run `git status --short --branch --untracked-files=all`, `git diff` and `git diff --cached`. Inspect existing untracked work locally. Preserve staged and unrelated edits.
6. Identify the intended fork and branch before remote operations. Compare HEAD with the live fork ref using `git ls-remote`. Where needed fetch the named fork branch, then inspect `git log --left-right --oneline HEAD...@{upstream}`. Record local-only commits and remote-only commits. A cached tracking ref can be stale. Divergence requires reconciliation before publication.
7. Reconcile the milestone, issue, parent, blockers, Project fields, verification evidence and open decisions via the [tracking procedure](engineering/PROJECT_TRACKING.md). Discover the outcome of interrupted operations using stable identifiers, commit SHAs and artifacts. Record unknown outcomes when offline.
8. State the current objective and scope, choose the earliest incomplete dependency-ready action and publish a reconciled checkpoint. Execute authorized work through verification and handoff.

## Choosing and preserving work

Within authorization, milestone entry criteria and safety limits, choose one coherent reviewable package per cycle unless directed otherwise. Apply this order: explicit user direction; interrupted work; milestone prerequisites; safety-critical defects and integrity risks; dependency-blocking investigations; highest-priority ready implementation; then verification, documentation and debt. An unsafe operation stays blocked regardless of priority. Record the blocked dependency and proceed with independent authorized work.

Before implementation record the issue and milestone (or an explicit unmapped local task), applicable requirement/test and ADR IDs, prerequisites, scope boundaries, reference revisions, acceptance criteria, verification method, resource constraints and known risks. Check the actual source and target. Complete the authorized package beyond planning.

Assume execution can end without warning through application loss, restart, connectivity or tool failure, rate limits or context exhaustion. Save usable source, research, calculations, design findings, tests, budgets and outstanding decisions incrementally. Persist logs, artifact digests and partial results before another long operation. Keep durable conclusions in the topic record or ledger, and resumable local state in the ignored checkpoint directory. Deferring all writes to handoff is prohibited. Observe the [publication triggers](engineering/SESSION_RECOVERY.md#publish-a-generation), including events before and after external mutations, meaningful increments, approval requests, anticipated limits and roughly every 10–15 minutes during extended work.

## Working in packages from M2 onward

Group related issues around one observable result. Before coding, write a
short table in the relevant evidence document with one row per issue,
test IDs, offline pass criteria and the evidence that still needs hardware.
Use the [first M2 package](engineering/M2_SIMULATION.md#first-integrated-m2-package)
as an example. Reuse existing tasks and their acceptance tests.

1. Start with an end-to-end simulation across the affected boundaries.
   Run focused regressions while iterating, then the combined quality
   checks before requesting one review and publication decision.
2. Keep one active integration package. If a dependency blocks it, record
   the specific input needed and continue independent offline checks.
   Group compatible bench cases by wiring and power state. Call out
   cable changes, elevation and stop conditions before requesting approval.
3. Report results, remaining evidence and estimated progress by issue.
   Verify the published SHA once for the whole package. Reuse that evidence
   across issues and close each only when its own acceptance tests pass.

Keep checkpoints throughout. Separate approvals for hardware, persistent
changes, release and other restricted actions still apply.

## Design and engineering evidence

Apply the architecture and coding standard at each changed boundary. Preserve the pinned upstream C timing and hardware paths where practical; isolate MCU-specific experiments and keep new higher-level Rust host-testable behind the audited C ABI. Review effects on exclusive drive ownership, write protection, physical write-through, media generations, fault containment, atomic configuration and diagnostic availability using the applicable subsystem documents. Preserve Flux mode compatibility with Greaseweazle and upstream attribution. Compare against the stock baseline before attributing regressions to a new subsystem.

Label each material assumption or conclusion **documented** (publisher or source revision and section), **measured** (setup, method and observation), **calculated** (inputs and derivation), **estimated** (model and uncertainty), **unverified** (missing evidence) or **disproven** (contradicting evidence and affected prior claim). Identify hardware variant, silicon revision, software SHA and configuration as applicable. Use the [reference inventory](REFERENCES.md#pinned-engineering-library) and verify publisher, revision, digest, chapter and applicability for hardware, protocol and toolchain decisions. Cache third-party documents locally under their licensing restrictions. Record inaccessible sources and contradictions; qualify conclusions until resolved.

For material resource changes compare before/after on the same target and build settings using the [resource ledger](engineering/M0_RESOURCE_BUDGET.md). Account for application load, bootloader and flash reservations, static SRAM, stack, heap, persistent storage and erase constraints; PMA, endpoint registers, DMA channels, timers, IRQ priority/latency; flux, track/cache and codec buffers; CPU load and timing margin. Record units, owners, peak simultaneous use, assumptions and remaining margin. Separate measured costs from estimated demand. Check alternate peripheral configurations and silicon limits before declaring a default capacity absolute.

For changes affecting stack usage, ownership or callback depth, apply the
[stack and memory standard](engineering/CODING_STANDARD.md#stack-and-memory).
Compare production and debug peaks per entry, report static SRAM and flash
deltas and retain the [ARM evidence](engineering/QUALITY_RELEASE.md#mount-stack-gates).
Distinguish simulated IRQ inputs from observed exception nesting. Carry
unmeasured paths forward explicitly. Report estimated milestone work and grouped
operator interventions at handoff.

## Verification and release gates

Select checks against the [test plan](TEST_PLAN.md), [development environment](DEV_SETUP.md) and [quality and release procedure](engineering/QUALITY_RELEASE.md). For every increment inspect the source/documentation diff and record commands, inputs, revision, environment, expected and observed results, exit status, artifact paths and hashes as applicable. Record omitted checks and their reason.

Follow [Controller Security Assurance](engineering/CONTROLLER_SECURITY.md) at resumption, during change review and at each milestone. Record applicable trust boundaries, allowed side effects, safe failure observations and gaps. Keep implementation and acceptance evidence separate.

Use the [security framework](engineering/SECURITY_BASELINE.md) at milestone entry and exit. Apply the [lessons and private handling procedure](engineering/CONTROLLER_SECURITY.md#preventive-review-and-private-reports) to changes and weekly reviews. Record affected keys, reviewer, evidence limits and deferred actions. Follow the [SBOM and provenance roadmap](engineering/QUALITY_RELEASE.md#sbom-and-provenance-roadmap) when dependencies or deliverables change.

Apply [continuous user guide review](engineering/PROJECT_TRACKING.md#continuous-user-guide-review) during each change and at every gate. Check the staged inputs and wiki revision, record user impact and keep release instructions aligned with supported behavior. Apply the [drift rules](engineering/PROJECT_TRACKING.md#checking-for-drift) regardless of author. For internal test and dependency updates, retain security and compatibility checks and review any change to actual user behavior even when the guide check passes.

Apply [managed security checks](engineering/MANAGED_SECURITY.md) on resumption, dependency changes, PRs, weekly review and milestone gates. Record job completion, uploaded coverage and private alert disposition independently. Flag missing evidence. Keep confidential records out of public tracking.

For code and test changes, follow the [host quality checks](engineering/QUALITY_RELEASE.md#host-quality-checks) and applicable extended checks. Register each new module in the appropriate compiler, analysis and stress jobs. Review warnings at their source and exercise failure paths. Record tool exceptions, bounds, missed coverage and the exact revision tested. Distinguish local, hosted, emulated and physical evidence. A workflow definition alone provides no hosted result.

| Work | Minimum relevant review and evidence |
|---|---|
| Documentation and governance | Check links, reading order, IDs, precedence and instructions by following them from a clean process. |
| Tooling | Exercise normal entry points, existing data, malformed inputs, boundaries, failure injection, interrupted writes and retries. Check for unrelated side effects and disclosure. |
| Research or simulation | Pin sources, show assumptions and calculations, test boundaries against an independent reference when available. Record experiments needed on actual hardware. |
| Firmware | Build production and debug independently; run applicable unit, integration, static analysis, simulation, protocol and regression checks. Exercise fault and recovery paths. Compare resource deltas, artifact integrity and stock compatibility. |
| Hardware or host behavior | Obtain applicable authorization, identify fixtures and revisions, progress through synthetic tests before media. Record observed interoperability, safety and timing evidence. |

Track **planned, started, implemented, built, tested, verified, approved, committed, pushed and released** separately, with evidence for each applicable state. Compilation establishes a build result. Physical and Windows claims require observations on the applicable target. Preserve failing logs, isolate regressions with a known-good comparison, and document inconclusive results or unexpected costs. Fix and retest within scope or link a blocker and leave acceptance open.

## GitHub, decisions and permissions

Use the companion mapping and dry-run/online audit in the tracking procedure. Maintain parent/sub-issue links, dependencies, milestone, requirements/ADRs, reviewed risk, workflow status, independent verification status, acceptance evidence and release blockers. Measure separately (1) mapped requirements, (2) implementation progress, (3) requirements with verification procedures and (4) requirements whose acceptance evidence passes. Report denominators and deferred scope. Issue closure cannot establish compliance. Review documented entry/exit criteria with evidence and owner disposition before advancing milestones or declaring release readiness.

Before an authorized external change, checkpoint intent, fork, stable object key, expected state and desired outcome. Afterward read back and record the actual URL/ID/SHA. If interrupted, rediscover by key and compare content, relationships and history. Reuse completed operations, retry only missing authorized steps and preserve human edits. Stop ambiguous mutations. If offline, record pending intents locally, continue independent work and reconcile before transmitting.

Engineers may choose reversible implementation details within scope. For a substantive deviation or unresolved tradeoff record the decision needed, governing IDs, evidence, alternatives with advantages and disadvantages, resource, safety and compatibility effects, recommendation, consequences of deferral and blocked work. Link it to the checkpoint and applicable issue. Use the ADR proposal and baseline amendment process for changes to ratified scope. Obtain the owner's decision before implementing the affected departure.

Within an authorized task, inspection, public research, local scoped edits and branches, non-destructive builds/tests, static analysis, simulations, isolated experiments, local checkpoints, traceability and authorized fork tracking maintenance may proceed. Preserve current grants within their actual scope. Separate explicit authorization is required for commits, pushes, force pushes/history rewrites, release publication, upstream changes, visibility or permission changes, system-wide installs, destructive filesystem operations, hardware operations including flashing, physical media, bootloader protection and option bytes, and amendments to ratified requirements or ADRs. A snapshot can record a grant but cannot create or renew one. Continue routine authorized work without repeated approval requests.

## Completion and recovery handoff

Before reporting completion, verify the actual diff, branch/upstream relation, external outcomes and evidence, then **publish and read back the final checkpoint**. Give a concise handoff covering:

- Repository and Project state, milestone and issue links, recovered work and completed work.
- Created, changed or removed files, governing IDs, findings and architectural implications.
- Build, test and regression results, resources versus baseline, verification still needed and evidence locations.
- Tracking updates, risks, blockers, pending decisions and approvals.
- Uncommitted and unpushed work, proposed commit message, checkpoint generation/location and recovery status.
- Next dependency-ready package and exact next executable action, including any required approval.

For a missing or damaged local history, rebuild this handoff from the repository, current issue records and evidence. Restore private artifacts only through an authorized channel. Carry unknown outcomes forward explicitly.

## Version 1.0 validation record

At development HEAD `39918a9`, the original archive prompt and recovery guide both supplied partial startup sequences. The installed entry now points to the single sequence above. Existing baselines, milestone gates, tracking map, release policy and ignored storage locations retain their roles. The original helper already published atomic JSON/Markdown pairs; schema 2 adds session identity, Git comparison, resources and pending decisions. No new requirements or ADRs were established.

Run `python3 docs/mountweazle/engineering/test_checkpoint.py` from the checkout root. Two disposable-clone tests passed on 2026-12-12, including legacy upgrade, interrupted publication, damaged summary, unknown schema, stale writer, branch/status mismatch, sensitive-input rejection, and preservation of staged, modified and untracked files. The original local regression also passed. All 44 local Markdown references in the four entry/procedure documents resolved, including their fragments.

A separate fresh Python process read the published local checkpoint, identified the objective and M0 issue 22, and verified the branch against the live fork. Starting from a recorded pre-mutation generation, it found exactly one matching SHA-linked comment on each of issues 21 and 25 and avoided replay. The live read-only audit passed for 48 issues, 91 dependency links, 49 Project items and nine views. These results cover local WSL filesystem semantics and observed fork state. They do not establish cross-machine recovery of ignored artifacts, prove credentials absent from arbitrary free text or qualify firmware or hardware behavior.

## Source review

For new protocol behavior record the applicable command, subclass,
fields, requirement/test IDs, source revision and section, expected
result, independent check and remaining uncertainty. Use the following
order for interpreting protocol semantics.

1. Published applicable specifications, including USB-IF UFI for UFI command blocks and BOT for transport.
2. Official dated drafts with any differences from the published edition flagged.
3. Publisher documentation and registries within their stated scope.
4. Reproducible device and host observations with fixture and version.
5. Revision-pinned implementation examples and independently authored comparison tests.
6. Labeled hypotheses awaiting evidence.

Distinguish protocol obligations from observed interoperability. Host
behavior establishes what that host did. Capture contradictory evidence
and escalate unresolved conflicts before changing required behavior.
Keep unsupported or safety-sensitive operations closed. Isolate missing
evidence to the affected claim, record it on the appropriate issue and
continue independent work. Never infer compliance from a registry,
source example, passing simulation or inaccessible standard.

At milestone entry and exit follow the [revision review](REFERENCES.md#revision-review).
Review monthly T10 drift reports and check relevant publisher errata
before qualification. Keep licensed materials in the ignored cache,
respect access restrictions and obtain authorization before submitting
personal information, accepting terms or making purchases.
