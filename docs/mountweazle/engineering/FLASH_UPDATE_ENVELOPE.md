# M0 stock update erase envelope

## Approved M1 growth envelope

**Owner decision, 2026-12-15.** For the marked AT32F403ACCT7, reserve
128 KiB for application growth and the upper 110 KiB for persistence.
This replaces the earlier 95-page planning allowance. The historical stock
measurements below remain valid. The stock 48 KiB linker and package limits
remain independently enforced. No firmware update or new bootloader is approved.

| Range (end exclusive) | Size | Purpose |
|---|---:|---|
| 0x08000000–0x08004000 | 16 KiB | Existing bootloader |
| 0x08004000–0x08024000 | 128 KiB | Application growth |
| 0x08024000–0x08024800 | 2 KiB | Footer and page erase guard |
| 0x08024800–0x08040000 | 110 KiB | 55 persistent pages |

The store base stays fixed for stock, conventional catalogue and extended
transfers. The 131,080-byte maximum transfer includes the footer and its
rounded erase ends exactly at the persistent boundary. Never select the
base from the received image. Reject previous geometry, unknown density and
incompatible layout metadata before writing. Preserve verified settings
backup and explicit loss confirmation for factory reset. Forced recovery,
physical density, migration, measured wear and timing remain open.

[Host limits](check_flash_envelope.py) · [Rust page plan](../../../mountweazle/crates/core/src/flash_layout.rs)
· [Update and recovery tests](test_update_layouts.py) · [M1 evidence](../STATUS.md#m1-growth-envelope-and-host-updater)

## Historical stock measurements

Issue #19, MW-REL-02 / T-REL-02, ADR-003. Local offline assessment at development revision 0b9b326, baseline e6396e9. The aim is to bound flash pages touched by the stock AT32 update entry points before selecting any persistent region. Scope is the F403A 2 KiB-page configuration. No flash region has been allocated.

## Reproduce

Use the existing repository virtual environment with crcmod and the two archives identified in the [stock build record](M0_STOCK_BUILD.md) and [M0 execution record](M0_EXECUTION.md). From the checkout root run:

```sh
.venv/bin/python docs/mountweazle/engineering/check_flash_envelope.py /path/to/mountweazle-e6396e9-m0-stock.zip /path/to/greaseweazle-firmware-1.6.zip
```

The checker requires the pinned archive SHA-256 values, checks container and entry CRCs and matches the footer hardware ID. The measured length includes the eight-byte footer. For the app, add the length to 0x08004000 and round the end up to a page. For bootloader replacement, the running app erases the entire 16 KiB reservation after receiving and checking the transfer. The normal app updater starts erasing earlier, during update preparation; a failed final CRC causes another erase of the application footprint. Verify input integrity before forwarding any entry. See [app updater](../../../src/fw_update.c), [bootloader replacement](../../../src/floppy.c) and [page selection](../../../src/mcu/at32f4/stm32.c).

| Archived payload | Measured transfer bytes | Calculated pages erased | Exclusive end |
|---|---:|---:|---|
| Recovery 1.6 app | 16,224 | 8 | 0x08008000 |
| Stock 1.8 production app | 16,116 | 8 | 0x08008000 |
| Stock 1.8 debug app | 17,732 | 9 | 0x08008800 |
| Recovery 1.6 bootloader | 9,512 | 8 | 0x08004000 |
| Stock 1.8 production bootloader | 9,496 | 8 | 0x08004000 |
| Stock 1.8 debug bootloader | 11,164 | 8 | 0x08004000 |

The recovery rows use archived 1.6 bytes with the inspected stock 1.8 erase rules. They describe target intervals under those rules. Factory DFU, debugger and full-chip erase require independent servicing policy and evidence.

## Host verification and decision

The command passed for both archives. The rounded-end calculation matched a page walk for all 12,288 nonempty longword-aligned raw app lengths through 49,152 bytes. Host cases covered exact fit, four bytes over, misalignment and empty transfer at three page-aligned boundaries. A 16,384-byte bootloader transfer fits the reservation; 16,392 bytes is rejected. These checks model a prospective host preflight. The stock device has no protected persistence boundary.

Two candidate policies for owner review:

- Reserve from 0x08010000. Limit a published raw application to 49,144 bytes so its footer fits. An unmodified packer can produce a larger valid image, so every supported update channel needs an enforceable guard.
- Preserve the stock 49,152-byte raw ceiling and leave the page at 0x08010000 available to the updater. The first page beyond its maximum packetized image is 0x08010800. This trades one 2 KiB page for stock package compatibility. Physical-end checks alone still allow a longer independently packaged image to erase beyond that boundary.

Prefer the second boundary for **planning normal packaged updates**, using the installed-part evidence below. Keep actual storage unassigned pending a decision on supported recovery channels, enforceable bounds and backup/restore or explicit loss policy. Neither candidate guarantees retention on mass erase. Wear, power-loss recovery and physical update qualification remain outstanding. Host tooling adds zero firmware bytes.

## Full-image recovery comparison

At d6053c3, the host checker also compared every addressed byte in the AT32F4 recovery HEX and stock production/debug HEX and DfuSe images with the corresponding UPD entry after removing its eight-byte transport footer. Rerun the command above with the repository venv (intelhex and crcmod). All five HEX images and four stock DFU images passed. The 1.6 archive supplies a combined AT32F4 HEX; no 1.6 DFU result was inferred. For DFU the comparison checks element addresses, lengths, data, target count, USB device suffix and file CRC.

| Combined image | Bootloader interval | Application interval (exclusive ends) |
|---|---|---|
| Archived v1.6 | 0x08000000–0x08002520 | 0x08004000–0x08007F58 |
| v1.8 production | 0x08000000–0x08002510 | 0x08004000–0x08007EEC |
| v1.8 debug | 0x08000000–0x08002B94 | 0x08004000–0x0800853C |

The combined files explicitly address bootloader bytes. The gap before the application has no payload. A programmer can still erase unaddressed pages, including persistent data, depending on device settings and servicing procedure. Verify preservation separately for each permitted programmer and erase mode before approving an on-device layout.

## Interrupted persistence feasibility (host only)

Run `python3 docs/mountweazle/engineering/test_persistence_cuts.py`. This M0 experiment uses two anonymous 2 KiB pages, one synthetic 26-byte record per page, an increasing generation, CRC32 over generation and payload, and a two-byte commit stamp written last. Recovery selects the highest valid generation. Before reusing the older page the current committed page must be outside the erase operation.

Two tests passed at development base d6053c3. For each page ordering, recovery retained the current record at all 1,025 halfword-prefix erase stops and the first 26 byte-prefix program stops; only the completed replacement displaced it. Flipping each of 208 individual bits in the replacement forced fallback. Erasing the newest page after commit rolled state back one generation. Erasing both copies left no recoverable state. Thus two copies alone cannot promise latest-generation retention during an updater overlap, and neither copy survives a full-chip erase. A separate export/restore path would need its own integrity and freshness evidence.

The 4 KiB fixture is a calculated feasibility cost, with zero bytes allocated in firmware. Prefix faults model selected interrupted operations; actual power-fail bit patterns, erase geometry, wear, generation rollover, format migration, multiple records and hardware readback remain unqualified. This experiment neither selects a production format nor assigns physical pages. Keep both copies outside every approved update erase interval before relying on them.

## Installed-density evidence review (2026-12-13)

At `fc76282`, the saved Windows stock info and USB descriptor records for the development board identified V4.1 and AT32F403A. The 224 KiB and 128 KiB values in the info record describe SRAM and the USB buffer respectively. The project capture directory contained no board photo or flash-size readout. Stock v1.6's `gw_info` structure ends with MCU clock, SRAM and USB buffer size. Repeating that query on the same firmware cannot supply the missing density. Stock MCU initialization reads flash size separately as a 16-bit KiB count at `0x1ffff7e0`. [Stock protocol](https://github.com/keirf/greaseweazle-firmware/blob/v1.6/inc/cdc_acm_protocol.h) · [MCU initialization](../../../src/mcu/at32f4/stm32.c)

The pinned design archive and AT32F403A datasheet matched their manifest digests. The U2 BOM entry combines an AT32F415 comment with order code C528437, previously traced to AT32F403ACGT7. This supports 1 MiB as a purchasing hypothesis. Table 1 of Artery DS 2.04 identifies three LQFP48 densities compatible with the captured family. Subtracting the proposed packaged-update boundary `0x08010800` from each nominal exclusive flash end gives the following conditional upper bounds. These figures precede any additional reservations, protection or recovery policy. [Board and BOM provenance](M0_RESOURCE_BUDGET.md) · [Manufacturer device summary](https://www.arterychip.com/download/DS/DS_AT32F403A_V2.04_EN.pdf#page=1)

| U2 marking | Nominal capacity | Exclusive end | Span above proposed guard |
|---|---:|---|---:|
| AT32F403ACCT7 | 256 KiB | 0x08040000 | 190 KiB |
| AT32F403ACET7 | 512 KiB | 0x08080000 | 446 KiB |
| AT32F403ACGT7 | 1024 KiB | 0x08100000 | 958 KiB |

**Installed development board.** The owner transcribed U2 as `AT32F403ACCT7`, with secondary lines `GAA8S-001` and `2546CT`. Table 1 identifies this part as **256 KiB**. Use the CCT7 row for this board. The secondary lines are retained as transcribed. Silicon revision and electronic density readback remain unverified. This resolves the board-specific capacity question for M0 planning.

**Options assessed before the owner decision below.** Keeping the stock raw application ceiling and reserving the 2 KiB guard leaves 95 pages (190 KiB) above the maximum approved packaged update. Reducing the ceiling by eight bytes permits 96 pages (192 KiB). These are calculated address spans before storage allocation. For either layout, validate the entire packaged transfer and rounded erase end on every supported normal update path. The stock bootloader alone permits erases beyond the proposed boundary.

Recommend the guard page for normal updates. For full-chip recovery, decide whether to require a verified export of recoverable settings before planned erase and validate them before restore, or to designate full erase as a separately confirmed factory reset with explicit local data loss. In either case recovery must establish safe ownership and must never replay interrupted operations. Define separate handling for logs and pending journal entries. Physical recovery and power-interruption tests require separate authorization. The owner reviews the policy and outstanding validation at the M0 exit gate. No persistent pages have been assigned.


## Approved layout and host acceptance

The owner selected the guard page, verified settings backup, and explicitly confirmed factory-reset fallback for the installed CCT7 board. This disposition supersedes the earlier candidate policies. MW-REL-02, MW-CFG-02 and ADR-003/012 apply. [Decision on issue #19](https://github.com/Jaegermeiste/mountweazle-firmware/issues/19#issuecomment-7679264142)

| Flash region (exclusive end) | Size | Use |
|---|---:|---|
| 0x08000000–0x08004000 | 16 KiB | Stock bootloader reservation |
| 0x08004000–0x08010000 | 48 KiB | Maximum raw application |
| 0x08010000–0x08010800 | 2 KiB | Erase allowance for the packaged footer; exclude persistent data |
| 0x08010800–0x08040000 | 190 KiB | 95 pages available for future persistent stores before other reservations |

For a normal approved stock package, check integrity, target, entry type, raw ceiling, full transfer length and rounded erase end before sending any bytes. The host checker applies this envelope to the pinned stock and recovery UPD entries. The unchanged stock updater cannot enforce this policy against independently supplied images. Combined HEX/DFU and programmer erase modes need separate treatment. Their addressed payload intervals alone cannot establish preservation.

For planned full erase, capture a consistent active settings/profile set off-device and verify the saved copy against the source generation before erase. Revalidate integrity, schema, compatibility and safety before activating the whole restored set. If backup verification fails, stop. A separate, explicit acknowledgment of local data loss permits factory reset to safe defaults. Treat logs as separate exports; discard pending operations and reacquire ownership after recovery. The host fixture uses one synthetic board, a fixed settings/profile tuple, a retained source digest and ordinary file readback. Actual persistence sizing, production backup format, durable external storage, migration and on-device activation remain to be qualified.

Host checks on development base `19e4895` passed with the repository Python environment:

- Run the two-archive command under **Reproduce**. All 12,288 aligned raw application lengths through 49,152 bytes matched the independent erase-page walk. The maximum packaged transfer is 49,160 bytes and ends its erase at 0x08010800. All six pinned AT32 UPD entries fit; five HEX and four DFU comparisons passed.
- Run `.venv/bin/python -B docs/mountweazle/engineering/test_recovery_policy.py -v`. Five tests passed, covering both sides of the guard transition, oversized and malformed lengths, backup readback, stale or incomplete snapshots, changed or incompatible restores, explicit loss confirmation and absence of command replay.
- Run `python3 docs/mountweazle/engineering/test_persistence_cuts.py`. Both interruption tests passed for the existing anonymous two-page fixture.

Firmware flash and static SRAM delta are zero. The table defines usable address bounds. Assign settings, journal and log pages only after measuring their simultaneous capacity, wear and recovery needs. Physical erase behavior and successful restoration on a real controller remain open under T-REL-02.
