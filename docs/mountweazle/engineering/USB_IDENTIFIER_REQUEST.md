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
