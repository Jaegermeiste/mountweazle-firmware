# Stock V4.1 bench and offline recovery preflight

2026-12-15 · development base `998ad3e` · MW-ENG-06, MW-REL-02, MW-USB-02/03 · issues #25, #29, #45. The initial preflight covered live identification, offline host simulation and layout review. Drives were attached. During that preflight the only live command was stock application `gw info`. No drive selection, media I/O, reset request, bootloader switch, option-byte access or flash operation was performed by the operator.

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

The host reconnect routine searches up to ten times at 0.5-second intervals after a mode switch. The following follow-up records the physical mode test. Actual erase/program, forced recovery and rollback remain untested.

## Information-only mode transition, 2026-12-15

M1 base `241e4dd`, MW-REL-02 and MW-USB-03. The owner confirmed both drives were empty and permitted the connected test subject to risk review. The pinned V4.1 schematic (GW_V41_231112, R11–R22, U3/U4) shows pulled-up buffered outputs. In stock source `c839984`, the application requests bootloader entry with an SRAM flag and reset. The bootloader checks the UART strap on PA9/PA10, separate from the mapped drive controls. Its normal-mode command resets without calling update preparation. Application startup configures inactive outputs and BUS_NONE. This justified the limited test. Electrical transients were not instrumented. Keep physical programming, power interruptions and forced recovery subject to separate review.

| Observation | Result |
|---|---|
| Start | One matched V4.1, stock application 1.6, 216 MHz, 224 KiB SRAM, 128 KiB buffer |
| Application to bootloader | Host Tools 1.23+dfsg `usb_reopen` exhausted its search. usbipd-win 5.3.0 reported Shared. A temporary auto-attach session restored access. Identification confirmed bootloader 1.6, 144 MHz, 224 KiB SRAM, buffer field zero. |
| Bootloader to application | The host search timed out again. The forwarding helper reported the device unavailable and then available five seconds later. Independent rediscovery confirmed application 1.6, 216 MHz and 128 KiB buffer. The serial matched the saved Windows capture privately. |
| Cleanup | Temporary helper stopped. The device remained attached to WSL. No update file, erase, program, option change or drive command was issued. |

**Gate remains open.** Both mode changes succeeded. Neither automatic reopen completed in the stock utility. A timeout leaves the device mode uncertain. Reidentify the same device before further action. Prove reliable reconnection in both directions with a bounded identity-aware wait or a supported native host before authorizing any update. A single observed reattachment interval cannot establish a safe timeout.

## Upper SRAM investigation

MW-ENG-06 and MW-ENG-03. The [no_std arena](../../../mountweazle/crates/core/src/arena.rs) partitions an exclusively borrowed 65,536-byte span at 0x20028000–0x20038000 (exclusive end). It checks series 0x07, 224 KiB SRAM, aligned static end, adjacent full 128 KiB ring, span base and extent. Bare-metal builds also check the slice address. Reservations consume alignment padding and return disjoint mutable slices. No heap, deallocation, raw hardware mapping or bootloader changes are involved. The caller must prove exclusive ownership, quiesce DMA and initialize reused bytes. A later platform adapter must establish these conditions before creating a Rust slice.

[Three host tests](../../../mountweazle/crates/core/tests/arena.rs) exercise all series bytes, smaller configurations, corrupt geometry, full-window canaries, alignment, overflow and failed reservations. The two example 9,216-byte track spans are synthetic. All 63 core tests passed in both profiles with Rust 1.100.1. Format, warnings-denied Clippy and both Cortex-M4 library builds passed. Reproduce with the [M1 commands](M1_DIAGNOSTIC_INTEGRATION.md#link-measurements-and-reproduction). The [link probe](../../../mountweazle/probes/journal-sram/probe_window.py) now retains an eighth sizing root and checks both actual ring symbols and the maximum extent.

| ARM GCC 14.2.1 profile | Optimized flash / 49,152 B | Static SRAM / 32,768 B | Gap from ring end to arena |
|---|---:|---:|---:|
| Production | 38,040 | 26,936 | 5,832 |
| Debug | 39,656 | 27,064 | 5,704 |

The optimized measurement adds 128 flash bytes per profile versus seven roots. The ordinary release dependency still exceeds the guard at 53,340 / 54,960 bytes. The gap is also the remaining static budget and cannot be counted twice. The arena is a host and link feasibility result. Actual upper SRAM access, DMA concurrency, stack peaks and sustained legacy performance await separate target validation.

## Bounded WSL reconnection, 2026-12-15

Local follow-up on `21c5e8b`, #25 and #45, MW-USB-03 and MW-REL-02. The [stock-only probe](../../../mountweazle/probes/wsl/reconnect.py) uses Ubuntu Host Tools 1.23+dfsg and usbipd-win 5.3.0. Windows and Linux identities must agree. It checks the selected bus, Windows instance and sharing ID, unique Linux port and serial, model, MCU, memory, firmware version and mode. It issues each mode switch once, waits for loss of the old attachment, and requests at most one explicit reattachment per transition. It rejects success after 30 seconds per transition. The outer process timeout limits the full trial. No persistent attachment loop is needed.

| Trial | Application to bootloader | Bootloader to application |
|---|---:|---:|
| 1 | 5.737 s | 5.643 s |
| 2 | 5.938 s | 5.891 s |
| 3 | 6.073 s | 5.890 s |

Elapsed times run from the mode request through verified identification. All six transitions passed on the same V4.1 with empty drives attached. Independent final identification matched the private stock serial, application 1.6, 216 MHz, 224 KiB SRAM and 128 KiB stream buffer. No firmware transfer, programming or drive operation occurred. Three trials establish repeatability on this setup only. The stock updater still uses its own short reconnect loop. This probe deliberately requires stock 1.6 in both modes. Future update work needs a separately reviewed path for the expected new application version, transport failure and rollback.

Run `/usr/bin/python3 -B mountweazle/probes/wsl/test_reconnect.py` offline. Four tests passed, covering identity or sharing changes, wrong or duplicate ports, delayed reattachment, stale devices and no command replay. For a separately authorized physical trial, first establish the current bus ID with usbipd, confirm the stock application and idle, empty drives, and ensure exclusive serial access. With the device already forwarded to WSL and dialout access active, run `timeout 75s /usr/bin/python3 -B mountweazle/probes/wsl/reconnect.py --busid BUSID --round-trip` with the verified bus ID. A timeout or error can leave the controller in either mode. Stop and rediscover identity and mode independently before further action.

## M1 diagnostic and journal storage integration

Local follow-up on `21c5e8b`, #26 and #27, MW-ENG-03/06, MW-DIAG-01 and MW-LOG-02. The [storage reservation](../../../mountweazle/crates/core/src/arena.rs) takes one aligned, zeroed 8 KiB span. The first 6 KiB holds the inactive diagnostic bank image and the last 2 KiB is a journal scratch page. Allocation from a fresh arena leaves 56 KiB. A short arena loses no capacity on failure. The [host integration test](../../../mountweazle/crates/core/tests/journal_pools.rs) prepares a diagnostic image, commits a simulated critical event through the journal service, verifies the bank before and after sealing and checks untouched bytes beyond the reservation. The two buffers have separate owners. The physical flash controller still requires serialization.

| Eight-root size-optimized link | Production | Debug |
|---|---:|---:|
| Flash bytes | 38,056 | 39,672 |
| Lower static SRAM bytes | 18,752 | 18,880 |
| Remaining lower bytes | 14,016 | 13,888 |
| Upper storage bytes | 8,192 | 8,192 |

The target-sized storage handle costs eight bytes, freeing 8,184 lower bytes in each link at a 16-byte flash increase versus the prior arena probe. The target storage size and ring extent are checked in the link experiment. Ordinary release dependencies still exceed the flash guard at 53,324 / 54,944 bytes. Both 65-test profiles, formatting, warnings-denied Clippy, Cortex-M4 builds, mixed harness and link guards passed using the preceding reproduction procedure. These are host and link measurements. The target still needs an exclusive platform mapping, DMA exclusion, measured stack margin and physical verification before use.
