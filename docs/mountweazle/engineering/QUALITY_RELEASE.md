# Quality, resources and distribution

## CI gates
Pin stable Rust via rust-toolchain.toml and lock Cargo dependencies; pin ARM GCC/binutils, Python dependencies/build tools, CI action versions as appropriate. Separate stock and native build jobs. New code: compile warnings as errors (scope third-party exceptions), clang-format/rustfmt check, clang-tidy/cppcheck as suitable, Clippy, host unit/integration tests, ASan/UBSan for applicable host C, fuzz regression and bounded fuzz runs (nightly only for tooling), cargo-audit/deny or equivalent, license inventory, resource report, documentation link/schema checks. Do not claim tool is configured merely because installed. Hardware-in-loop manual/automated approval-controlled gates for USB/physical changes, with test logs and fixture hashes. No production nightly dependency unless justified.

### Managed security checks

Follow [managed analysis and dependency review](MANAGED_SECURITY.md) alongside CI. Match the candidate to the uploads, reconcile shipped and build-only inputs, and check private dispositions before release. Preserve the independent firmware validation gates.

### Documentation-only changes

The [scope workflow](../../../.github/workflows/ci-scope.yml) runs before
stock builds, host quality and ARM replay. Keep the workflow triggers and
required job names intact. GitHub [accepts a skipped job](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-jobs-with-conditions)
but can leave a [filtered workflow pending](https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks).
Guide review and managed CodeQL run independently.

* Compare the previous remote tip with the pushed revision, or the PR
  base with the exact tested merge. Only ordinary non-executable files
  in the [allowlist](../../../.github/ci/change_scope.py) qualify. These
  are README.md, Markdown under docs/mountweazle, the wiki review record
  and SVG originals under mountweazle/wiki/media. Check both sides of
  renames. A code change followed by documentation still runs all gates.
* Empty or uncertain comparisons, new branches, forced updates, tags,
  manual and scheduled runs retain their full applicable checks. A
  rejected M2 ancestry check stops linkage before the ARM matrix.
  Profiler branch pushes always build the exact-parent replay evidence.
* For a known docs-only push, run the command below on the pushed branch
  with both **full** SHAs. Record the previous remote tip before pushing.
  The checker waits only for the repository workflows and reports
  managed CodeQL separately. Do not wait for a pending or unreported
  scan or count it as passed. Investigate a reported failure. Apply the
  same no-wait rule to docs-only PRs while respecting branch protection.
  For mixed or uncertain changes use the full verification procedure.

```sh
python3 -B .github/ci/check_docs_push.py "$before" "$after"
```

Exercise the classifier and status handling offline with
`python3 -B -W error .github/ci/test_change_scope.py`. The tests use
temporary Git repositories and simulated workflow results. Confirm the
actual job decisions on the first hosted code and documentation pushes.
A skipped build produces no binary, coverage, timing or release evidence.

### Host quality checks

MW-ENG-02/03/04/06/07 and MW-TST-01, ADR-019. Run from the root with a fresh
scratch directory. Use the crate's pinned stable toolchain with Clippy,
rustfmt, the Thumb target and llvm-tools-preview. Linux also needs GCC,
Clang with compiler-rt, matching LLVM tools, clang-format, clang-tidy,
Cppcheck, ShellCheck, Python 3 and Valgrind with libc debug symbols.

```bash
set -euo pipefail
export MW_OUT="$(mktemp -d)"
bash .github/ci/python.sh "$MW_OUT/format-env" format
export MW_FORMAT_PYTHON="$MW_OUT/format-env/bin/python"
q=mountweazle/quality
shellcheck "$q"/*.sh
bash "$q/rust.sh" check
for mode in check sanitize coverage fuzz; do bash "$q/host.sh" "$mode"; done
bash "$q/rust.sh" coverage
```

The [host workflow](../../../.github/workflows/quality.yml) runs on pull
requests, pushes to master, mountweazle-dev and M2, manual dispatch and daily
at 04:17 UTC on the default branch once published there. The
[link workflow](../../../.github/workflows/m0-link.yml) also runs the ARM
matrix and emulator on those branches and profiler-dev. The existing Windows synthetic
volume exercise keeps its previous PR/manual triggers. Run both workflows
on the exact release candidate before sign-off. Require successful applicable
jobs and review their logs, retained inputs, coverage and resource deltas.
Branch protection is a separate repository setting.

| Gate | Coverage and limits |
|---|---|
| C check | Six Linux host fixtures, GCC and Clang with warnings fatal, GCC analyzer, Cppcheck, selected clang-tidy checks. Clang uses NDEBUG. Format new harnesses with clang-format. MSVC C11 /W4 /WX runs layout, bulk and upper ownership on Windows. |
| Rust check | Frozen debug and release tests, format, Clippy, warnings fatal, capture fixture and Thumb library. Windows runs core tests. Allow only the optional in-tree AT32 CRC dependency on the exact Thumb target. Check both source paths, MIT declarations and the complete optional graph. Review any changes before acceptance. Add locked audit tooling before admitting third-party crates. |
| Sanitizers | Clang ASan/UBSan instrument the host C side. Separate Rust ASan instruments core tests. MSan covers layout, bulk, upper and compact memory. The non-PIE absolute linker fixture and mixed Rust FFI require different instrumentation. |
| Coverage and stress | Retain LLVM line and region reports. C totals include fixtures. Rust totals exclude separate tests directories and include inline unit tests. Review uncovered safety paths and investigate regressions. Exercise corrupt and interrupted settings commits, PMA allocation and settings parsing with reproducible inputs. |
| Resources | Compare production and debug link sizes, SRAM reservations, guard failures and emulated image hashes. Investigate every unexpected delta before accepting a new baseline. |

The stable Rust check enforces the [naming rules](CODING_STANDARD.md#parameter-and-variable-names).
Clippy checks short identifiers in the core crate, including tests and
examples. The host script also checks formatted Rust declarations for
single-letter const names in the core, probes and quality harnesses.
Review C and standalone probe parameters manually.

### Nightly delivery

At resumption check the [controller review](CONTROLLER_SECURITY.md) and
compare the last eligible 04:17 UTC slot with actual scheduled events.
Check the workflow state and when its schedule reached the default branch.

```bash
repo=Jaegermeiste/mountweazle-firmware
gh api "repos/$repo" --jq .default_branch
gh api "repos/$repo/actions/workflows/quality.yml" --jq .state
gh run list --repo "$repo" --workflow quality.yml --event schedule --limit 5 \
  --json createdAt,headBranch,headSha,status,conclusion,url
```

[GitHub scheduling](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule)
uses the default branch and can be delayed or dropped. Before the first
eligible slot, record delivery as pending. If a run is missing after allowing
for delays, check Actions availability, workflow and fork permissions,
default-branch history and the schedule actor. Record missed runs and
escalate persistent gaps on the verification issue. Inspect failed steps
separately. For immediate coverage use an authorized manual dispatch on
the intended ref and verify its SHA. Only a schedule event proves delivery.

For delayed workflows, compare the run's creation time with each job's
creation, start and completion times. Check the exact SHA and any pending
approvals. When there are zero jobs, preserve the run ID and monitor it
before dispatching again. An extra dispatch may simply duplicate the work.
A job timeout cannot shorten the interval before GitHub creates that job.

```bash
gh api "repos/$repo/actions/runs/$run" --jq '[.head_sha,.event,.created_at,.status,.conclusion]'
gh api "repos/$repo/actions/runs/$run/jobs" --paginate --jq '.jobs[]|[.name,.created_at,.started_at,.completed_at,.conclusion]'
gh api "repos/$repo/actions/runs/$run/pending_deployments" --jq 'length'
```

### Extended checks

Run for memory, boundary, transport or persistence changes and before release.
The daily and manual host runs include these steps. Use the test-only nightly
with rust-src and Miri for the subshell. Kani needs network access for its
checksum-pinned Linux x86-64 bundle and matching temporary Rust toolchain.
Use the same scratch directory as above. Choose a nonzero 32-bit seed.

```bash
export MW_SEED=389 MW_RUNS=1000000
bash "$q/host.sh" memory
bash "$q/host.sh" valgrind
bash "$q/rust.sh" valgrind
bash "$q/host.sh" fuzz
(cd mountweazle/crates/core && MW_CASES=1000000 cargo test --frozen --release --test stress -- --nocapture)
(
  export RUSTUP_TOOLCHAIN=nightly-2026-12-09
  bash "$q/rust.sh" miri
  # Additional local Linux check with cached standard library sources and dependencies.
  (cd mountweazle/crates/core && RUSTFLAGS="-Zsanitizer=thread -Dwarnings" \
    cargo test --frozen -Zbuild-std --target x86_64-unknown-linux-gnu --test crash_log)
  bash "$q/rust.sh" asan
  bash "$q/rust.sh" fuzz
)
bash "$q/prove.sh"
```

- Keep checks active under NDEBUG. Use MW_CHECK only in host fixtures.
  Keep upstream flags separate. Scope exceptions to the exact diagnostic
  and code with rationale. The ARM ABI helpers deliberately call standard
  memory primitives and lack Annex K. Three call sites and the two libc
  comparison fixtures exclude only the corresponding clang-tidy advisory.
- Memcheck fails C leaks and invalid accesses. Rust also rejects definite
  and indirect losses. A possible loss must match one allocation in the
  empty libtest control and the standard thread initialization stack.
  Inspect the full logs, including reachable allocations.
- Miri covers core unit tests, phase ordering and first-fault capture.
  The Kani harness checks
  BOT framing, fields and transfer decoding for symbolic input lengths
  0–32. Inspect verifier warnings and unwinding assertions. Device behavior
  and arbitrary command sequences are outside the proof. Use ThreadSanitizer
  for concurrent first-fault writers. Transport callbacks still run in
  sequence in the host model. Verify IRQ and DMA timing separately on hardware.
- Keep fuzzing synthetic. Both fuzzers use libFuzzer and ASan. The Rust
  wrapper borrows input only for the callback and sits outside the safe core.
  On failure retain SHA, versions, seed, corpus, logs and failing input.
  Replay with the matching binary under MW_OUT (pma-fuzz or settings) and
  the input file as its sole argument. Minimize, add a deterministic regression,
  link the issue and rerun before closure. Never upload user data or secrets.

## Resource budgeting
M0 establish verified hardware flash capacity, SRAM and linker layout, stack and upstream u_buf size. Budget table must record capacity, reserved bootloader, app image incl Rust/linker overhead, persistent config/staging/journal/crash/wear spare, code/data/bss, stack high-water, DMA alignment/buffer, cache, queues, safety margin, CPU cycles/idle, max cooperative poll latency, host deadline, spin-up spacing, flash erase/program latency, wear projections. Set numerical budgets after measurement; enforce size/map thresholds in CI. Runtime allocation failures explicit, no silent essential feature removal. Optional compile-time modules for future codecs/reconstruction; one canonical V1. If app/update limits prevent core features, escalate with measured alternative layouts/recovery impact before changing bootloader. Do not assume MCU total capacity equals usable application.

Track USB packet memory separately from SRAM. For each hardware backend and USB personality, record table reservations, endpoint number/direction, packet sizes, bank count, alignment and RX rounding, required/available bytes, headroom, and overflow/reconfiguration checks. For FIFO backends use their own accounting. See the [M0 source-based budget](../EXTERNAL_UFI_REVIEW.md#m0-resource-budget-usb-packet-memory).

## Upstream and licensing

Follow [ADR-020](../DECISIONS.md) and [MW-DIST-01](../REQUIREMENTS.md#mw-dist-01--license). Maintain the fork relationship and buildable stock target, record the exact baseline and inherited changes, and run original V4.1 command regression after upstream synchronization. Use only authorized USB identifiers for public releases. The MountWeazle name is independent of Greaseweazle. Formal trademark, domain and registry clearance remains open.

The root [LICENSE](../../../LICENSE) applies to original MountWeazle contributions, credited to Jason George and MountWeazle contributors from 2026. Retain the MIT copyright and permission notice with copies or substantial portions of those contributions. The root [NOTICE](../../../NOTICE) explains the boundary. Preserve upstream [COPYING](../../../COPYING), [RELEASE_NOTES](../../../RELEASE_NOTES), source notices, and the [archived introductions](../upstream/PROVENANCE.md). In mixed files, track provenance of changes and retain inherited terms and notices.

| Material | License or notice | Distribution review |
|---|---|---|
| Inherited Greaseweazle firmware and upstream documentation | Public-domain dedication in COPYING. Source-specific notices also apply where present. | Preserve COPYING, source notices, upstream authorship and documented provenance. |
| Inherited DFU converter, `scripts/dfu-convert.py` | File header says GNU LGPL 3.0 and credits Antonio Galea and Keir Fraser. Added upstream in `5d1d1ee`. | Host-side build script. The header identifies GNU LGPL 3.0. Preserve it with the [LGPL v3](../upstream/licenses/LGPL-3.0.txt) and [incorporated GPL v3 text](../upstream/licenses/GPL-3.0.txt) in source distributions containing the script. No later-version permission is asserted here. Review source and other obligations for the distribution form. |
| MountWeazle contributors, [at32-crc](../../../mountweazle/crates/at32-crc/src/lib.rs) 0.0.0 | First-party MIT register adapter from `44fb32e`, covered by the root LICENSE. No external code or dependencies. | Linked by the `at32f403a` feature on `thumbv7em-none-eabi`. Keep register access outside the safe core. Check the [board build and rollback](../../../mountweazle/probes/journal-sram/PROFILE_REPORT.md#board-build-and-rollback) and final ELF symbols. |
| `crcmod` 1.7 | MIT per installed package metadata and bundled license. | Host-side UPD generation dependency. Preserve its own license and copyright if redistributed. |
| `intelhex` 2.3.0 | BSD 3-Clause terms in the installed license file, credited to Alexander Belchenko. | Host-side DFU generation dependency. Carry its notice, conditions and disclaimer if redistributed. |
| Python, GNU Make, Arm GNU GCC/binutils, SRecord and Info-ZIP | Separately installed build tools with their own package terms. | The current firmware ZIP recipe does not ship the tools or Python packages. Inventory their exact package terms and any linked runtime objects for the intended release. |

The release review must check the actual source and binary contents, including transitive, vendored and linked inputs. The stock link uses `-nostdlib`. Recheck runtime and dependency inclusion when the build changes. Confirm compatibility, attribution and any source obligations before redistributing third-party components.

## Version and release
Follow upstream firmware version, suffix `-mw.N`; prerelease `-dev`, `-alpha.N`, `-beta.N`, `-rc.N` as appropriate. For the validated firmware 1.8 baseline, `1.8-mw.1-rc.1` illustrates the naming scheme. Numeric wire/update version fields must remain compatible with official tools; extended product/version/commit metadata separate. Independent versions for config, drive/media profiles, telemetry/JSON, event binary, command protocol and flash layout; migration safe failure/export. Manifest: product, upstream version/SHA, project SHA, build variant/target, toolchains/lockfiles, schema versions, artifact hashes. Reproducible pinned clean build, SHA-256, optional signed manifest, no mandatory secure boot V1. Publish source, binaries, checksums, release notes, recovery/setup and compatibility matrix (supported/observed/untested/restricted). No unsupported OS/format claims. Verify authorized USB identifiers, licensing, recovery and all V1 gates before public stable release.

### SBOM and provenance roadmap

Track under MW-SEC-01, MW-DIST-01/02/03 and ADR-020 with
[release engineering](https://github.com/Jaegermeiste/mountweazle-firmware/issues/45)
and [independent M8 review](https://github.com/Jaegermeiste/mountweazle-firmware/issues/16).
This is a plan. No release SBOM or attestation is claimed.

1. **M1 inventory.** Start from the dependency inventory above, all Cargo
   manifests and applicable locks, hashed Python inputs, toolchain pins and CI action
   revisions. Record upstream and MountWeazle SHAs. Separate components
   compiled into each image, redistributed host files and build-only inputs.
   Reconcile vendored C and compiler runtime objects against maps and link
   logs. A package-manager list alone misses these inputs.
2. **M2–M7 changes.** For every dependency or packaging change record
   supplier, name, version or source revision, license and notice location,
   digest, identifiers where available, relationships and affected outputs.
   Review advisories, unexpected additions and removed components. Keep
   unresolved origin or licensing questions open. Repeat per variant.
3. **Before M8 publication.** Generate a machine-readable software bill of
   materials (SBOM) per distributable using a pinned SPDX JSON schema and
   validated generator. Include each image and archive digest, with a separate
   build-input inventory. Reconcile the unpacked archive, actual linked bytes,
   attribution, manifest, version and recovery documentation. Resolve the
   inherited release workflow's upstream naming and permissions before use.
4. **Candidate provenance.** Record canonical repository, immutable source
   and upstream revisions, builder and workflow identity, run URL, build
   commands, pinned inputs, variant, artifact names and SHA-256 subjects.
   Bind the SBOM digest to the same manifest. Keep private inputs out.
   Evaluate [SLSA build provenance](https://slsa.dev/spec/v1.2/tracks)
   without claiming a level. Signing stays optional under MW-DIST-03.
5. **Independent verification.** Rebuild from a clean export, compare
   hashes, validate SBOM schema and completeness and check provenance
   against the expected fork, revision and builder. Demonstrate detection
   of a changed digest, absent component and wrong revision using synthetic
   copies. Record differences and hold sign-off pending review. Archive the
   candidate, manifests, SBOM, provenance and reviewer evidence together.
   Record missing authentication explicitly. Require separate authorization
   for any actual publication.

### M0 binary package inspection

At development revision b01a27a, both [hosted CI archives](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49079370769) contained a matching COMMIT, README and inherited COPYING. Both omitted the root LICENSE and NOTICE referenced by README. CI substitutes COMMIT for RELEASE_NOTES when repacking the distribution. The common dist recipe now also copies LICENSE and NOTICE into the package root.

Offline verification for MW-DIST-01 / ADR-020 used an isolated export of b01a27a and the existing build venv. Run `make -j4 dist level=prod` and `make -j4 dist level=debug`, retaining the ZIP immediately after each invocation. Repeat with the updated Makefile. For each level, compare ZIP member names and uncompressed bytes. The only additions were LICENSE and NOTICE, both byte-identical to the project originals. All 12 prior files matched, including all nine HEX, DFU and UPD payloads. Recheck the final hosted package after publication of this recipe. Linked runtime attribution and source-distribution review remain separate release gates.

[Hosted push CI run 49079737760](https://github.com/Jaegermeiste/mountweazle-firmware/actions/runs/49079737760) passed for 421b933. Both downloaded ZIPs passed member CRC checks. Each held 14 files, including LICENSE, NOTICE, COPYING and README matching the committed bytes and a COMMIT identifying the tested SHA and variant. Comparing the uncompressed members against the preceding hosted run at b01a27a, each gained LICENSE and NOTICE, changed COMMIT and preserved all nine firmware payloads byte for byte. Production ZIP SHA-256 was `14143a5d73d020e31fbda3faa16ae133cb17084bcfb49f7afc3d57893967d5bd`; debug was `e229d8d543e7d6bb21e38fcfd90ccdb361422791c3cd311df54b1a1ccb3c49a4`. This completes hosted binary-package notice verification for these builds.

### Stock link inputs and source archive

M0 investigation #23, MW-DIST-01 / ADR-020, source SHA `421b933e280c9878b731ef5731c52563045790fe`. An isolated export built with Arm GCC 14.2.1 and GNU ld 2.45.50.20251209 produced 13 ELF files: production and debug bootloader and application for AT32F4, STM32F1 and STM32F7, plus debug STM32F1 blinky. Across these configurations, 32 distinct C/assembly translation units resolved to files in the pinned source archive. The partial links combined project object files. The final map LOAD entries identified only local objects and linker-generated stubs; no libc, libgcc, Rust archive or external startup object appeared. All 13 ELFs had empty undefined-symbol listings. The isolated mixed Rust experiment has a separate [linkage record](M0_EXECUTION.md). This local inventory does not measure a hosted runner's toolchain or decide the provenance of individual inline header definitions.

To reproduce, create a fresh export with `git archive 421b933 | tar -x -C "$build_dir"`, activate the project build venv and run `make -C "$build_dir" -j4 dist VERBOSE=1 LDFLAGS-y='-Wl,-Map=target.map,-t,-t'`. Retain the build log. For each target inspect the map LOAD lines alongside its partial-link commands and compilation inputs, and run `arm-none-eabi-nm -u` on the corresponding ELF. Recheck after compiler, link flag, dependency or firmware changes.

The pinned Git source archive contains 146 regular files, including the upstream host converter, the original notices, the project probes and the single-package Rust lockfile. Git showed no paths changed relative to e6396e9 under src, inc, scripts, attic or blinky_test. The converter itself is unchanged since its introduction in 5d1d1ee. Its header credits Antonio Galea and Keir Fraser. Preserve the source notice independently of the root MIT license. The firmware archives inspected above contain neither the converter nor its Python dependencies.

For the proposed source bundle, the accompanying LGPL v3 and GPL v3 texts were copied verbatim from the [FSF LGPL text](https://www.gnu.org/licenses/lgpl-3.0.txt) and [FSF GPL text](https://www.gnu.org/licenses/gpl-3.0.txt). Their respective SHA-256 digests are `e3a994d82e644b03a792a930f574002658412f62407f5fee083f2555c5f23118` and `3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986`. Keep the third-party documents under upstream/licenses. Before release, verify the source artifact actually published for that revision, including these texts, the preserved converter and the root notices. Additional modules, mixed-language release targets and bundled host tools require a fresh inventory.

### Published source archive check

At d00ba44ff7ac3a48bf5fcc8db9f20ea986e9b569 both GitHub-generated archives matched the local Git export for all 148 regular files by repository path, SHA-256 of uncompressed contents and executable flag. This includes COPYING, LICENSE, NOTICE, the unchanged DFU converter and both full GNU license texts. The downloaded [tar.gz](https://codeload.github.com/Jaegermeiste/mountweazle-firmware/tar.gz/d00ba44ff7ac3a48bf5fcc8db9f20ea986e9b569) and [ZIP](https://codeload.github.com/Jaegermeiste/mountweazle-firmware/zip/d00ba44ff7ac3a48bf5fcc8db9f20ea986e9b569) had SHA-256 values fff968eb3386f8f10f7cb545c76bef0905cbe9e21caaf595722aca86406359a1 and 25188b7800ee1c44e2a2fafe5377f2d233a969633a1ef4234a1f5626961954d0 respectively. These identify the retrieved containers; regenerated archives can use different compression.

Run `python3 docs/mountweazle/engineering/verify_source_archive.py REVISION ARCHIVE` from a checkout containing the commit. Use the archive URL for the full SHA. The checker reads regular file members without extracting to the filesystem, compares against Git's export rules and fails on unsupported non-directory member types. Negative ZIP fixtures with NOTICE missing, edited, made executable or accompanied by an extra file were all rejected. Repeat for each intended release revision.

### Reviewing Rust coverage changes

Use the stable coverage command above for each change. For extended checks,
run `RUSTUP_TOOLCHAIN=nightly-2026-12-09 bash mountweazle/quality/rust.sh branches`
with that toolchain's llvm-tools-preview installed. Keep the LLVM report
and annotated listing together. The branch option is for host tests only.
Inspect the failed artifact even if the overall percentage rose.

[coverage_gate.py](../../../mountweazle/quality/coverage_gate.py) checks the
32 measured core modules. The crate root declares modules only. A newly
executable root needs explicit review. Stable and nightly reject unreviewed
zero-count listing lines by module, number and text. A covered or relocated
exception also prompts review. Check the source diff, add a test where
possible, retire stale entries and tighten improved limits in the same
review. Never auto-refresh the list. Per-file LLVM missed-line ceilings
also cover discrepancies between the summary and merged source listing.
Nightly separately limits missed branch outcomes per file. Equal-count
swaps within a file can escape that branch check. Inspect the annotated
true/false outcomes at changes to reset, ownership, write and recovery paths.

The 2026-12-21 [M1 measurements](M1_IRQ_COVERAGE.md) included 22 missed
LLVM lines. The [shared command refactor](M1_COMMANDS.md#local-verification)
covers the rejected medium through the shared profile check and retires
the old SCSI exception. The incremental journal scan refactor reduced the
LLVM total to 18 missed lines. Six appear in the merged listing.
The additional summary counts are in device_recovery (1),
flash_service (2), journal_pools (1), persistence (2), settings (2) and
telemetry (4). Keep those counts open. A merged listing can combine
multiple functions and generic instances. It cannot establish execution
of each instance. The following are reasons for retaining the guards,
not proofs of unreachability.

| Core source and line | Review |
| --- | --- |
| bulk_io 280 | The IN completion path checks packet direction before dispatch. |
| composite 246 | Reset starts cancellation before the all-idle drain. Revisit if cancellation can race a producer. |
| diagnostic_fat 529 | Directory validation rejects duplicate names before the second matching lookup. |
| flash_service 270 | Acknowledgement rechecks the page just verified through the same immutable borrow. |
| foreground 85 | The serialized turn validates the ticket before retiring it. Revisit if IRQs can mutate the port mid-turn. |
| transport 203 | Expected endpoint and phase are checked before clearing a halt. |

Exercise public failure paths before adding private test scaffolding.
Keep production guards and the original coverage filters. Measure branch,
region and line results independently. None demonstrates bench safety.

## Mount stack gates

Run from the root with the pinned emulator Python and a fresh output
directory. The M0 linkage workflow runs these checks for the split M1 link.

```sh
probe=mountweazle/probes/journal-sram
export MW_STACK_REPORT="$(mktemp -d)"
python3 -B "$probe/test_stack_profile.py"
python3 -Bu "$probe/probe_window.py" --emulate
```

Retain all 18 JSON reports (nine scenarios per build, including the empty
and full journal runs). In the store profiles, check the separate journal
and settings instruction peaks. The [full-ring check](M1_FLASH_HEADROOM.md#full-ring-foreground-latency)
now limits one journal turn to 40,000 emulated Thumb instructions and
checks that both queues drain. The [settings replay](M1_FLASH_HEADROOM.md#settings-validation-and-readback)
allows 350,000 instructions for submission and 220,000 for other settings
turns. Check the combined `settings` peak and the separate non-submission
`settings_progress` peak. Inspect per-entry
peak bytes and compiled-symbol chains, including startup, transfer, monitor
and injected fault paths. Warn at 70% and fail at 80% inclusive. Out-of-range
SP fails immediately. A missing profile fails CI. Compare stack usage and
layout against the prior link before accepting a change. Do not increase
limits just to pass. The split probe covers thread execution. An unknown
IRQ peak is recorded as null. Real caller depth, interrupt nesting, guard
behavior under exhaustion and latency require separate qualification.
See [implementation limits](M1_SPLIT_USB.md#stack-and-memory-monitor).
