# GitHub project-management and traceability procedure

GitHub tracks execution. Requirements Baseline 1.0, its approved ADRs, and any subsequently ratified changes govern scope and acceptance. See [requirements](../REQUIREMENTS.md), [decisions](../DECISIONS.md), [architecture](../ARCHITECTURE.md), [roadmap](../ROADMAP.md), [test plan](../TEST_PLAN.md), and [status](../STATUS.md).

## Proposed operating model

- Use milestone parent issues for M0–M6 and F1. Their sub-issues cover independently actionable work packages and a separate exit-gate review. The package manifest holds stable keys, requirement links, ADRs and prerequisites. Some requirements span milestone gates. In particular, MW-SYS-01 remains assigned to M3, with writes and format covered later and full Windows acceptance revisited in M6. MW-SYS-03 remains V1 in M2 while later OS qualification stays in F1. These cross-references leave the normative milestones intact.
- Track V1 and Future separately. M0–M6 are sequenced by documented exit criteria, and F1 remains a separate future backlog without release dates. Research permitted early by the roadmap can be recorded against its planned work without treating research as milestone acceptance. GitHub dependency links express work order and never transfer acceptance status.
- Preserve repository labels. Use `type:` for work types, `area:` for subsystem, and `scope:` for release or ownership. Keep safety, hardware-validation, data integrity, security and risk labels distinct. Use the risk and safety labels and fields only after an engineering review. Existing bug and documentation labels remain usable.
- Reuse GitHub's Milestone, Assignees, Labels, Repository, and Status fields. Status tracks work and runs from Backlog through Ready, In Progress, In Review, Verification and Done. Verification status tracks evidence independently. Use Target release, Requirement references, ADR references, Verification method, Hardware validation, Risk classification and Safety classification. Leave effort, priority, risk, dates and assignees unset unless established. The CSV priority column classifies release scope.
- Keep issues and milestones open when evidence covers only part of acceptance. Record the scope of any Passed verification in the issue. For example, the stock-build record at `e6396e9` and the [isolated mixed-link result](M0_EXECUTION.md) cover distinct parts of M0. Review the [current evidence ledger](../STATUS.md) for remaining gates.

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
