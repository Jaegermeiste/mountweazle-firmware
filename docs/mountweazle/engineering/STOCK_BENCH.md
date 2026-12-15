# Stock V4.1 bench and offline recovery preflight

2026-12-15 · development base `998ad3e` · MW-ENG-06, MW-REL-02, MW-USB-02/03 · issues #25, #29, #45. Scope is a live identification, offline host simulation and layout review. Drives were attached. The only live device command was stock application `gw info`. No drive selection, media I/O, reset request, bootloader switch, option-byte access or flash operation was performed by the operator.

## Stock identification

Ubuntu Host Tools 1.23+dfsg (test/pre-release banner) reached one matching stock 1209:4D69 device over WSL2 USB forwarding using dialout access. The report matched the earlier Windows capture.

| Field | Live report |
|---|---|
| Controller | Greaseweazle V4.1 |
| Processor | AT32F403A, 216 MHz |
| Application | 1.6 |
| SRAM / stream buffer | 224 KiB / 128 KiB |
| USB | Full speed, 12 Mbit/s |

The owner-reported AT32F403ACCT7 marking supports 256 KiB nominal flash. The query does not measure flash density, identify the bootloader version, test every RAM location or authenticate the running image. Serial and port identifiers are omitted. For repeat measurements, positively match the sole device and product again, use an explicit current device path, and capture the diagnostic stream. The stock identity is separate from [native request #1457](https://github.com/pidcodes/pidcodes.github.com/pull/1457), still open at review.

## RAM accounting

The [shared AT32 linker script](../../../scripts/stm32.ld.S) places the reset flag, initialized data, 512-byte IRQ stack, 1,024-byte thread stack and BSS in the first 32 KiB. This fits the AT32F415 variant. It defines `u_buf` at `_ebss` without reserving the ring in the linked section. [MCU identification](../../../src/mcu/at32f4/stm32.c) derives 96 + 128 KiB on the 403A when EOPB0 is 0xfe. [Stock initialization](../../../src/mcu/at32f4/floppy.c) can program option bytes and reset if expansion is absent. Review this path before any boot on a different board. Pinned Artery DS 2.04 and RM 2.06 passed cache digest verification. See the [variant and device limits](M0_RESOURCE_BUDGET.md#board-identity-and-variants).

The 1.6 and 1.8 sources round static usage up to KiB for the fit test and halve the initial 128 KiB candidate until it fits. The actual ring starts directly at `_ebss`. A 224 KiB configuration ends at 0x20038000 exclusive. The stock 1.8 ELF addresses below were measured with `arm-none-eabi-nm -n` on the archived applications. The M1 rows project the same algorithm onto [retained-service sizing links](M1_DIAGNOSTIC_INTEGRATION.md#link-measurements-and-reproduction). They do not describe a running M1 image.

| Application | Static bytes | 128 KiB ring, end exclusive | Bytes above ring |
|---|---:|---|---:|
| Stock 1.8 production | 6,272 | 0x20001880–0x20021880 | 92,032 |
| Stock 1.8 debug | 6,400 | 0x20001900–0x20021900 | 91,904 |
| M1 production estimate | 26,936 | 0x20006938–0x20026938 | 71,368 |
| M1 debug estimate | 27,064 | 0x200069B8–0x200269B8 | 71,240 |

Keep the shared 32 KiB limit. A fixed allocation immediately above it would overlap the flux ring on this board. With the current static limit and ring cap, the upper 64 KiB beginning at 0x20028000 is a candidate for a separate runtime arena only after checking the actual SRAM limit, ring end, alignment, DMA ownership and lifetime. Fail closed on smaller parts. Measure stack high-water and streaming throughput before allocating it. USB peripheral packet memory remains a separate budget. The existing M1 debug static margin is 5,704 bytes. No memory was reassigned.

## Offline update and rollback

The [stock archive checker](check_flash_envelope.py) passed its digest, catalogue, footer, image and erase-boundary checks. The five recovery-policy tests and two persistence-cut tests passed. Archive SHA-256 values follow.

| Input | SHA-256 | Selected application including footer |
|---|---|---:|
| mountweazle-e6396e9-m0-stock.zip | ca2222fc55d84a2d95855086273b48f825383d526f58eba5de2dce526648db2e | production 1.8, 16,116 B |
| greaseweazle-firmware-1.6.zip | 14ec9cddb099f00bc9c906c38b5a535a294efcc62a692883eddeb3dc010110b8 | recovery 1.6, 16,224 B |

Both application transfers span eight 2 KiB pages from 0x08004000 to 0x08008000 exclusive. The stock debug 1.8 transfer uses nine. The [erase envelope](FLASH_UPDATE_ENVELOPE.md) describes the guard and early erase risk. The rollback catalogue includes bootloader material. Select only the model 4 GW application entry. The official 1.6 archive is a known-source candidate, with no byte-for-byte comparison against the installed application.

The installed Ubuntu updater was exercised with serial and network entry points blocked and an in-memory model 4 device replacing open, reconnect and transfer. The production application was selected from 1.6. Equal-version and ordinary downgrade requests were skipped. Explicit downgrade in simulation selected 1.6 from 1.8. Wrong model, bootloader-only input, truncation and single-bit corruption were rejected. A nonzero simulated device acknowledgement produced `UPDATE FAILED` yet the installed CLI returned **0**. Require a complete successful transcript and independent post-reconnect version and identity checks. Stop on ambiguous outcomes. Never retry automatically.

The host reconnect routine searches up to ten times at 0.5-second intervals after a mode switch. WSL forwarding across that transition, actual erase/program, forced recovery, rollback and return to service remain untested. Before any separately authorized bench transition, isolate drives and external power with the owner, verify the recovery route and test re-enumeration without programming. A failed reconnect requires rediscovery of the same board. Normal user-mode identification alone cannot qualify this route.
