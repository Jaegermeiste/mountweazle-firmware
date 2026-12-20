# Controller security framework and Level 1 assessment

## Engineering policy

Use [NIST SP 800-218 SSDF 1.1](https://csrc.nist.gov/pubs/sp/800/218/final)
as the primary engineering framework under MW-SEC-01, ADR-018 and ADR-019.
Review [revision status](https://csrc.nist.gov/projects/ssdf/publications)
at milestone entry. Keep draft guidance separate until reviewed. Requirements,
ADRs and T-SEC-01 retain their original authority. This is an internal
assessment with no certification or full conformance claim.

| SSDF practices | Responsible role and recurring evidence |
|---|---|
| PO.1–PO.5 · Prepare | Maintainer assigns review responsibility, documents boundaries, tools, protected environments and verification criteria in the issue before work. Review access at onboarding and milestone entry. |
| PS.1–PS.3 · Protect | Maintainer checks least privilege, change history and CI permissions. Release reviewer verifies artifact integrity and preserves the source, build records and [release evidence](QUALITY_RELEASE.md#sbom-and-provenance-roadmap). |
| PW.1, PW.2, PW.4–PW.9 · Produce | Implementer documents allowed effects, reviews reused inputs and dependencies, uses hardened builds and bounded defaults. Reviewer checks the [controller contracts](CONTROLLER_SECURITY.md), diff, host tests and remaining physical gaps. |
| RV.1–RV.3 · Respond | Maintainer reviews advisories weekly during active development and handles incoming reports privately. Reviewer records applicability, remedy, retest and reusable lessons before closure. |

## OpenSSF Level 1

Snapshot 2026-12-20, [OpenSSF OSPS Baseline 2026-08-28](https://baseline.openssf.org/versions/2026-08-28.html).
All 24 Level 1 controls are listed. Assessment covers the public
[development tree](https://github.com/Jaegermeiste/mountweazle-firmware/tree/9c7657bbfe043bf852681b53c31e1d737fe27204)
and live fork settings after enabling private reporting. Primary branch
master was at db90ab4. Local changes count only after publication and review.
Observed means scoped evidence exists. Partial indicates missing coverage.
Unknown requires confirmation. Gap indicates an unmet control. Deferred
requires reassessment when its condition applies.

| Control | State | Evidence and next check |
|---|---|---|
| OSPS-AC-01.01 | Unknown | Maintainer must confirm MFA enforcement for everyone with sensitive access. Do not record personal credentials or recovery data. |
| OSPS-AC-02.01 | Unknown | Confirm invitation permissions and least privilege before granting contributor access. |
| OSPS-AC-03.01 | Gap | GitHub reports master unprotected. Seek owner approval for mandatory PRs without direct pushes and review authorized bypasses. |
| OSPS-AC-03.02 | Unknown | Verify primary branch deletion confirmation using policy evidence. Do not attempt deletion. |
| OSPS-BR-01.01 | Partial | Review workflow metadata consumers including the release tag and derived version. Retain validation evidence for each consumer. |
| OSPS-BR-01.03 | Partial | Default token read-only, PR approval by Actions disabled. Check trust boundaries, credentials and runner isolation for all PR paths before claiming coverage. |
| OSPS-BR-03.01 | Observed | Public repository and project links in README, README.md and NOTICE use HTTPS. Recheck additions and redirects. |
| OSPS-BR-03.02 | Deferred | No MountWeazle distribution yet. Verify authenticated transport for every published download. |
| OSPS-BR-07.01 | Partial | GitHub secret scanning and push protection enabled. Review scope, exceptions and handling of sensitive fixtures. |
| OSPS-DO-01.01 | Deferred | No published release. Verify user guides for each supported function at release. |
| OSPS-DO-02.01 | Deferred | Add a public ordinary defect guide before release and separate private reports. |
| OSPS-GV-02.01 | Observed | Public Issues enabled. Use for proposals and usage questions. |
| OSPS-GV-03.01 | Partial | README.md links contributor instructions in AGENTS.md. Confirm newcomer proposal, submission and review steps are publicly documented. |
| OSPS-LE-02.01 | Partial | MIT, inherited dedication and individual notices inventoried. Reconcile every exception with qualifying licenses. |
| OSPS-LE-02.02 | Deferred | Verify licenses of actual distributed assets before release. |
| OSPS-LE-03.01 | Observed | Root LICENSE and COPYING retained with NOTICE and file notices. |
| OSPS-LE-03.02 | Deferred | Inspect notices and license copies in each final distribution. |
| OSPS-QA-01.01 | Observed | Public fork has a stable repository URL. |
| OSPS-QA-01.02 | Observed | Public Git history records commits, authors and dates. Recheck visibility and retention at gates. |
| OSPS-QA-02.01 | Partial | Cargo manifests and locks, .github/ci inputs and emulator pins exist. Reconcile direct Python and optional tooling dependencies. |
| OSPS-QA-04.01 | Deferred | Single MountWeazle repository today. Inventory additional project codebases when introduced. Upstream and reference forks remain external. |
| OSPS-QA-05.01 | Observed | Tracked tree MIME inventory found no generated executables. Repeat on candidate. |
| OSPS-QA-05.02 | Observed | Inventory of 263 tracked files showed text and JSON, no opaque binary artifacts. Review future fixtures. |
| OSPS-VM-02.01 | Partial | Private reporting enabled and read back. Publish [SECURITY.md](../../../SECURITY.md) on the default branch, then verify discoverability and maintainer notification settings. |

Reproduce with GitHub REST repository metadata, branch protection summaries,
Actions workflow permissions, private reporting state, releases and tags.
Inspect README links, dependency lists and workflow files at the recorded SHA.
On a clean checkout run `git ls-files -z | xargs -0 file -b --mime-type | sort | uniq -c`.
Retain only sanitized observations. Reassess changed controls at each gate,
record the date, revision, reviewer and outstanding actions on
[M1 review](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11)
or its successor. Request authorization before changing access or branch rules.
