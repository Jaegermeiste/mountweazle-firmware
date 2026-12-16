# Session checkpoints and recovery

This procedure applies to every MountWeazle engineering checkout and session (MW-ENG-07, MW-TST-01, ADR-019). Save source, documentation, calculations, research, scripts and test results as they become usable. Record durable engineering evidence in the status ledger or topic record. Log the path and outcome in the checkpoint. A chat transcript alone cannot recover a working tree.

## Start or resume

1. At the recovery step of the [execution procedure](../ENGINEERING_EXECUTION.md), run the following from the checkout root. Read both representations of the latest valid generation. The helper falls back to an older consistent pair if the latest is damaged.

   ```sh
   python3 docs/mountweazle/engineering/checkpoint.py show
   python3 docs/mountweazle/engineering/checkpoint.py show --json
   python3 docs/mountweazle/engineering/checkpoint.py check
   git status --short --branch --untracked-files=all
   git log -1 --format='%H %s'
   ```
2. Compare branch, HEAD, working files, staged changes, durable evidence and outstanding approvals. Verify saved artifact locations and checksums when relevant. For a fresh clone or missing state, reconstruct from the actual checkout, evidence ledger and operational issues. A path in a checkpoint cannot restore missing source or binaries.
3. Compare live fork refs, issue state, Project workflow and verification fields against the record. Run the [read-only tracking audit](PROJECT_TRACKING.md). Inspect issue comments, stable object keys, native relationships, workflow run or PR and resulting SHA as applicable. Record externally completed work and partially completed operations. If offline, mark remote outcomes unknown and continue independent local work.
4. Preserve unrelated changes, including staged and untracked work. Resume at the earliest incomplete dependency-ready action. Refresh the checkpoint immediately. Verified filesystem, Git and external state take precedence over an older snapshot. Current authority and approval scope still apply.

## Publish a generation

```sh
umask 077
mkdir -p docs/mountweazle/.session
helper=docs/mountweazle/engineering/checkpoint.py
draft=$(mktemp docs/mountweazle/.session/draft.XXXXXX)
python3 "$helper" draft --new-session > "$draft"
# Edit the draft. Use the generation you reconciled, or 0 for the first save.
python3 "$helper" save "$draft" --after 0
```

Use `--new-session` once when starting a distinct execution session. Omit it for subsequent drafts in that session. Replace 0 with the observed generation for subsequent saves. A stale writer must reread and reconcile. Fill every field with reviewed text or an empty list where appropriate. Use the active issue URL, or explicitly record that the task has no assigned issue. Record repository-relative created, changed and removed paths and their staged/untracked state. Include meaningful committed changes since the last snapshot. State the current objective, completed and in-progress work, tests and exit/results, evidence paths, assumptions, blockers, pending decisions and approvals, the next executable action and remaining dependency order. Include applicable requirement/ADR IDs, relevant tool versions and examined external references. Git supplies checkout name, branch and HEAD; the helper timestamps the snapshot in UTC.

For each work item, record separately what is **planned, started, implemented, built, tested, verified, approved, committed, pushed and released**. Use evidence appropriate to each stage. A successful command start or absent log after interruption leaves the outcome unknown.

Publish at session start and end (including incomplete work), before and after substantial tasks and GitHub mutations, after meaningful implementation increments, research findings, architectural findings and build/verification cycles. Save before long operations, user decisions or approval requests and before anticipated compaction or limits when detectable. During extended work aim for a checkpoint every 10–15 minutes. Preserve artifacts between checkpoints even when no interruption warning is available.

Before an external operation record intent, fork, target, stable key, expected pre-state and desired result. Afterward record the observed identifier, URL, SHA or outcome. On interruption, discover the object and compare actual state first. Reuse matching objects. Retry only missing authorized steps, preserve human edits and stop on ambiguous matches. A checkpoint grants no permission to commit, push, release, flash or perform destructive actions.

## Storage and confidentiality

Track this procedure, the helper, AGENTS.md and durable sanitized engineering findings in Git. Ignore the per-checkout `docs/mountweazle/.session/` directory. Each numbered directory contains CHECKPOINT.json and SESSION_STATE.md. The helper locks publication, writes and flushes both files in a private temporary directory, then renames the directory atomically and flushes its parent. An incomplete temporary directory is invisible to recovery. Published generations are immutable; retain at least the last two valid pairs. No automatic pruning occurs.

Keep build outputs, large or private logs, physical captures and third-party checkouts in their appropriate local evidence, output and cache directories. Reference them by sanitized location and digest. A checkpoint is local to this checkout; when moving machines, deliberately transfer needed private state and work through an authorized channel. Do not stage session snapshots or drafts.

Enter only sanitized facts. Never paste environment dumps, credential-bearing remotes, private keys, cookies, headers, tokens, serials or sensitive variables. The helper reads explicit input and minimal Git identifiers; its common credential-pattern check is a backstop. Review free text and file names before writing even a draft. Use ordinary credential helpers for live reads.

## Schema and reconciliation

Schema 2 adds a local random session identifier, resource findings and pending decisions, plus a Git-derived digest and count of status entries and the cached upstream SHA/ahead/behind relation. Review the tracked, staged, removed and untracked paths in the draft and list local-only commits where relevant. The digest covers status codes and filenames; a second content edit to an already modified file may leave it unchanged. Inspect the actual diffs and verify evidence hashes. An absent upstream or unreachable remote leaves publication state unknown. The checkout name is a local identifier; confirm fork owner/repository separately using sanitized identifiers in the external field.

The helper accepts original unversioned generations and drafts. Its next save publishes schema 2 and retains earlier generations. It validates record shape and the paired summary, skips damaged or incompatible generations with a diagnostic and checks stale writer generations under the lock. If a newer schema is present, inspect it with its matching tool before saving. Run `check` to compare the selected generation with actual local Git state. A mismatch (including legacy records lacking new fields), changed branch/HEAD, stale status or all-invalid history calls for reconciliation and a new generation. Preserve existing work; do not reset, clean or switch branches as a recovery shortcut. Inspect build exits and artifact integrity, and query actual issue comments, PRs, workflow results and fork refs before retrying uncertain operations. Never replay a physical operation from a checkpoint.
