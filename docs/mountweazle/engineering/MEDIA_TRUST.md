# Untrusted floppy data and controller isolation

Design review at `c65047f` · 2026-12-20 · Proposed validation EXP-23.
This records an open question under [MW-SEC-01](../REQUIREMENTS.md#mw-sec-01--threat-model)
and T-SEC-01. It changes no requirement or [decision](../DECISIONS.md).
The M1 security work remains open. Native physical reads are M3 scope.

## Can a disk run code on the controller?

There is no intended path from floppy contents to instruction execution.
A boot sector and a file containing machine instructions are both data to
the controller. The host may interpret those bytes independently. A
software fault that corrupts control state is a different concern. Neither
passing tests nor recognizing a filesystem establishes that this is impossible.

| Path | Controller responsibility | Trust boundary |
|---|---|---|
| Inherited legacy reads | In [floppy.c](../../../src/floppy.c), floppy_read_prep sets up capture, rdata_encode_flux represents timing observations and the read path sends USB data. | The controller handles timing data even when the host decodes all sectors. Legacy compatibility and safety still apply. |
| Planned native reads | Decode tracks, select sectors, map logical blocks and track media changes. V1 permits passive BPB/FAT12 inspection. | Filesystem ownership stays with the host. Treat declared geometry as an observation to compare with measured geometry. |
| Synthetic diagnostic volume | The separate diagnostic LUN has its own settings and maintenance protocol. | A physical file with a matching name or matching bytes has no authority to submit a command, import settings or request an update. |

See [architecture](../ARCHITECTURE.md), [media policy](../MEDIA_STORAGE.md),
MW-MED-01–04, MW-FS-01/02, MW-DIAG-02/03 and ADR-001/010/018.
Host-side execution, boot policy, malware scanning and filesystem driver
safety are separate concerns. A read-only disk still supplies untrusted
input. For future work with suspect media, prefer isolated acquisition
without automatic mounting or booting, then examine a copy in a disposable
guest. A guest cannot protect the controller that acquired the data.

## Recommended boundary before M3 integration

Keep the decoder host-testable in safe Rust. Pass bounded, immutable
observations, a validated profile and limited scratch space. Return typed
results with provenance. Keep hardware handles, DMA setup, write authority,
flash/update entry and maintenance dispatch in their existing owners.
Enforce limits on storage, iterations, retries and elapsed time. The caller
checks drive identity and media generation again before using the result.
A media parse failure may produce an error or bounded telemetry. It should
never authorize motion, a write, privileged configuration or a mode change.
Keep safe raw access for an unknown filesystem under ADR-010.

Evaluate memory protection separately. The pinned [Artery firmware library
v2.2.3](https://github.com/ArteryTek/AT32F403A_407_Firmware_Library/blob/ff2e35beda7d96421754dc7c990cc53cd9e50fc9/libraries/cmsis/cm4/device_support/at32f403a_407.h#L171)
includes AT32F403ACCT7 in its part selection and defines `__MPU_PRESENT` as 1.
[Arm DUI 0553B](https://documentation-service.arm.com/static/5f2ac76d60a93e65927bbdc5)
§2.2 describes execute-never (XN). The local bsp.zip and arm.pdf hashes
matched the [reference manifest](reference-manifest.json). This is source
evidence only. No installed part or active MPU policy was tested.

Review linker layout and executable regions before integrating media
buffers. Evaluate XN for flux, sector, USB and scratch data, with only
trusted code eligible for execution. Preserve the dedicated [journal SRAM
execution window](M1_DIAGNOSTIC_INTEGRATION.md). Blanket SRAM XN would
conflict with that design. Independently check DMA destinations, ownership
and callback lifetimes. XN alone does not isolate privileged code, prevent
data corruption or validate DMA. Before choosing an unprivileged decoder,
measure region availability, alignment, stack use, scheduling cost and
legacy throughput. Escalate changes to the approved architecture for review.
Hardware verification of protection and safe fault handling needs separate
authorization.

## Proposed validation and evidence

Use the existing [quality workflow](QUALITY_RELEASE.md#host-quality-checks).
[libFuzzer](https://llvm.org/docs/LibFuzzer.html) generates inputs using
coverage feedback. [Memcheck](https://valgrind.org/docs/manual/mc-manual.html)
and sanitizers check executions. Current PMA and settings fuzz results
cover those harnesses only. No physical-media decoder result is claimed.

| When and where | Proposed evidence |
|---|---|
| M1 · [#24](https://github.com/Jaegermeiste/mountweazle-firmware/issues/24), [#11](https://github.com/Jaegermeiste/mountweazle-firmware/issues/11) | Use synthetic LUNs to check that ordinary block data remains separate from authorized diagnostic submissions across reset and cancellation. Observe settings, write gates and maintenance state. |
| M3 · [#35](https://github.com/Jaegermeiste/mountweazle-firmware/issues/35), [#34](https://github.com/Jaegermeiste/mountweazle-firmware/issues/34) | Extend host-only coverage to timing conversion, FM/MFM decode, geometry selection and generation changes as those modules land. Compare accepted results with independent fixtures. Check bounded completion, stale-result rejection and no unauthorized hardware effects. |
| M3 · [#37](https://github.com/Jaegermeiste/mountweazle-firmware/issues/37), [#13](https://github.com/Jaegermeiste/mountweazle-firmware/issues/13) | Check passive metadata interpretation against observed capacity, including unknown and inconsistent metadata. Confirm read-only observation, unchanged block bytes, privacy defaults and separate control state. |
| M4–M5 · write and legacy regression | Confirm that metadata cannot grant write permission or bypass ownership, preservation or physical protection. Repeat isolation and timing checks for legacy mode. |

Use synthetic or cleared fixtures. Record revision, tool versions, fixture
digest, seed, bounds, coverage, expected and observed side effects, runtime
and peak storage. Preserve minimized synthetic regressions. Do not publish
private disk data. Report unavailable checks explicitly and retain physical
verification as a separate gate. See the [test plan](../TEST_PLAN.md).
