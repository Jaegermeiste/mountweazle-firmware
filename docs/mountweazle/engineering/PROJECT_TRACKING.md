# GitHub project-management and traceability procedure

GitHub tracks execution. Requirements Baseline 1.0, its approved ADRs, and any subsequently ratified changes govern scope and acceptance. See [requirements](../REQUIREMENTS.md), [decisions](../DECISIONS.md), [architecture](../ARCHITECTURE.md), [roadmap](../ROADMAP.md), [test plan](../TEST_PLAN.md), and [status](../STATUS.md).

## Proposed operating model

- Use milestone parent issues for M0–M8 and F1. Their sub-issues cover independently actionable work packages and a separate exit-gate review. The package manifest holds stable keys, requirement links, ADRs and prerequisites. Some requirements span milestone gates. In particular, MW-SYS-01 remains assigned to M3, with writes and format covered later and full Windows acceptance revisited in M8. MW-SYS-03 remains V1 in M2 while later OS qualification stays in F1. These cross-references leave the normative milestones intact.
- MW-USB-05 spans private M1 operation (#25) and production qualification
  ([#66](https://github.com/Jaegermeiste/mountweazle-firmware/issues/66)).
  Start qualification when the allocation arrives. It can proceed before M5
  completes. Both #45 and the M8 exit gate #16 require it. The private test
  PID cannot satisfy production acceptance.
- Track V1 and Future separately. M0–M8 are sequenced by documented exit criteria, and F1 remains a separate future backlog without release dates. Research permitted early by the roadmap can be recorded against its planned work without treating research as milestone acceptance. GitHub dependency links express work order and never transfer acceptance status.
- Preserve repository labels. Use `type:` for work types, `area:` for subsystem, and `scope:` for release or ownership. Keep safety, hardware-validation, data integrity, security and risk labels distinct. Use the risk and safety labels and fields only after an engineering review. Existing bug and documentation labels remain usable.
- Reuse GitHub's Milestone, Assignees, Labels, Repository, and Status fields. Status tracks work and runs from Backlog through Ready, In Progress, In Review, Verification and Done. Verification status tracks evidence independently. Use Target release, Requirement references, ADR references, Verification method, Hardware validation, and Risk classification. Leave Safety classification optional and preserve any existing values. Leave effort, priority, dates and assignees unset unless established. The CSV priority column classifies release scope.
- Keep issues and milestones open when evidence covers only part of acceptance. Record the scope of any Passed verification in the issue. For example, the stock-build record at `e6396e9` and the [isolated mixed-link result](M0_EXECUTION.md) cover distinct parts of M0. Review the [current evidence ledger](../STATUS.md) for remaining gates.

## V1 prerelease sequence

After M5 review (#15), [Alpha](https://github.com/Jaegermeiste/mountweazle-firmware/issues/73)
covers the integrated candidate and profiling decision. [Beta](https://github.com/Jaegermeiste/mountweazle-firmware/issues/74)
rehearses real workflows and recovery on the selected build.
[Stable release](https://github.com/Jaegermeiste/mountweazle-firmware/issues/8)
retains its original milestone number on GitHub (7) and exit review #16.
Earlier evidence referring to M6 stable or verify-M6 belongs to M8 and
verify-M8 now. No requirement text or acceptance test changed. The
primary milestone for MW-SYS-04, MW-TST-02, MW-DIST-02 and MW-DIST-03
follows stable release to M8. Prerelease tasks supply additional evidence.

## Profiler work across M2 and Alpha

[Profiler Improvement](https://github.com/Jaegermeiste/mountweazle-firmware/issues/79)
is the first new M2 feature after the existing simulation work. Use the
**High** priority field for the feature and its five tasks. Priority is
independent of risk. Leave priority blank where no order was agreed.

| Task | Evidence |
|---|---|
| [#80](https://github.com/Jaegermeiste/mountweazle-firmware/issues/80) | Comparable host reports with workload and toolchain identity |
| [#81](https://github.com/Jaegermeiste/mountweazle-firmware/issues/81) | Trace parity and bounded context for failures |
| [#82](https://github.com/Jaegermeiste/mountweazle-firmware/issues/82) | Hot paths and targeted memory accesses |
| [#83](https://github.com/Jaegermeiste/mountweazle-firmware/issues/83) | Separate IRQ body, modeled nesting and measured peaks |
| [#84](https://github.com/Jaegermeiste/mountweazle-firmware/issues/84) | USB event correlation and separate CPU and peripheral times |

Use [profiler-dev](https://github.com/Jaegermeiste/mountweazle-firmware/tree/profiler-dev)
for profiler development. Link the branch and relevant PRs on each
affected Feature, Task and Bug. Reference the affected issues from each
PR. Keep the feature open until the work is verified. Once stable,
review integration into development and M2 separately. Avoid carrying
M2 simulation changes into development through the profiler branch.

At Alpha, [#85](https://github.com/Jaegermeiste/mountweazle-firmware/issues/85)
uses the M2 evidence to prepare compiler profiles. It precedes
[#86](https://github.com/Jaegermeiste/mountweazle-firmware/issues/86),
which evaluates whether PGO benefits the supported firmware.

## Tracking remaining work

Use GitHub's native issue type alongside existing labels. Use **Feature**
for milestone parents and independently deliverable capabilities, **Task**
for an action, investigation or review, and **Bug** for a defect in expected
behavior. Classify by purpose. An issue with several related concepts may
still need only one acceptance decision.

For a separately verifiable subtask, link a child Task under its immediate
work package, put it on the same milestone and board, and mark it as
blocking its parent when the parent cannot close without it. Keep checks
that share one setup and decision together in the Task checklist. Avoid
creating issues for individual commands, retries or cable movements.

* Set **Hardware validation** to **Required** when acceptance depends on
  board evidence, including a gate that requires that evidence. Use **Not
  required** for independent offline or review work. This field describes
  the need, even after completion. Verification status tracks the outcome.
* In progress reports, include the parent number, Task number and name,
  estimated subtask completion, and remaining evidence. Highlight expected
  cable changes, power cycles, UAC prompts and owner decisions separately.
  Group compatible bench actions. Record shared setup once.
* Keep estimates separate from parent issue progress and acceptance.
  Update the [M1 ledger](../STATUS.md#remaining-m1-subtasks-and-operator-involvement)
  as evidence changes. Link existing Tasks before creating new ones.

### Ownership and defects

When work starts, assign the person taking responsibility. Preserve
existing collaborators and confirm the handoff when ownership changes.
Leave queued work unassigned until someone takes it.

Open a child **Bug** for a substantial failure such as repeated USB resets,
a data integrity risk or a defect that blocks qualification. Record the
expected and observed behavior, reproduction steps and evidence. Link one
Bug to its closest parent and mark each affected acceptance task as blocked.
Handle minor development fixes in the existing task. Close the Bug once
the fix is integrated and verified, with a link to the regression results.

### Field review

When creating work or recording a change in scope, evidence or blockers,
check the native issue type and these three Project fields. Read back
the values after updating them. Pull requests have project fields but no
native issue type. Keep the existing labels for views that filter on them.

| Field | Decision |
|---|---|
| Risk classification | Estimate the impact of a mistake in the work as scoped. **High** for loss of data or device access, wrong-device operations, hardware damage, invalid recovery or release clearance. **Medium** for integration, interoperability, reporting, procedural or evidence errors with a bounded recovery path. **Low** for isolated, reversible tooling or informational work. Revisit when the failure consequences change. |
| Hardware validation | Count required target evidence, including evidence the task consumes. A software-only feasibility gate can pass with later hardware qualification explicitly carried forward. A guide walkthrough can use the supported build record. |
| Verification status | **Not Started** before verification work, **Planned** for a specified upcoming review, **In Progress** for partial evidence, **Blocked** when a prerequisite prevents the remaining checks, **Failed** for an unmet acceptance test, **Passed** only for the accepted scope and **Not Applicable** when the item has no independent verification gate. |

Risk remains meaningful after a test passes. An owner review can be
blocked even while evidence gathering continues. Link the dependency
and record the missing evidence. Keep safety concerns and controls in
the issue and engineering record even when Safety classification is blank.

On 2026-12-24 the [board](https://github.com/users/Jaegermeiste/projects/1)
initially contained 62 issues and two merged pull requests. The review
covered all three fields for every item and native types for all issues.
The subsequent [#72](https://github.com/Jaegermeiste/mountweazle-firmware/issues/72)
is a child Bug of #67 and blocks both #67 and #68. M0 acceptance follows [#10](https://github.com/Jaegermeiste/mountweazle-firmware/issues/10#issuecomment-7710516860)
and excludes deferred physical qualification. #26 awaits durable results
from #27 and #28. #29 retains its accepted experimental scope.
M2 simulation evidence at [c6c2afe](https://github.com/Jaegermeiste/mountweazle-firmware/blob/c6c2afe/docs/mountweazle/engineering/M2_SIMULATION.md)
supports partial verification of #4 and #30 through #33. #66 remains
blocked on production identity. The upstream synchronization PR #1
had no separate test gate recorded. PR #50 had successful hosted checks.

## Maintaining the baseline and issues

1. Propose a requirement or ADR through a documented review. Record rationale, impact, proposed acceptance and affected IDs. Obtain owner approval and amend/version the authoritative documents through the repository change process. Never reuse an ID. Report substantive discrepancies before changing GitHub.
2. Update the stable work-package mapping and run the offline audit. Map new requirements to suitable implementation or design work and to independent verification. Reuse work packages when scope is shared. Preserve historical issue numbers and human-authored updates. Labels, issue titles and UI filters help navigation. Requirement IDs and the companion map carry traceability.
3. Maintain issue scope, disposition, relevant ADRs, documented prerequisites, acceptance tests and evidence needs. Link PRs to work issues and include the corresponding requirement/ADR IDs in the PR body. Use closing keywords only where a PR actually completes the issue's work. An implementation PR does not close a milestone verification issue automatically.
4. Attach evidence to the applicable verification issue and the repository evidence ledger. Include requirement/test IDs, source SHA, PR, tool and fixture versions, observed result, logs or sanitized artifact references, checksums when applicable, and explicit partial or failed results. Use the test plan for unit, integration, hardware, Windows interoperability, media-safety, fault-injection, recovery, legacy regression and artifact checks. GitHub is public for this fork, so keep private paths, credentials, unsanitized captures and device details out of issues and Project fields.
5. Review each milestone's exit criteria with the owner before closing it. Readiness requires passing documented acceptance, provenance, version alignment, artifact integrity, hardware evidence where authorized, and approved handling of any blockers. Follow ADR-021 and the release engineering procedure. Release publication requires separate authorization.
6. Keep future work in F1 and out of the V1 board. Reconcile baseline changes by comparing hashes and explicit references. Triage generated coverage gaps and stale mappings before running any live writes.

## Commands

From the repository root after installing the proposed files:

```sh
python3 docs/mountweazle/engineering/manage_traceability.py --repo . --dry-run
python3 docs/mountweazle/engineering/manage_traceability.py --repo . --online-audit
```

The default is offline validation. The companion JSON stores baseline fingerprints, planned and actual work associations, actual issue and milestone identifiers, and GitHub links where available. A null Project or an empty actual issue list is an unprovisioned state. After reviewing the plan, run the same command with `--apply` to provision missing objects, or `--apply --repo-only` to work without personal Projects permission. The CLI uses the existing GitHub credential. Keep secrets outside the repository. Live writes target only the configured fork, discover existing objects first, and never delete or close items, rewrite issue bodies, or change acceptance status.

## View setup

Use a milestone-grouped table for Development Roadmap while dates remain unset. Timeline placement requires approved dates. Engineering Board uses Status columns and V1 scope. Requirements Coverage displays requirement/ADR references and verification status. Safety and Risk includes data integrity, reviewed risk and safety labels. Verification and Validation displays verification and hardware work. Release Readiness includes V1 items with outstanding verification. Future Capabilities filters to Future. Bugs and Technical Debt uses existing bug and planned type labels.

If the authenticated API cannot persist grouping and sorting on the personal project, open each view's configuration. Group and sort Development Roadmap by Milestone ascending. Group Requirements Coverage and Release Readiness by Milestone, and Verification and Validation by Verification status. Group Safety and Risk by Safety classification. Set the Engineering Board and Bugs and Technical Debt board column field to Status. Save each view. Use the Project filters already configured by the script. Preserve any existing unrelated views.

Done means the work item is complete. Passed means the identified verification actually passed. Neither Project automation nor a parent-issue progress percentage determines requirement satisfaction.

Record intended GitHub mutations and observed outcomes using the [session checkpoint procedure](SESSION_RECOVERY.md). On resumption, reconcile stable identifiers and existing human edits before retrying.

## Continuous user guide review

Maintain the [public guide](https://github.com/Jaegermeiste/mountweazle-firmware/wiki)
alongside each change. The repository holds requirements, design and test
evidence. The wiki explains what a person can actually do. If code and
approved behavior disagree, flag it in the engineering issue, explain the
observed limitation and keep unverified instructions out of the guide.

| Milestone task | Reader's question |
|---|---|
| [M0 #59](https://github.com/Jaegermeiste/mountweazle-firmware/issues/59) | What can I do today and what should I leave alone? |
| [M1 #52](https://github.com/Jaegermeiste/mountweazle-firmware/issues/52) | Where are my settings and diagnostics? |
| [M2 #53](https://github.com/Jaegermeiste/mountweazle-firmware/issues/53) | How do I choose drives and understand startup? |
| [M3 #54](https://github.com/Jaegermeiste/mountweazle-firmware/issues/54) | How do I read and change disks safely? |
| [M4 #55](https://github.com/Jaegermeiste/mountweazle-firmware/issues/55) | What happens when I save, protect or format a disk? |
| [M5 #56](https://github.com/Jaegermeiste/mountweazle-firmware/issues/56) | How do I switch modes or cancel an operation? |
| [M6 #75](https://github.com/Jaegermeiste/mountweazle-firmware/issues/75) | What are the Alpha limitations and how do I return to a supported build? |
| [M7 #76](https://github.com/Jaegermeiste/mountweazle-firmware/issues/76) | How do I back up settings and recover from an upgrade problem? |
| [M8 #57](https://github.com/Jaegermeiste/mountweazle-firmware/issues/57) | How do I install, update and recover a supported version? |
| [F1 #58](https://github.com/Jaegermeiste/mountweazle-firmware/issues/58) | Which additional systems and formats actually work? |

1. For each new milestone, including future ones, find or create one
   documentation sub-issue under its parent with marker
   `<!-- mw-guide:M1 -->` (replace M1 with the milestone ID). Link the
   milestone, Project, release scope, verification issue and relevant IDs.
   Keep this work separate from normative requirement coverage.
2. During design identify the reader's goal and assumptions. At implementation
   compare actual defaults, error messages and tests with the engineering
   reference. Update affected pages with the change, or record why the
   reader's experience is unchanged. Distinguish deployed versions from
   development behavior. Never publish release instructions ahead of support.
3. Use short steps, familiar words and one worked example. For each setting
   show where to find it, default, units, allowed values, interactions,
   effect, activation, confirmation, undo and recovery. Put warnings before
   risky steps. Explain delays, invisible devices, unexpected prompts and
   safe stopping points. Use synthetic examples without private user data.
   Start with the reader’s question. Explain unfamiliar terms at first use
   and illustrate steps or decisions that are easier to see than describe.
   Keep safety and undo instructions visible. Use expandable details for
   optional technical material. Keep test history, coverage and gaps in
   engineering records. Link to the relevant engineering section for readers
   who want more depth. The guide must make sense without following the link.
4. Review the staged change and run the check below. Inspect wiki edits in
   the separate wiki checkout. Store guide originals in [the media library](../../../mountweazle/wiki/README.md)
   and preserve shared brand artwork and notices in the kit. The online check
   compares every published image and notice with its staged Git blob. Verify published links, sidebar navigation and graphics.
   Obtain authorization before publishing. Record the matched source revision,
   wiki revision, pages, walkthrough results or no-impact rationale and
   outstanding gaps on the milestone task.
5. At the milestone gate repeat the walkthrough from Home as a first-time
   reader against the candidate. Reconcile any outstanding drift and link
   the task to the exit review. A documentation check never qualifies hardware.

### Checking for drift

From the root run
`python3 -B docs/mountweazle/engineering/check_user_guide.py --online`.
It compares **staged and committed files** and the public wiki HEAD with
[the last reviewed inputs](wiki-review.json). Stage intended files first.
Untracked and unstaged changes are outside this check. Omit `--online` for
a partial local check. A network error leaves wiki verification pending.

The [workflow](../../../.github/workflows/guide-review.yml) checks both
push branches, PRs and the default branch daily. The same rules apply to
every author. Always review changes to supported behavior, configuration,
hardware, installation, user tools, release packaging, artwork and guidance.
An unchanged fingerprint cannot establish that a new dependency behaves
the same. If it changes what users see or do, update the relevant pages and
record the impact on the milestone task even if the check passes.

The [checker](check_user_guide.py) uses the Git index and excludes only
these internal inputs from routine guide review:

- Dependabot configuration, the host quality harness, core integration
  tests and designated Python test modules. The exact paths are in the
  checker. New locations default to review.
- Full 40-character action revisions and numeric version comments in
  recognized workflow steps. The action identity, inputs, permissions,
  triggers, commands and artifact paths still count.
- Versions and SHA-256 hashes on existing exact package pins in the four
  CI and emulator requirements files. Package identity, other dependency
  files and unrecognized formats still count.

These exceptions never waive [security and compatibility review](MANAGED_SECURITY.md).
Check provenance, immutable pins, release notes and relevant CI results.
A mixed PR still needs guide review for every remaining change. Run
`python3 -B docs/mountweazle/engineering/test_user_guide.py` when changing
these boundaries. Keep the daily wiki revision and media comparisons active.

For flagged changes, compare the PR diff and wiki history since the recorded revision.
After review, copy only the reported values into the corresponding
`reviewed` entries, update the review note and task link, stage the record
and rerun. The record excludes itself. Never refresh hashes automatically.
A wiki-only change needs a follow-up review commit in the main repository.
This check detects changed inputs, not incorrect prose.
