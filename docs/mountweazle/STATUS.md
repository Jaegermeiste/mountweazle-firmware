# Status and evidence ledger

Updated 2026-12-11. Requirements Baseline 1.0 was approved 2026-12-10. The project is at M0 and V1 stable remains pending. User-reported stock flux reads on GW A/B remain preliminary.

## M0 — Baseline and feasibility

The firmware 1.8 baseline is pinned at `e6396e9ca5fa8b58b8bfbb76805443cc215c339c`. Independent stock `prod-at32f4` and `debug-at32f4` builds passed with all five artifact formats and no compiler or linker warnings. See the [stock build record](engineering/M0_STOCK_BUILD.md). Requirements with partial evidence remain open.

Remaining gates from the [roadmap](ROADMAP.md) and [validation backlog](VALIDATION_BACKLOG.md):

- EXP-01 — Finish protocol, hardware, source and license inventories, including the official host tool command set.
- EXP-02 — Confirm V4.1 identity and memory, linker and update bounds, erase behavior, persistent-region constraints and the stock recovery procedure. Physical recovery and legacy timing checks await separate authorization.
- EXP-03 — Link a representative Rust static library into the upstream C build, run host tests and inspect ABI, linker map, stack, memory and timing impact.
- Establish resource budgets and the project CI skeleton. The stock ELF measurements are the starting point.

## External UFI reference

Jamie Craig's pinned implementation was inspected in a separate checkout. The [reference review](EXTERNAL_UFI_REVIEW.md) records source observations, author reports and independent host checks. The default PMA budget reproduces the reported 576-byte composite allocation. Hardware and host compatibility gates remain open.

## Licensing evidence

The repository has separate MIT terms for original MountWeazle contributions and preserved upstream terms and notices. The [engineering inventory](engineering/QUALITY_RELEASE.md#upstream-and-licensing) records the inherited LGPL-marked build script and installed Python dependency licenses. T-DIST-01 has partial evidence. Dependency compatibility and release contents remain under review.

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
