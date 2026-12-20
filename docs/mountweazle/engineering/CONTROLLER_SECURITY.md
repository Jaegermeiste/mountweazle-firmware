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
| [M6](https://github.com/Jaegermeiste/mountweazle-firmware/issues/16#issuecomment-7890119550) | All paths, residual findings, update recovery and release artifact integrity |

Reapply the review when deferred formats or platforms enter active scope.
Physical evidence always requires separate authorization.

## Evidence and disposition

Record revision, issue, requirement/test, input class, expected limits and
effects, fixture digest or seed, tool versions, actual observations, logs,
coverage limits and reviewer disposition. Distinguish host, emulator and
hardware observations. Keep unavailable paths open with a linked follow-up.
T-SEC-01 requires malformed-input fuzz evidence with no crashes, uncontrolled
movement or unauthorized writes. A clean build or a passing subset cannot
establish that result. Stop sign-off on an affected path after a failure,
track remediation and repeat the affected checks before reassessment.
