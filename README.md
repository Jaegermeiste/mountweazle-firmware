![MountWeazle](mountweazle/brand/MountWeazle-Horizontal-Color.svg)

# MountWeazle

**Native floppy disk access. Modern firmware. Legacy preservation.**

MountWeazle is an independent, open-source firmware extension of Greaseweazle, designed to bring physical floppy disk drives into modern operating systems as native, removable storage devices while preserving Greaseweazle's powerful raw-flux capabilities.

Its primary objective is to restore the conventional floppy disk experience on modern Windows systems, including native A: and B: drive access where supported, without requiring proprietary drivers, host-side emulation, filesystem shims, or mandatory companion applications.

## Why MountWeazle?

Many inexpensive USB floppy adapters sold on Amazon are built for a single 3½-inch drive. If a disk won't read, you often get little more than an error message. Was the drive spinning at the right speed? Did the head have time to settle? Most adapters give you few clues and little control over those settings.

Building on Greaseweazle lets us aim for two drives on one ribbon cable in any combination of compatible 3½-inch and 5¼-inch mechanisms. That includes two-in-one drives such as the TEAC FD-505 and Epson SD-800. We want you to be able to check what each drive is doing and adjust its timing independently, without giving up the simplicity of opening a disk in File Explorer.

Our goal is to make using floppies on a modern PC feel as seamless as it did when the motherboard and BIOS supported them directly.

## Project Status

**In development — M2: Drive simulation and controller testing**

[Start here if you have a Greaseweazle](https://github.com/Jaegermeiste/mountweazle-firmware/wiki) · [Browse the brand kit](mountweazle/brand/MountWeazle-Brand-Kit-Preview.svg)

MountWeazle is currently under active development. The upstream Greaseweazle firmware 1.8 baseline has passed stock AT32F4 build and artifact validation.

Windows has mounted simulated floppy disks through MountWeazle on a Greaseweazle controller. Physical drive support is still in development. The drive combinations above are design goals, and the firmware is not ready for production use.

## Planned firmware modes

- **Mount mode** is the planned default at power-on. Windows handles files and folders through its built-in storage drivers.
- **Flux mode** gives Greaseweazle tools exclusive drive access for raw flux capture and playback. The host must safely release the affected volumes before switching.

Neither mode is qualified for use on physical disks yet.

## Project Objectives

- **Native operating system integration:** Present physical floppy disk drives through standard USB storage protocols, leveraging existing operating system drivers.
- **Traditional floppy disk access:** Target conventional drive-letter assignments, removable-media behavior, and native read, write, and format operations.
- **Full Greaseweazle compatibility:** Preserve upstream raw-flux functionality in explicitly selected Flux mode.
- **Data integrity and preservation:** Protect aging magnetic media through physical write-through, configurable readback verification, bounded error recovery, and preservation policies.
- **Hardware extensibility:** Support multiple physical drive mechanisms through configurable hardware and media profiles.
- **Comprehensive diagnostics:** Provide controller, mechanism, and media health monitoring, structured persistent logging, and performance telemetry.
- **Driverless maintenance:** Enable configuration, diagnostics, and essential maintenance using standard operating system tools.
- **Long-term maintainability:** Establish a modular, testable firmware architecture designed for future hardware, media format, and operating system support.

## Planned Features

| Feature | Target |
|---|---|
| Native Windows 11 floppy storage | V1 |
| A: and B: drive presentation | V1, subject to validation |
| Greaseweazle V4.1 hardware support | V1 |
| Two independently managed physical drives | V1 |
| IBM PC-compatible floppy formats | V1 |
| Automatic media detection and change handling | V1 |
| Native disk formatting | V1 |
| Verified physical write-through | V1 |
| Configurable caching and recovery | V1 |
| Greaseweazle command compatibility in Flux mode | V1 |
| BIOS-style power-on self-test | V1 |
| Serialized motor startup | V1 |
| Software write protection and preservation mode | V1 |
| Driverless diagnostic and configuration volume | V1 |
| Persistent health and event telemetry | V1 |
| Live maintenance operations | V1 |
| Additional recording formats and codecs | Future |
| Foreign filesystem translation | Future |
| Advanced archival recovery | Future |
| Formal Linux and macOS qualification | Future |
| Additional Greaseweazle hardware platforms | Future |

## Architecture

MountWeazle plans a hybrid C and Rust firmware architecture.

The design retains established upstream C implementations for microcontroller initialization, hardware interfaces, timers, DMA, interrupts, and raw-flux operations wherever practical.

New higher-level functionality is planned primarily in Rust, using a narrowly defined and audited C interoperability boundary.

The architecture separates:

- USB transport and host-facing storage protocols
- Logical block mapping and caching
- Drive and media management
- Recording formats and codecs
- Mount and Flux modes
- Data integrity and physical safety enforcement
- Configuration and maintenance
- Diagnostics, health monitoring, and event logging

Hardware-independent components are intended to support host-native automated testing where practical.

## Design Principles

MountWeazle prioritizes:

1. Physical media safety and data integrity.
2. Backward compatibility with Greaseweazle.
3. Standards-based, driverless operating system integration.
4. Explicit ownership and predictable operating modes.
5. Transparent diagnostics and fault containment.
6. Bounded resource consumption.
7. Extensible architecture and maintainable source code.
8. Reproducible builds and evidence-based validation.

## Hardware Compatibility

**MountWeazle requires Greaseweazle V4.1.** MountWeazle has not been designed for or validated on any older hardware revision. Qualification on V4.1 is in progress.

See [Hardware setup](https://github.com/Jaegermeiste/mountweazle-firmware/wiki/Hardware-setup) for board identification, external power and ribbon cable connections to conventional Shugart-compatible drives.

Specific hardware and media compatibility claims will be documented as they are experimentally verified.

## Development

The project uses a requirements-driven engineering approach, with explicit architectural decisions, traceable acceptance criteria, automated testing, and milestone-based qualification.

- [Getting started](docs/mountweazle/START_HERE.md)
- [Requirements](docs/mountweazle/REQUIREMENTS.md)
- [System architecture](docs/mountweazle/ARCHITECTURE.md)
- [Architecture decisions](docs/mountweazle/DECISIONS.md)
- [Development roadmap](docs/mountweazle/ROADMAP.md)
- [Development environment setup](docs/mountweazle/DEV_SETUP.md)
- [Validation backlog](docs/mountweazle/VALIDATION_BACKLOG.md)
- [Requirements traceability](docs/mountweazle/TRACEABILITY.csv)
- [Contributor and development instructions](AGENTS.md)

## Versioning

MountWeazle follows upstream Greaseweazle firmware versioning with an additional MountWeazle-specific revision suffix.

- `1.8-mw.1-dev` — Development build
- `1.8-mw.1-alpha.1` — Alpha release
- `1.8-mw.1-beta.1` — Beta release
- `1.8-mw.1-rc.1` — Release candidate
- `1.8-mw.1` — Stable release

## Upstream Project

MountWeazle builds upon the excellent work of Keir Fraser and the Greaseweazle community.

- [Greaseweazle firmware](https://github.com/keirf/greaseweazle-firmware)
- [Greaseweazle host tools](https://github.com/keirf/greaseweazle)
- [Greaseweazle documentation](https://github.com/keirf/greaseweazle/wiki)
- [Archived upstream introductions](docs/mountweazle/upstream/PROVENANCE.md)

MountWeazle is an independent project and is not affiliated with, endorsed by, or an official distribution of Greaseweazle.

### Independent UFI reference

Thanks to Jamie Craig for his independent [Greaseweazle UFI mass-storage firmware](https://github.com/jamesacraig/greaseweazle-firmware/tree/d77345fa6dbb95dde63146b23731c4d3b7a96436) and for documenting USB packet-memory, transport and media-handling behavior. MountWeazle uses this work as an engineering reference. See the [pinned review](docs/mountweazle/EXTERNAL_UFI_REVIEW.md).

## License

Original MountWeazle contributions are distributed under the [MIT License](LICENSE).

Inherited Greaseweazle source code remains subject to its original licensing terms, preserved in [COPYING](COPYING) and in applicable source-file notices. Additional third-party components retain their respective licenses.

See [NOTICE](NOTICE) for attribution and licensing information.
