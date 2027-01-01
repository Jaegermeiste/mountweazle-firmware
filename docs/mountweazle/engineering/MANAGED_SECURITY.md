# Managed security checks

Apply this procedure under MW-SEC-01, MW-ENG-04, MW-TST-01, ADR-018 and
ADR-019. Follow [controller assurance](CONTROLLER_SECURITY.md) and the
[private reporting policy](../../../SECURITY.md). The implementation
index is [#24](https://github.com/Jaegermeiste/mountweazle-firmware/issues/24#issuecomment-7891511842).
Keep security dispositions separate from CI completion and T-SEC-01.

For [documentation-only changes](QUALITY_RELEASE.md#documentation-only-changes),
take one snapshot of managed analysis status when the applicable repository
checks finish. Do not poll for CodeQL, request a rerun to fill pending
uploads or delay unrelated work. Report unavailable or in-progress results
as outstanding. Surface known failures immediately. Managed scans remain
enabled, and required merge checks and release evidence still apply.

## At startup and before sign-off

1. Verify fork, branch and exact revision. From the repository root run
   the read-only [metadata check](check_managed_security.py) with the
   existing authenticated GitHub CLI. It reads the remote branch tip,
   managed configuration and up to 100 recent CodeQL analyses on that ref.
   Use the SHA of the intended candidate. A pending job, mismatch, warning,
   missing upload or unavailable API leaves the evidence open.

   ```sh
   python3 -B docs/mountweazle/engineering/check_managed_security.py master --sha "$(git rev-parse master)"
   python3 -B docs/mountweazle/engineering/check_managed_security.py mountweazle-dev --sha "$(git rev-parse mountweazle-dev)"
   ```

2. Review [CodeQL results](https://github.com/Jaegermeiste/mountweazle-firmware/security/code-scanning)
   privately. On PRs verify the head and tested revision in Checks, including
   each analysis job and the separate result check where present. Inspect
   annotations and outstanding baseline dispositions. A successful upload
   can contain alerts. The metadata check neither reads nor resolves alerts.
3. At each dependency change, weekly during active development and at
   milestone entry and exit, review [Dependabot](https://github.com/Jaegermeiste/mountweazle-firmware/security/dependabot)
   for **both** ordinary advisories and malicious packages. Verify both
   settings in Advanced Security. Check the dependency graph against lockfiles,
   hashed Python inputs, vendored C, actions and external build tools.
   Compare proposed additions before executing them. Default-branch
   monitoring alone cannot establish coverage of a development commit.
4. In restricted records retain the alert reference, affected revision or
   resolved version, applicability, owner, disposition, remediation revision,
   regression evidence and recheck. Keep finding details, locations, logs
   and private identifiers out of public issues, PR descriptions, ordinary
   checkpoints and the wiki. Record only sanitized process evidence and
   unresolved review gates publicly. Transfer public prevention lessons
   through the [lessons register](security-lessons.csv) after review.

## Dependabot inventory review

The [weekly configuration](../../../.github/dependabot.yml) targets
`mountweazle-dev` for Actions, pip and Cargo version proposals. GitHub reads
it from the default branch. Verify [fork enablement](https://docs.github.com/en/code-security/how-tos/secure-your-supply-chain/secure-your-dependencies/configure-version-updates#enabling-version-updates-on-forks)
in Advanced Security and inspect the first update logs for each directory.
Review security alerts and security updates separately. Preserve immutable
action pins and Python hashes. Check changed digests against the publisher,
run both isolated bootstrap paths for Python changes and assess user impact
on every PR. Follow the [guide review boundaries](PROJECT_TRACKING.md#checking-for-drift).
A version-only change can pass the guide check while security, compatibility
and release review remain open. Apply the same checks to bots and people.

Keep the staged bootstrap inputs in `requirements-*.txt` files. After
default-branch integration compare every name and version against the
export below. Treat missing or stale entries as open until rechecked.

```sh
grep -h '==' .github/ci/requirements-*.txt mountweazle/probes/journal-sram/requirements-*.txt | cut -d' ' -f1 | sort
gh api repos/Jaegermeiste/mountweazle-firmware/dependency-graph/sbom --jq '.sbom.packages[].externalRefs[]?.referenceLocator | select(startswith("pkg:pypi/")) | sub("^pkg:pypi/"; "") | sub("@"; "==")' | sort
```

Check Cargo locks separately for registry and Git dependencies. Review
system packages (including the offline updater's Greaseweazle library),
downloaded compilers, action revisions and inherited C independently.
Keep the tag build read-only. Only the isolated publishing job receives
contents write access and it must consume the matching run's archive.
Never create a release tag to test this procedure.

## Disposition

- **Suspected malware** takes priority regardless of severity. Pause affected
  builds, cache reuse and distribution. Do not install or execute the package
  to confirm the report. Privately verify ecosystem, origin, name, version,
  digest and actual use. Escalate possible prior execution to the maintainer
  for exposure and credential review. Require an approved clean replacement
  or removal, isolated clean rebuild, fresh inventory and renewed checks.
- **Critical or High** findings hold affected changes and release sign-off
  pending private assessment and verified correction or justified disposition.
  Treat missing severity as unassessed. Use security severity even when
  the annotation is a warning. **Medium** needs documented review before
  merge. Track **Low** with a responsible reviewer and follow-up.
- Distinguish inherited from introduced findings without waiving either.
  Never auto-dismiss or bulk suppress. Require owner approval and a
  documented rationale for dismissal or risk acceptance. Recheck fixes
  on the exact SHA and retain failed or unavailable evidence.
- At each [milestone review](CONTROLLER_SECURITY.md#recurring-review)
  reconcile the relevant inputs, coverage gaps and private follow-ups.
  At M8 additionally check [release provenance](QUALITY_RELEASE.md#sbom-and-provenance-roadmap).
  No scan grants permission to run hardware or release firmware.

## Scope and enforcement decision

[Default setup](https://docs.github.com/en/code-security/concepts/code-scanning/setup-types)
covers eligible pushes to the default and protected branches and same-repository
PRs targeting them. External fork PRs require separate coverage review.
Weekly scheduling starts after eligible post-enablement activity. Check
actual delivery. Keep GitHub-managed configuration separate from the
ordinary host workflows. Avoid duplicate CodeQL uploads.

Expected categories are Actions, C/C++, Python and Rust. Confirm actual
file inclusion before claiming coverage. The default no-build analysis
cannot qualify target-specific preprocessor variants, Thumb assembly,
linker layout, C/Rust interactions, interrupts, DMA or physical timing.
Keep compiler, emulator, host and hardware evidence separate. Shell,
PowerShell and Makefiles lack a dedicated language analysis in this setup.

[Dependabot malware alerts](https://docs.github.com/en/code-security/concepts/supply-chain-security/malware-alerts)
depend on supported ecosystems and recognized dependencies. Treat inputs
missing from the graph as a review gap. Preserve SHA pins and manually
review action provenance. An empty ordinary advisory queue proves nothing
about the separate malware queue or notification delivery.

**Decision for this baseline:** retain existing branch checks and apply the
review procedure now. Revisit a master-only [code scanning ruleset](https://docs.github.com/en/code-security/concepts/code-scanning/merge-protection)
after observing all four uploads on a development push, checking a
representative PR and reviewing existing high-priority dispositions.
Recommend requiring CodeQL at High or higher, including Critical. Confirm
missing-result behavior and owner approval before enabling. A generic
successful job cannot enforce that threshold. Diff scope, Dependabot PR
exceptions and existing default-branch alerts still require independent
review. Keep direct development pushes available under existing protections.

## Rust extraction coverage

On each candidate inspect the managed Rust job log for the scanned count,
extraction warnings and the totals with and without errors. Compare against
`git ls-files '*.rs' | wc -l` on that revision. An upload with no alerts
can still have incomplete macro expansion. Investigate missing modules
and any extraction errors before claiming complete file coverage.

[Standalone Cargo targets](../../../mountweazle/Cargo.toml) describe the
probe and quality crate roots to the extractor. Keep the normal Rust, C
planner and Kani drivers for execution. The manifest adds only the local
core dependency. The stable quality check type-checks the examples and
tests including the planner bridge. The Kani harness still requires its
own driver. Keep new standalone Rust sources reachable from Cargo targets.

To reproduce extraction in a clean checkout with the hosted CodeQL CLI
version, choose a fresh database path outside the source tree and run
`codeql database create "$database" --language=rust --source-root=.`.
Check the diagnostics as well as the source inventory in the database
archive. Keep databases and logs private. Local extraction alone gives
no hosted query or alert disposition evidence.

On dev baseline e90f7e9, CodeQL 2.27.7 reported nine files without a
manifest and two failed assertion expansions in one host test. The test
now uses a sibling Rust module with its original core test target retained.
Local re-extraction included all 68 Rust files without warnings. The core
coverage gate still measures the same 27 modules. The separate crash probe
report measured 101/102 lines and 23/24 branches. No target code changed.
