# Controller Security Assurance

[MW-SEC-01](../REQUIREMENTS.md#mw-sec-01--threat-model) assigns T-SEC-01
to M1. Keep implementation evidence in [#24](https://github.com/Jaegermeiste/mountweazle-firmware/issues/24#issuecomment-7890109773)
and independent acceptance in [#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11).
Apply [ADR-018 and ADR-019](../DECISIONS.md). The local host can request
documented operations. Every input still needs validation. Confirmation
guards against mistakes and provides no authentication. The controller
transports file bytes without executing them or deciding whether a host
may open them. See [media isolation and EXP-23](MEDIA_TRUST.md).

## On each change

The implementer records affected inputs and effects in the issue or PR.
The reviewer checks the contract against the diff and the observed failure
state. For unrelated changes record why the boundary is unchanged.

| Input | Check before accepting data | Observe on failure |
|---|---|---|
| USB | Command size, direction, phase, LUN, remaining transfer and reset generation | Defined transport recovery, no stale completion or early success |
| Media | Drive owner, media generation, measured capacity and write gates | No stale cache use, no new write authority from metadata |
| Configuration | Authorized diagnostic path, schema, ranges and complete snapshot | Last valid state remains available, no partial apply |
| Flux | Timing units, sample count, decoder progress and output capacity | Bounded stop and explicit error without invented sectors |
| Journal | Record boundaries, version, integrity and commit state | Ignore incomplete records and report recovery state |
| Maintenance | Command allowlist, current mode, release and applicable confirmation | Reject unauthorized transitions and preserve interlocks |

- Check lengths, offsets, counts and unit conversions before narrowing,
  indexing or starting DMA. Bound memory, time, retries and queue depth.
  Document C/Rust buffer lifetime, alignment and exclusive access.
- Separate parsing from actuation. Recheck authority at the point of effect.
  Handle cancellation and delayed callbacks. Report partial effects accurately.
- Use host fixtures for valid, limit, invalid and interrupted operations.
  Assert both the returned status and the state of modeled movement, writes,
  settings and ownership. Keep a regression for each corrected failure.
  Follow [host and extended checks](QUALITY_RELEASE.md#host-quality-checks).
  Keep synthetic test material separate from private user data.

## Recurring review

Use the [CodeQL and Dependabot procedure](MANAGED_SECURITY.md) for each gate below. Check both advisory and malware status, verify uploaded language coverage and preserve private review records.

At each engineering resumption check the last eligible nightly result and
open security follow-ups. Review dependency changes when introduced and
triage available Dependabot alerts at least weekly during active development.
Record applicable versions, disposition, fix and retest, or why a check was
unavailable. Keep sensitive details in a restricted channel. Review CI
permissions, pinned dependencies and artifact provenance when tooling changes.

At each gate, the reviewer compares changed paths with the table, checks
the exact candidate revision and links outstanding work. Later reviews
extend coverage as modules arrive. They do not move the M1 requirement.

| Gate | Review focus |
|---|---|
| [M1](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11#issuecomment-7890131082) | Transport, synthetic LUN separation, atomic settings, journal recovery and cancellation |
| [M2](https://github.com/Jaegermeiste/mountweazle-firmware/issues/12#issuecomment-7890114516) | Profile limits, serialized motion, interlocks and separate MW-SEC-02 privacy checks |
| [M3](https://github.com/Jaegermeiste/mountweazle-firmware/issues/13#issuecomment-7890115293) | Flux, codecs, generation, passive metadata and cache provenance |
| [M4](https://github.com/Jaegermeiste/mountweazle-firmware/issues/14#issuecomment-7890117298) | Write and format interruption, protection, partial effects and verification |
| [M5](https://github.com/Jaegermeiste/mountweazle-firmware/issues/15#issuecomment-7890118558) | Release, ownership transfer, maintenance and legacy safety |
| [M8](https://github.com/Jaegermeiste/mountweazle-firmware/issues/16#issuecomment-7890119550) | All paths, residual findings, update recovery and release artifact integrity |

Reapply the review when deferred formats or platforms enter active scope.
Physical evidence always requires separate authorization.

## Preventive review and private reports

Use the [SSDF procedure and Level 1 assessment](SECURITY_BASELINE.md).
For each changed boundary and during the weekly review, consult published
advisories, upstream notices and [CWE](https://cwe.mitre.org/) categories.
Read [security-lessons.csv](security-lessons.csv) before design review.
Group by mechanism and affected boundary. Record the applicable key or
reason for exclusion in the PR and identify the reviewer at the gate.

Maintain one row per stable lesson key. Use an ISO date, public source URL,
reviewer-selected CWE, relation, boundary, existing requirement, acceptance
test and issue number, observable defensive property, revision, fixture or
design reference, disposition and remaining action. Keep history in Git.
A CWE is a design category here, not necessarily the publisher's mapping.
Use these relations and dispositions consistently.

- **analogy** transfers a prevention rule across products without claiming
  the affected component is present. **direct** requires component, version,
  build configuration and affected use evidence in a reviewed record.
  Keep uncertain matches private until resolved. Record only public facts.
- **planned** identifies future work. **partial** cites relevant evidence
  with limits. **covered** needs a linked result at the stated revision
  demonstrating the property. **inapplicable** needs a reason and a trigger
  for reconsideration. A fixture name alone cannot establish coverage.
- At each milestone review stale evidence, new boundaries and deferred rows.
  Link regression results and re-open changed assumptions. Distinguish
  prevention evidence from T-SEC-01 acceptance. Never auto-close requirements.

Follow the [private reporting policy](../../../SECURITY.md). The maintainer
checks notifications and private intake during active reviews, acknowledges
reports privately, assigns a handler, prioritizes possible media damage and
records affected versions, mitigations, verification and disclosure decisions
in restricted records. Coordinate external communication with authorization.
Record consent for credit. After coordinated disclosure, retain only sanitized
public lessons and approved references here. Exclude report contents from
public issues, routine checkpoints, CI logs and fixtures. Close privately
with rationale after review, including for duplicates and out-of-scope cases.

## Evidence and disposition

Record revision, issue, requirement/test, input class, expected limits and
effects, fixture digest or seed, tool versions, actual observations, logs,
coverage limits and reviewer disposition. Distinguish host, emulator and
hardware observations. Keep unavailable paths open with a linked follow-up.
T-SEC-01 requires malformed-input fuzz evidence with no crashes, uncontrolled
movement or unauthorized writes. A clean build or a passing subset cannot
establish that result. Stop sign-off on an affected path after a failure,
track remediation and repeat the affected checks before reassessment.

After register changes run
`python3 -B -m unittest discover -s docs/mountweazle/engineering -p test_security_lessons.py`
from the repository root. Use a repository-relative fixture or evidence
document and a mapped issue. Verify source applicability, referenced
revision and claimed outcomes by review in addition to the offline checks.
