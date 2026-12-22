# Native USB identifier application draft

Owner review, 2026-12-14. The native USB personality is unassigned. This draft covers one firmware identity on existing Greaseweazle V4.1 boards. It makes no request for the stock firmware, bootloader, individual interfaces or logical units. MW-USB-05, T-USB-05 and EXP-17 apply. [Issue 25](https://github.com/Jaegermeiste/mountweazle-firmware/issues/25)

## Proposed registry entries

`org/MountWeazle/index.md`

```markdown
---
layout: org
title: MountWeazle
site: https://github.com/Jaegermeiste/mountweazle-firmware
---
MountWeazle develops independent open-source firmware for native access to floppy disk drives and preservation of legacy flux workflows.
```

`1209/4D57/index.md` (candidate only)

```markdown
---
layout: pid
title: Native Floppy Controller
owner: MountWeazle
license: MIT (MountWeazle contributions), Unlicense (inherited Greaseweazle firmware)
site: https://github.com/Jaegermeiste/mountweazle-firmware
source: https://github.com/Jaegermeiste/mountweazle-firmware/tree/mountweazle-dev
---
The Native Floppy Controller is the planned USB storage personality of MountWeazle firmware for the existing AT32F403A-based Greaseweazle V4.1 board. The firmware is in early development. The native configuration is being tested in software with mass storage and a separate CDC diagnostic interface.
```

## Proposed pull request text

**Request 1209:4D57 for the MountWeazle Native Floppy Controller**

MountWeazle requests one PID for use across installations of its native firmware personality. A consistent identity lets systems discover the same interface set across installations and lets us qualify Windows inbox driver binding. Individual installers requesting different PIDs would fragment those results. The original Greaseweazle device has its own registration and a different USB interface contract.

This is a firmware-only project for an existing board. Keir Fraser and the Greaseweazle community created the upstream firmware and hardware. Original MountWeazle contributions use MIT terms. Upstream firmware and third-party notices remain under their respective terms, as documented in the source repository. [Source notices](https://github.com/Jaegermeiste/mountweazle-firmware/blob/mountweazle-dev/NOTICE) · [Upstream hardware design files](https://github.com/keirf/greaseweazle/wiki/Design-Files)

## Submission and verification

The fork is public. The registry identifies Keir Fraser as the holder of 1209:4D69. The proposed 4D57 (ASCII MW) is outside the reserved ranges. On December 14 the registry API returned 404 for the proposed PID and organization paths. Open PR text search for 4D57 returned zero matches. Availability can change and the search cannot exclude a competing unpublished or differently described request. Recheck the registry tree and pending PR file paths immediately before submission. [Application instructions](https://pid.codes/howto/) · [Registry ranges](https://pid.codes/1209/) · [Upstream allocation](https://pid.codes/1209/4D69/)

Owner review covers the public holder, product title, requested number and permission to submit. Publish the relevant native source with approval before citing it to the allocator. On acceptance, record the merged registry commit, grant scope and collision check on issue 25 before setting a device descriptor. Windows tests, hardware authorization and release qualification remain separate gates.

## Private test exception, 2026-12-21

The owner authorized [1209:0001](https://pid.codes/1209/0001/) for isolated
in-house SRAM tests only. **Shared, nonunique identifier. Do not distribute
or ship devices or firmware using it.** The production Mount identity stays
unassigned pending [request 1457](https://github.com/pidcodes/pidcodes.github.com/pull/1457).
Stock Flux and bootloader identities remain unchanged.

The separate bench build requires an explicit `MW_PRIVATE_SRAM=1209:0001`
for that invocation, an ignored session output path and private-only Rust
and C compilation gates. Never export this variable globally. The root
Makefile rejects it even when inherited from the environment. No private
image, live launcher or USB identity enters the upstream build graph.
Do not copy a fixture into a release tree, update container or debugger
volume. Use the approved SWD handoff and an externally powered isolated
board. Never enable a second power source.

The product string is `MountWeazle PRIVATE SRAM TEST`. Require no existing
test device before attachment. Verify one composite parent, its test
product, the 24-hex controller digest format, both child relationships and
inbox drivers before opening the matched CDC port. Never select a port or
storage device by PID alone. Controller and diagnostic VPD use separate
approved digest domains. No raw MCU identifiers or host paths in published
captures. Only a no-medium diagnostic LUN is present. Drive A and B are
absent. Retain their separate role digests for later tests.

Repeat attachment, driver binding, serial and LUN identity observations
with the authorized production pair. Include registry authorization and
collision review for MW-USB-05/T-USB-05. Neither private PID observations
nor a COM port number establish production identity stability.
