# Implementation roadmap and gates

Milestones are dependency-ordered; requirements mapped to primary milestone in TRACEABILITY.csv, cross-cutting tests repeat later. See [status](STATUS.md) for current evidence and outstanding gates. Do not flash or destructive test without explicit owner approval. Deliver incremental working builds, not a monolithic code dump.

| Milestone | Work and exit gate |
|---|---|
| M0 — Baseline and feasibility | Verify repo/setup, pin upstream SHA and stock prod/debug builds; inventory protocol/hardware, recovery and linker/update limits; Rust staticlib parser/state/checksum link and host test, inspect ABI/map/stack/budgets; CI skeleton and evidence. Gate: clean stock build and validated mixed build path; flash constraints documented, no physical write. |
| M1 — Transport and early observability | Minimal safe BOT/CDC; **diagnostic LUN, log, atomic config and fallback first**, then synthetic floppy identity experiments with generated sparse sectors, multiple LUNs and direct Windows 11 observations. Reference drive comparison is optional. Journal and diagnostic corruption test. Gate: Windows identity evidence, diagnostics visible/usable, no need for real media. If class binding fails, investigate and escalate. |
| M2 — Controller/drive management | C ABI PHY jobs, scheduler, ownership, profiles, controller and serialized mechanism POST, motor timers, bounded homing, telemetry and fault containment; simulate first, owner-approved read-only signals/hardware. Gate: independent drives, no inrush overlap, safe failure. |
| M3 — Native reads | Auto media detection, PC codecs, LBA mapping, clean cache and optional provenance, passive FS metadata, UA/media generation, performance and recovery. Gate: both mechanisms in Mount mode for reads + insert/remove on Win11, fixtures/CRC and stale-cache tests. |
| M4 — Physical writes and formatting | Safety gate, write-through, verification/retries, neighbor and partial accounting, compatible track formats and WP. Gate: approved disposable-media writes/format plus fault/CRC/partial cases; actual Windows format path. |
| M5 — Live maintenance and legacy | Robust committed file-based commands without reconnect; cancellation/confirmation, safe host release, config live reload, Flux mode command regression, Mount mode on cold start. Prototype live command feasibility earlier in M1 to avoid late blocker. Gate: inbox live commands, no replay, full upstream coverage subject to documented safety restrictions. |
| M6 — V1 Alpha | Integrate the M5 feature set in a reproducible private candidate. Check recovery, resource margins, representative workloads and the beginner guide. Record whether profiling justifies PGO. Gate: review failures, document limitations and agree on a Beta candidate. PGO adoption is optional. |
| M7 — V1 Beta | Exercise the Alpha candidate with realistic Windows workflows. Check upgrade, rollback, guide accuracy, regression results and outstanding defects. Gate: review evidence for a release candidate and carry explicit limitations into M8. |
| M8 — Stable release | Cross-cutting fault/security/performance, Windows matrix, resource gates, recovery, license/USB ID review, reproducible releases and docs; publish only with approval. Gate: every V1 requirement backed by evidence or owner-approved baseline revision, no hidden omissions. |
| F1 — Future | Non-PC codec modules, read-only foreign translation, archival statistical reconstruction, offline FS repair, Linux/macOS formal support, companion utility/event bridge, more GW variants. Separate roadmap/acceptance. |

The original stable milestone moved from M6 to M8 when Alpha and Beta
were added. The same release requirements, tests and production identity
gate apply. Prerelease rehearsals do not grant permission to publish,
flash firmware or operate on media. Keep the test PID private.

### Profiling before Alpha

Collect repeatable workload counts and stack peaks as features arrive.
Keep tracing optional and compare runs with tracing on and off. At Alpha,
evaluate optimizations on separate training and validation workloads.
Retain only measured improvements that meet the real memory, recovery
and timing limits. Beta repeats the checks on the selected build.

| When | Smallest useful addition | Reason |
|---|---|---|
| M1–M2 | Keep workload and revision identifiers with existing stack and instruction artifacts. Record the last operation and PC on a failed replay. Check the same run without tracing. | [Flash replay](engineering/M1_FLASH_HEADROOM.md) showed that broad memory hooks can alter the result. |
| M3–M5 | Add representative codec, cache, recovery and mixed USB workloads as their implementations land. Record bounded event history for specific failures. | [USB timing](engineering/M1_SPLIT_USB.md#integrated-timing-and-host-command-observations) covers internal service. Host and wire latency need separate traces. |
| M6 Alpha | Evaluate sampled execution paths first. Try instrumented PGO only if the profile and expected benefit justify it. Keep training data and the uninstrumented baseline reproducible. | Extra emulator memory can hold counters. It cannot validate device fit, interrupt nesting or peripheral timing. |
| M7 Beta | Compare the selected build against the same baseline on held-out workloads, with separate authorized hardware checks where needed. | Watch for regressions in recovery and infrequent paths as well as normal throughput. |

Keep new comparisons informational during development. Existing resource,
stack and timing limits still apply.

### Resource priorities

M0 tracks USB packet memory separately from general SRAM. Establish a per-variant endpoint allocation budget and document overflow, reset and recovery checks before the M1 transport experiments. See the [external reference assessment](EXTERNAL_UFI_REVIEW.md#m0-resource-budget-usb-packet-memory).

Priority under resource pressure: hardware safety/data integrity immutable; Mount and Flux modes, diagnostics/live maintenance, config and health required; scale performance/cache within approved envelope; optional extensions defer. Canonical V1 cannot silently lose accepted features. Investigate feasibility early (native class binding, app size, live driverless commands) to reduce risk. If a blocker cannot be solved within hardware constraints, present evidence/options for owner decision.
