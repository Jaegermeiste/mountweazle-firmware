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

## Independent SWD recovery evidence

2026-12-21 · development base e34172c · #11, #25, #45 · MW-ENG-06,
MW-REL-02, MW-USB-03, MW-SEC-01. The owner confirmed harness continuity
and isolation, measured 3.290 V at the standalone debugger and 3.303 V at
the target and used independent supplies. Only GND, SWCLK and SWDIO were
connected. Drives isolated, write enable open. No probe power injection.

Windows DAPLink 0259 HID reported SWD, four 64-byte packets and protocol
2.1.0. The WebUSB interface exposed no bulk endpoints. Two separate host
processes opened the probe at a requested 100 kHz and independently confirmed
DPIDR 0x2BA01477, AP IDR 0x24770011, CPUID 0x410FC241 and DEBUG_IDCODE
0x70050242. The density register confirmed 256 KiB. FLASH_USD 0x03FFFFFC
showed no FAP or USD error. EOPB0 read 0x01FE before and after each read.
The low byte selects 224 KiB in stock c839984. Stock startup's option
programming branch requires a different configured capacity.

Each acquisition read 0x08000000 through 0x0803FFFF inclusive. A used
ascending 1 KiB windows with up to 15 words per TransferBlock. B reversed
window order and used up to 13 single-word reads per Transfer request.
Both completed, flushed and reread the output before disconnect. Same
probe and target, separate sessions. No target halt or reset for these reads.

The [offline checker](check_stock_backups.py) and full comparison matched
all 262,144 bytes. Both files matched the pinned official 1.6 combined
AT32F4 HEX expanded with erased padding. The model 4 UPD payloads agreed
at 0x08000000 (9,504 bootloader bytes) and 0x08004000 (16,216 application
bytes). All 236,424 remaining bytes were 0xFF. Both Windows and WSL
verified the private manifest. Main flash excludes system ROM, option bytes
and SRAM. Keep dumps, identifiers and transcripts outside version control.
Neither a restore nor an interrupted update was attempted.

### Volatile rehearsal preparation (#11, #25, #45)

Offline only. The private M1-volatile-20261221 replay kit contains source,
linker script, build recipe, disassembly, model, logs and checksums. Two
Arm GCC 14.2.1 builds produced the same 1,068-byte image, SHA-256
`3a25831a068110cb3ab639920e90cda176d06d5f821fa4fbf41ed90e056b8cb0`.
It has no stock startup or flash load segment. Never install it as firmware.

With drives and target USB disconnected, the proposed test temporarily
takes over the idle stock ring area at 0x20024000, places results at
0x20026000 and checks a stack sentinel at 0x20027000. It overwrites the
upper 64 KiB at 0x20028000 with two complementary address patterns and
reads each in reverse. With USB held in reset and CAN clocks off it checks
512 and 1,280 logical PMA bytes in turn, restores CRM_MISC1 and rechecks
the upper SRAM. A clean run must return through reset to stock.

Six emulator cases covered nominal execution, CAN enabled, DMA active,
a stuck expansion bit, PMA aliasing and a damaged stack sentinel. Nine
mock debugger cases covered success, DMA, CAN, unknown mask, unexpected
vector base, corrupted upload, error result, timeout and failed stock
return. All produced expected outcomes. Simulation does not establish
physical memory capacity, SWD reliability, USB traffic or reset recovery.

### Stock 1.6 forced recovery rehearsal on V4.1

With drives and debugger disconnected, the operator changed the TXO–RXI
jumper between power cycles. Windows matched the same board on COM3 both
times. One GET_INFO per boot returned model 4, submodel 2, MCU 7 and
224 KiB SRAM. Stock c839984 uses the frequency field for bootloader flags.

| Jumper | Version | Main | Flags or sample frequency | CPU | USB buffer |
|---|---|---|---|---|---|
| Fitted | 1.6 | 0 | Bit 0 set (jumper entry) | 144 MHz | 0 KiB |
| Removed | 1.6 | 1 | 72 MHz | 216 MHz | 128 KiB |

Forced entry and normal application return passed. No updater, flash
write or drive operation was involved. Restore after corruption,
interrupted programming and MountWeazle rollback remain untested.

### SWD entry stopped before the SRAM and USB tests (#11, #25)

The V4.1 had external power, isolated drives and no target USB connection.
Preflight matched the stock application vector base, expected CPU, mask
code 2, EOPB0 0x01FE, CRM_MISC1 0x02000000 and APB1 clocks 0x00800009.
DMA was idle and CAN clocks off. Both uploads of the image above matched
on readback. That proves SWD access to the upload area only.

1. The first resume stopped in the shared exception breakpoint. The first
   diagnostic script shadowed its disconnect function after reading the
   registers. A follow-up inspection completed disconnect. The operator
   cold restarted the board. Stock VTOR and running state returned.
2. A wider preflight stopped on an additional enabled bank. Stock c839984
   identifies IRQ 19 (USB high priority), 40 (index) and 50 (TIM5).
   The revised loader required those exact enables, disabled them while
   halted and verified zero in all three banks before resume. Fourteen
   mock cases passed. The target still stopped in the exception handler
   with enables zero. The simulator does not model this handoff.

Both stops showed PC 0x2002426C, xPSR 0x01000042 (exception 66, IRQ 50),
IABR1 0x00040000, stacked PC 0x20024270 (entry), stacked xPSR 0x01000000,
zero CFSR and HFSR, intact sentinel, unchanged CRM_MISC1 and seven zero
result words. PRIMASK read back as set during setup. The cause of the
interrupt despite masking remains unresolved. Do not infer a capacity
failure or successful memory test. No upper 64 KiB pattern, timing,
default PMA or expanded PMA result was obtained.

Do not repeat either loader unchanged. First isolate the transition with
a minimal SRAM entry breakpoint distinct from the exception handler.
Capture pending, enabled and active state before and after halt and before
resume. Require thread mode and a verified return to stock before retrying
the memory fixture. No flash or option programming or media operations.

After the second cold restart the read-only preflight transcript matched
the previous full stock preflight byte for byte. VTOR was 0x08004000,
the core was running with debug disabled and the interrupt enables were
0x00080000, 0x00040100 and zero. This check did not compare flash contents.
An offline 520-byte diagnostic with separate entry and exception breakpoints
reached the expected destinations in two direct emulator starts. No hardware
execution of that diagnostic or emulation of interrupt delivery took place.

### Qualified SRAM handoff and packet memory

2026-12-21, #11 and #25, checkout `e34172c`. The owner authorized the
520-byte entry diagnostic, Timer 5 investigation and conditional memory
retry. Same isolated V4.1, mask code 2, stock 1.6. The previous two stops
remain part of the record. The following sequence supersedes their loaders.

**Interrupt evidence.** The final entry run showed TMR5 CTRL1 0x40D
at halt with no pending request. After upload it was 0x40C with overflow
set, ISPR1 0x40000 and ICSR 0xC42000. The memory run already showed
that state at the halt sample. Disabling the timer source, clearing its
flag and pending request, disabling IRQs 19/40/50 and setting PRIMASK
left ICSR 0x842000 (exception 66 still indicated for resume). The first
guard stopped before execution. A separate inspection confirmed this
state. Setting DHCSR.C_MASKINTS while halted cleared the indication.
This resolves the observed handoff on this board. It does not establish
a silicon defect or a general requirement for production firmware.

**Qualified procedure.** Require the stock preflight, inactive DMA,
CAN clocks off and exact stock interrupt enables. Halt in stock thread
mode. Verify every uploaded word. Quiesce TMR5 at 0x40000C00 above,
install the isolated stack and vectors and check all interrupt banks.
Change C_MASKINTS only with C_HALT set before and during the change.
Require zero ICSR, no active or pending interrupts and checked register
readback before releasing halt with masking retained. Require the expected
breakpoint in thread mode and intact guard. Clear C_MASKINTS while still
halted, request system reset and verify stock VTOR, running core, debug
disabled, option, clocks, Timer 5 and IRQ enables. Stop on anomalous state.

The diagnostic SHA-256 was
`04a05ab1a7efab10e7ab9fde6c491d8932c08ddb50fdd945cd2fee7361bc9e7d`.
It stopped at 0x20024200 with xPSR 0x01000000, distinct from exception
stop 0x20024204. Early reset checks saw only IRQ 40. The loader had left
the access port in halfword mode after reading EOPB0. A longer wait did
not help. Restore and check 32-bit access before reading the NVIC.
Both old mocks with width tracking reproduced the error. Both corrected
loaders passed 17 simulated cases each and their live reset checks.

**Physical result.** The unchanged 1,068-byte fixture returned token
0x4D573031 at PC 0x2002426C, xPSR 0x61000000. Two complementary indexed
patterns were written forward and checked in reverse in each region.

| Region | Observed result |
|---|---|
| 0x20028000–0x20037FFF | 65,536 bytes passed, including a final recheck after PMA. SRAM phase delta 182,272 raw SysTick ticks. |
| Default USB memory at 0x40006000 | 256 logical halfwords passed (512 bytes). |
| Expanded USB memory at 0x40007800 | 640 logical halfwords passed (1,280 bytes), last slot 0x400081FC. |

CRM_MISC1 read 0x02000000 → 0x03000000 → 0x02000000. USB stayed in
reset during the PMA checks. CPU access used 32-bit slots with low
16-bit comparisons. After reset the independent stock preflight
transcript matched the initial one byte for byte. The private
M1-volatile-20261221/Qualified archive holds stage logs, sequence extracts
and checksums. No flash or option programming, target USB traffic or
drive operations. Still open are USB-engine access, endpoint isolation,
sustained transfers, composite binding, CAN sharing and runtime headroom.

### Disconnected USB endpoint rehearsal

2026-12-21 · #25 / #11, checkout `193c771`, stock V4.1 mask code 2.
The target USB cable and drives remained disconnected. The owner approved
the isolated experiment. [PID request 1457](https://github.com/pidcodes/pidcodes.github.com/pull/1457)
was still open. No identity or device address was assigned.

The qualified SWD handoff loaded a 1,404-byte raw image at 0x20024000
(SHA-256 `aaea5a04e9e4aa25238ecddf432920e5a78829a624062f58e93612b9fe7aced8`).
The fixture used the checkout's PMA allocator and USB register definitions.
With CAN clocks off it asserted FRES before each mapping change, released
FRES for configuration, left DADDR and BTABLE at zero and selected NAK on
each configured direction. EP0 used two 64-byte slots, notification IN
0x81 used 16 bytes and bulk 0x02/0x83/0x84/0x05 used 64-byte packets.
The EP0 slots follow a 64-byte table. Bulk offsets are in endpoint order.

| Pass | PMA bytes | Bulk banks per direction | Logical offsets | Used / free bytes |
|---|---:|---:|---|---:|
| C | 512 | 1 | 208, 272, 336, 400 | 464 / 48 |
| E | 1,280 | 2 | 208, 336, 464, 592 | 720 / 560 |
| C after reset | 512 | 1 | 208, 272, 336, 400 | 464 / 48 |

Each pass checked all eight endpoint registers, all buffer-table entries
and phase-specific patterns across the remainder of the selected window.
The returned token was 0x4D573031, sizes 464/720/464, CRM_MISC1 0x02000000
restored, PC 0x20024218 and xPSR 0x61000000. After system reset the
independent stock SWD transcript matched the preflight byte for byte.
No flash, option programming or media operations.

The private M1-volatile-20261221/Endpoints archive contains source, recipe,
sequence, logs and checksums. An independent rebuild matched. Eight ARM
model cases checked the nominal sequence and failures involving CAN, DMA,
stack guard, table corruption, aliasing, expansion and endpoint readback.
The model implements endpoint status toggle writes. Seventeen loader
simulations passed. This demonstrates CPU configuration and readback only.
It leaves host bus reset, USB-engine access, actual bank switching, transfer
integrity, throughput, enumeration and Windows binding open. Keep the
production mapping unchanged.

### Private SRAM enumeration and endpoint boundary test

2026-12-21 · M1 #24/#25, MW-USB-01/02/03/05, ADR-003/004, checkout
`59cca35`. The owner authorized private enumeration on the isolated V4.1
after disconnected endpoint validation. [Private identity restrictions](USB_IDENTIFIER_REQUEST.md#private-test-exception-2026-12-21)
apply. The probe links the existing Rust controller digest, diagnostic
serial, configuration C and BOT decoder to a polling C adapter. The
self-powered configuration uses 0x81 notification, 0x02/0x83 CDC OUT/IN
and 0x84/0x05 BOT IN/OUT. The two BOT slots start at logical offsets
848 and 912 to exercise the expanded bank. No backing disk, drive control,
flash service, firmware updater or production console is linked.

The first 5,380-byte SRAM image had SHA-256
`d692b3981a5d7f2eab48e1cda9896f4243021e4f9585e457d17ac0a3d2f0e48a`.
Windows had no matching test device before attachment. The product and
24-hex serial format matched. The single composite parent bound usbccgp,
MI_00 bound usbser (COM5) and MI_02 bound USBSTOR. Both children matched
the same parent. Initial SWD counters showed two bus resets, 49 setups,
one configuration and 454 acknowledged command status wrappers (CSWs).
Later the CSW count reached 550. These counts do not identify individual
opcodes or establish successful commands or BOT compliance.

The first CDC sweep timed out after five completed device echoes. With
a 350 ms observation interval the host saw all 63, 65, 127 and 129 bytes
but zero bytes for the 64 and 128 byte cases until a one-byte marker
followed. All six streams then matched including markers. This is a
regression case for full-size final packets on a Windows stream. The
revised echo fixture terminates each full 64-byte echo with a zero-length
packet (ZLP) and keeps OUT backpressured through that acknowledgement.
For the actual console, check termination at logical flush boundaries.

The emulator used synthetic identifiers. Broad CPU memory instrumentation
disturbed conditional execution in the BOT tag test. With hooks restricted
to peripheral accesses, both identities, descriptor splitting, line coding,
echo boundaries, VPD, no-medium sense, malformed wrapper and reset passed.
The observed stack watermark was 1,096 bytes in emulation only.

### Full-packet CDC retest on the alternate port

The private echo fixture grew by 32 bytes to 5,412 bytes, SHA-256
`6923c7d43bc9da67aaa50465c36cb66fb4e75bcdc99cc6fb74121294def9b708`.
The independent build matched, the updated emulator checked backpressure
until ZLP completion, and 16 loader cases passed. The first new connection
showed no resets or setup traffic and no matched device. After a connection
change Windows found the test controller on bus 10-2 (previously 2-15).
The COM5 assignment persisted. Product, parent, 24-hex serial format, both
interface relationships and usbccgp/usbser/USBSTOR services matched.
The connection change does not isolate a cable, hub or controller cause.

| Windows 11 private loopback | Observation |
|---|---|
| 13 marker-free writes from 1 to 1,024 bytes | 3,170 bytes matched, including 64, 128, 512 and 1,024 |
| 63/64/65 and 127/128/129 bytes | All visible by 350 ms before markers, then exact including markers |
| Ten sweeps of ten boundary sizes | 100 marker-free transfers, 31,360 bytes matched |

SWD recorded 34 bus resets before the first successful sweep, unchanged
through handback. The cause of that initial count remains open. During
the tests the echo counter advanced from 0 to 592 and acknowledged CSWs
from 318 to 418. This verifies the fixture's ZLP change on this setup.
It does not qualify production console flushing, host reset behavior,
sustained throughput, persistent identity or storage command semantics.

After target USB removal the loader matched the SRAM image, halted,
cleared the debug interrupt mask, requested system reset and disabled
debug. The independent stock SWD transcript matched the pre-load check.
The private replay archive is under M1-volatile-20261221/Private-USB.
The build guard rejected the private flag on stock and distribution
targets. Ordinary production and debug archives each passed ZIP integrity
checks and contained no private image or matching test descriptor.

## Read-only synthetic MSC over USB

2026-12-21 · #11, #24–26 · MW-USB-01/03/05, MW-SCSI-01, MW-DIAG-02/05.
Private bench fixture based on af6f2d2, shared test ID only. The V4.1
ran entirely from SRAM with drives disconnected. One removable diagnostic
LUN served the Rust diagnostic_partition letterless fixture from sparse
data. No physical drive code, persistent settings or writable filesystem.

- The 1,501-byte encoding reconstructed all 8,192 × 512 bytes. Disk SHA-256
  `782d422562f0e5c0db8a0b2ff539ba93b06c276320eb3cca41978430d0e679b6`.
  The independent rebuild matched the 7,784-byte image (408 bytes spare)
  `ecb8974e39e95d7195c4f8b5960ccbbf1fc37f636c90368b28b0efc2dcb964c8`.
  ARM emulation covered interleaved CDC, multiblock and last-sector reads,
  malformed CBW, range, rejected OUT and reset. The 1,112-byte stack
  watermark applies only to that simulation.
- Windows bound usbccgp, usbser (COM5) and USBSTOR. Matched parent,
  disk and partition GUIDs, capacity and read-only state before reading
  by volume GUID. Five root files and nine REPORTS files matched lengths
  and hashes. All 13 CDC echoes matched (3,170 bytes) with storage present.
  A live snapshot showed 131 READ(10) commands, 1,451 blocks requested,
  131 read status wrappers and zero OUT rejections. No live write test.
  Counters cannot establish full BOT recovery or simultaneous throughput.
- **Default letterless check failed.** Windows assigned H: to the 26-sector
  FAT partition at LBA 2048. Get-Partition returned a null NoDefaultDriveLetter
  value. IOCTL_VOLUME_GET_GPT_ATTRIBUTES on the mounted volume returned
  0x8000000000000000, matching the disk image. The earlier [virtual disk
  test](M1_DIAGNOSTIC_INTEGRATION.md) had no default letter. Keep T-DIAG-02
  open. Compare removable and fixed inquiry presentations in isolation
  with fresh identities, unchanged bit 63 and controlled mount history.
  Check opt-in separately. Do not mask the discrepancy by removing letters
  or changing host policy. The cause remains unknown.
- Windows accepted parent eject without veto. After USB removal the
  running image matched, with two resets, one configuration and 750
  status wrappers. SWD system reset restored stock vectors and running
  core with debug disabled. Independent stock preflight matched byte for
  byte. No flash or option programming. Private logs and offline replay
  are under M1-volatile-20261221/Synthetic-MSC outside Git.

## Diagnostic removable bit comparison

2026-12-21 · #24–26 · MW-DIAG-02/05, MW-SCSI-01, MW-USB-03,
T-DIAG-02 · aee91e0. Two isolated SRAM boots on the same V4.1, Windows
host, USB port, controller and LUN identities. No drive-letter or host
policy changes. Removable first, stock reset, then fixed. Standard
INQUIRY byte 1 bit 7 (RMB) was the sole protocol change. Fresh disk
and partition GUIDs reduced mount-history effects. Byte comparison with
the original image allowed only these GUIDs and GPT CRCs to differ.
Both 4 MiB images passed sgdisk verification and used identical FAT12
contents. The ARM emulator checked each INQUIRY response and read path.

| Windows observation | RMB set | RMB clear |
|---|---|---|
| Volume type | Removable | Fixed |
| Letter on inspection and at eject | H: | None |
| NoDefaultDriveLetter | Null | True |
| Live GPT attributes | 0x8000000000000000 | 0x8000000000000000 |
| Read-only FAT files matched via GUID | 14/14 | 14/14 |
| Volume label | Blank | Blank |
| Parent eject result / veto | 0 / 0 | 0 / 0 |

Both bound USBSTOR and usbser (COM5). Each ran a 7,784-byte image
with a simulated 1,112-byte stack watermark. After each eject and
cable removal, the image matched in SRAM and stock SWD preflight
matched byte for byte following reset. No flash or physical media
operations. Private replay and checksums in M1-volatile-20261221/Diagnostic-RMB.

| Trial | SRAM SHA-256 |
|---|---|
| Removable | `c56f3c5f68b20376e4b7bc8c3f91774d3279943b17cdd2f62cb965e35dbb3038` |
| Fixed | `89fa95e2f70bb1b5954ffdd2b97b942d21fb72eb3e3f97c5657f33c9a615fc7c` |

Keep the [shared planner](../../../mountweazle/crates/core/src/scsi.rs)
behavior. It already clears RMB for diagnostics and sets it for both
synthetic floppy sizes. The first private fixture had set RMB even
for diagnostics. Fixed refers to the medium inside the LUN. Windows
still safely ejected the external device. This single host and order
support a candidate default. Repeat with the integrated planner, test
opt-in lettering, reconnection, multi-LUN release and disabled-LUN
recovery before closing T-DIAG-02.

## Diagnostic USB reconnection and automatic letters

2026-12-21 · #11/#24–26 · MW-DIAG-02/05, MW-USB-01/03/05, MW-SCSI-01,
T-DIAG-02 · 38964f0. Private 1209:0001 SRAM fixture on the isolated V4.1,
one Windows 11 host, same port and cable. Fixed read-only diagnostic LUN
with the Rust diagnostic_partition valid image. Fresh GPT disk and partition
GUIDs per policy. FAT12 partition bytes identical across policies. No
letter assignment commands, host policy changes or drive connections.

For each policy, start from verified stock, load once, attach, check and
safely eject the matched USB parent. Unplug and reconnect the data cable
without cycling external power or reloading SRAM. Repeat the same checks
and eject. After unplugging, verify the SRAM image and return to stock by
SWD reset. Both independent post-reset transcripts matched preflight.

| Windows observation | Default | Opt-in |
|---|---|---|
| Live GPT attributes, both attachments | 0x8000000000000000 | 0 |
| NoDefaultDriveLetter | True | False |
| Initial letter / reconnect | None / none | H: / H: |
| SHA-256 matches via volume GUID | 14/14 twice | 14/14 twice |
| USB configurations before / after reconnect | 1 / 2 | 1 / 2 |
| Final READ(10) commands / read status wrappers | 147 / 147 | 190 / 190 |
| Final blocks requested | 1,828 | 1,986 |

All four observations matched the expected parent, USBSTOR child, disk
and partition GUIDs, 4 MiB size, read-only FAT, MOUNTWEAZLE label and
usbser COM5. All four parent ejections returned zero without veto.
The assigned letter is host-selected. The test changed policy between
two generated disks. It did not toggle settings on a mounted volume.

| Policy | Private SRAM SHA-256 |
|---|---|
| Default | `d444c10c677db8caf2732a8aae9689836044f886dd75726ea9693da51d2c394a` |
| Opt-in | `dd032bc7308e116a6380f30cf039a9b1daafd2290f022008ce7941d08bc332b6` |

Each fixture used 7,800 of 8,192 image bytes and passed 16 loader mock
cases. The 1,112-byte stack watermark is emulator-only. Private replay
and logs are under M1-volatile-20261221/Diagnostic-Reconnect outside Git.
No flash, option-byte or physical-media operations. This establishes
orderly same-port reconnection on one host. Surprise removal, persisted
policy changes, disabled-LUN recovery and multi-LUN operation remain open.

## Disabled storage recovery and disposable Windows saves

2026-12-21 · #11, #24–26, #28 · T-DIAG-02/03/04. Same externally
powered V4.1, Windows 11 and private 1209:0001, drives isolated.
Each trial ran from SRAM. The operator disconnected the GW USB cable
after safe eject. SWD confirmed return to the stock vector table with
debug disabled between trials and after the last one.

| Trial | Bytes | Private SRAM SHA-256 |
|---|---:|---|
| CDC recovery | 7596 | `f433403337089a48346390e49d30a9d6907e4f5f44981b693b19b281c65f4acf` |
| First editor run | 7352 | `41025ae52f012054e822855c3e9508fac5c390be15f4bc45f6814014c26c047c` |
| Access-date handling | 7480 | `4d66a88d946fd77d5ee94cc3217ef7f9804ae47ef600ac1af80eeb5565001883` |

Windows bound usbser on COM5 with no storage interface. STATUS worked.
A split mixed-case RECOVER command received an acknowledgement while
storage stayed absent. After safe eject and reconnect with power held,
Windows bound both functions and read all 14 expected files by hash from
the letterless, read-only 4 MiB MOUNTWEAZLE volume. All 73 reads completed
(906 blocks). This shell latched recovery for the remaining SRAM run.
The shared Rust attachment policy has separate one-shot tests.

The writable fixture used two 26-sector RAM windows starting at LBA 2048
in the synthetic disk, with active and pending copies in SRAM. Windows
first failed CreateNew with 12 rejected writes. Captured directory
differences included protected files' last-access dates in the same
sector as the new entry. See DIR_LstAccDate in the
[Microsoft FAT specification, p. 23](https://cscie92.dce.harvard.edu/spring2024/Microsoft%20Extensible%20Firmware%20Initiative%20FAT32%20File%20System%20Specification%2C%20Version%201.03%2C%2020001206.pdf#page=23).
The corrected fixture discards only access-date edits at offsets 18–19
of existing generated regular files. Other protected changes reject the
transfer. The ARM model checked 16 packet interruption points in a
two-sector write, mixed protected writes, guard integrity and rename.

Windows created EDITTEST.TMP by volume GUID, flushed and closed it, read
it back and renamed it to EDITTEST.TXT without replacing another file.
The 594 bytes and all 14 original hashes matched before and after orderly
USB reconnection. The controller completed 147 reads with zero rejected
writes. Power stayed on. This scripted test used a private C adapter
mirroring the Rust FAT rule. GUI editor saves, corruption recovery,
production integration and power-loss durability remain open.

Private logs, fixtures and SHA256SUMS are held outside Git under
M1-volatile-20261221/Diagnostic-Policy. No flash, option-byte or drive
operations were performed.

## Synthetic FAT repair and Windows remount

2026-12-21 · M1 #26 / #11, MW-DIAG-04, T-DIAG-04, ADR-011, MW-SEC-01.
The externally powered V4.1 ran a private 1209:0001 read-only composite
fixture from SRAM with SWD connected, drives disconnected and USB power
and write-enable jumpers open. The earlier isolated preflight stopped
before loading because it expected IRQ bank 0 to be empty. The qualified
USB-aware preflight matched the known stock mask (0x80000, 0x40100, 0)
and Timer 5 state before loading and after restoration.

The fixture used 6,980 of 8,192 bytes, SHA-256
`c97a3ed510e1c948994cab9f43c68f0694e2ae69bcfc86db2fef616eacd61cb6`.
All 16 loader mocks passed. ARM emulation checked the guard, write
protection, transport reset and two complete 26-sector comparisons with
the original disk. The 1,072-byte stack watermark is emulator-only.

On each USB reset the private C harness injected a cluster 7 self-loop
into its 512-byte SRAM FAT for CONFIG.INI, checked the link, regenerated
the FAT from the immutable synthetic snapshot, and verified the end
marker before endpoint setup. USB reads of the FAT used the repaired
RAM sector. Other sectors including ACTIVE.INI and EVENTS.LOG came from
the immutable snapshot. The host could not write to this volume.

| Windows 11 observation | First attach | After safe eject and reconnect |
|---|---:|---:|
| Cumulative resets / repairs | 2 / 2 | 4 / 4 |
| Last damaged / restored link | 7 / 4095 | 7 / 4095 |
| Cumulative READ(10) completions / requests | 73 / 73 | 146 / 146 |
| Cumulative blocks requested | 906 | 1812 |
| Matching file hashes per mount | 14 | 14 |

Both observations were identical for usbccgp, usbser COM5, USBSTOR,
4 MiB read-only GPT, bit 63 and letterless FAT MOUNTWEAZLE. Both parent
ejections succeeded without veto. After final unplug SWD verified the
running image and reset to stock. The stock vector table, running core,
disabled debug and a separate stock preflight were confirmed.

The board test demonstrates bounded reconstruction before Windows mount.
The [interruption tests](M1_DIAGNOSTIC_INTEGRATION.md#interrupted-regeneration-and-replacement)
exercise the general Rust staging recovery path separately. The private
harness injects a known fault and does not qualify automatic diagnosis of
arbitrary damage, persistent journal recovery or physical power loss.
Private evidence and SHA256SUMS are in M1-volatile-20261221/Diagnostic-Repair
outside Git. No flash writes, option changes or physical media operations.

## Explorer and Notepad cold replay

2026-12-21 · #26 / #11 · T-DIAG-03/04, MW-CFG-01, ADR-011, MW-SEC-01.
On the isolated V4.1 with external power, SWD and no drives, Windows 11
mounted the opt-in private 1209:0001 fixed GPT disk as MOUNTWEAZLE on H:
with COM5. Windows Notepad 11.2609.11.0 opened BENCH.INI through Explorer.
The operator changed only head_settle_ms from 4 to 5 in the disposable
profile, saved with Ctrl+S and closed both windows. All 14 hashes matched
the expected snapshot, including the 17-byte edited file. The fixture
reported zero rejected writes. The first safe eject returned 23 with veto
type zero. No cause was established. A normal retry succeeded without
forcing removal.

After unplugging GW USB, two bounded SWD reads of the ten RAM staging
sectors agreed. The original Rust cold mount rejected the Windows-created
System Volume Information directory. The [frozen editor replay](M1_DIAGNOSTIC_INTEGRATION.md#frozen-editor-replay)
recovered the captured profile after excluding verified transient metadata.
The independent active profile remained at 3 ms. No setting was applied.

After reset to stock, a separate read-only SRAM image presented the
recovered disk. Windows again mounted H: with COM5. All 14 hashes matched
the saved view and 91 of 91 reads completed. Safe eject succeeded.
SWD verified the image and reset to the stock vector table. A separate
stock preflight confirmed the running core with debug disabled.
No flash, option-byte or drive operations.

| Private SRAM image | Bytes | SHA-256 |
|---|---:|---|
| Writable | 7480 | `8c4df349e4015c4a3e26adddf6f7a21451178cdba6c580155c44394d88492028` |
| Recovered, read-only | 6768 | `19fc0686ea4a8d158df871880a0bf13e7afe2b3782fd821cbd916274d1a41224` |

Both passed ARM emulation and 16 loader mocks each. The private archive
M1-volatile-20261221/Diagnostic-Notepad includes host-specific metadata.
Keep it outside Git. The device supplied RAM storage and USB transport.
The host ran Rust reconstruction between images. This establishes one
Windows editor path. Autonomous board recovery, unexpected removal,
additional editors, other operating systems and flash durability remain open.

## Expanded Rust staging over synthetic USB

2026-12-21 · M1 #26 · EXP-07 · T-DIAG-03/04 · ADR-011 · MW-SEC-01.
Base 5877370 passed all five hosted workflows including managed CodeQL
with four uploads and zero results. The following work is subsequent
local evidence. [Geometry and artwork](M1_SPARSE_VOLUME.md#expanded-root-and-controller-icon)
describe the preceding Windows VHD trials.

### Scope and memory

The isolated [Rust stage](../../../mountweazle/probes/diagnostic-volume/stage32.rs)
maps FAT, two root sectors and 24 data sectors into 27 dense slots.
Two banks keep incomplete WRITE(10) data separate. The foreground owner
publishes on the last consecutive packet only. Bus and BOT resets cancel
the transfer while preserving the visible bank. Immutable reads outside
the overlay use a generated sparse disk. The firmware release layout,
default drive-letter policy and persistent bank encoding are unchanged.

| Private test region | Bytes | Evidence |
|---|---:|---|
| ARM image including vectors, 0x20024000 | 6,596 | Linked text, zero data and BSS, SWD readback |
| Stage at 0x20028000 | 27,660 | Two 13,824-byte banks and three 32-bit fields, ARM size assertion |
| Sparse disk spans at 0x20030000 | 5,436 | Immutable fixture data uploaded and read back separately |
| Stack reservation | 4,096 | Emulator watermark 1,072 bytes, physical sentinel checked |

The earlier writable image used 7,480 bytes including its spans and two
13,312-byte partition copies. The comparable subtotal increased from
34,104 to 39,692 bytes (+5,588). Staging alone grew by 1,036 bytes.
The upper 64 KiB arena holds 33,096 bytes of stage plus spans, excluding
the end sentinel, gaps and any other clients. The code, mailbox and stack
occupy separate addresses in the idle stock ring. Do not treat that space
as available for concurrent Flux operation. These are static allocations
and an emulated high-water mark, not a physical stack measurement.
No target flash footprint or final production fit is established.

### Safety and qualification

Pinned in-house 1209:0001 only. The operator confirmed independent board
power, SWD, insulated power lead, both enable jumpers open, USB unplugged
at load and drives disconnected. The private loader verified the stock
identity, clocks, mask and quiescent DMA, then loaded only the approved
volatile test regions using the existing Timer 5 isolation sequence.
No firmware flash, physical-media operation or settings activation.

The host tested every FAT12 ownership bit, interrupted and invalid writes,
and static entry protection. ARM emulation exercised all 52 sectors, all
64-byte interruption points for two blocks, protected files, shared FAT
nibbles, mixed writes, reset, access dates, a Windows capture and guards.
Sixteen loader mocks passed. The retained private harness uses a single
foreground owner and disjoint aligned SRAM regions. Capture reads only the
visible synthetic bank and checks guards and stable reset and CSW counts.

On Windows the opt-in fixed GPT volume mounted as MOUNTWEAZLE on H: with
COM5, usbccgp, usbser and USBSTOR. All 14 original file hashes matched.
The controller icon MWCTRL05.ICO (3,767 bytes) and AUTORUN.INF (30 bytes)
matched their expected hashes. Windows returned attribute 7 on both
(read-only, hidden and system). The latter contains only the icon directive.
Hidden files can still be shown by host preferences. FAT attributes alone
do not protect bytes. The stage protects the static mappings, contents
and generated entries, ignoring coalesced access dates. Alternative OS
icons share this attribute policy in offline tests only. Long-name
records retain 0x0f. OS-created indexing files are not project assets.

A GUID-bound CreateNew operation flushed and verified the 4,096-byte
long-name temporary file. BENCH.INI changed from 4 to 5 ms. First normal
eject returned 23, the next returned 0 without force. The private SWD
capture contained 15 changed sectors, 11 remaining root entries and
10 free clusters. All 27 captured pages round-tripped through the Rust
host adapter. The strict fixture projection restored generation 2 and
assembled a 5 ms candidate without changing active settings. The device
handled block staging. The host performed cold reconstruction. General
filesystem acceptance, autonomous recovery, flash durability and
unexpected removal remain open.

### Powered reconnect and return to stock

After normal eject, the operator disconnected and reconnected only the
GW data cable, leaving external power and SWD in place. Windows matched
the same private parent, disk and partition GUIDs, H: and COM5. All 14
expected hashes matched, including the edited 17-byte BENCH.INI (5 ms).
The 4,096-byte temporary file matched byte for byte. MWCTRL05.ICO and
AUTORUN.INF retained both their hashes and attribute 7. At inspection
the controller reported four bus resets, two configurations, 165 completed
reads out of 165 and zero rejected OUT transfers. This tests a powered
USB reconnect. It does not establish persistence across power loss.

Both normal eject sequences returned 23 on the first request and 0 on
retry. No removal was forced. The reason for the transient failure is
unresolved. After the operator unplugged USB, the host verified device
absence and SWD matched the running SRAM image. Reset returned the core
to the stock vector table at 0x08004000 with debug disabled. Independent
preflight confirmed option 0x01fe and the original interrupt masks. The
probe disconnected in software. See verify.log, remount.log,
remount-release.log, remount-retry.log, remount-stock.log and
remount-pre.log in the private session directory below.

### Reproduction

Use the core Rust toolchain and the [disposable trial procedure](M1_SPARSE_VOLUME.md#repeat-the-comparison).
Run from the diagnostic-volume probe directory. Compile stage32.rs with
`rustc --edition=2024 -Dwarnings --test stage32.rs -o "$out/stage32"`
and run the result. Build stage32_replay.rs with the same options except
replace `--test` with `-O` and use a different output name. Feed the
original and candidate 52-sector indexed partitions concatenated on stdin,
without GPT or footer. Success emits the normalized partition. Treat the
base as trusted fixture data. This tool does not validate arbitrary disks.

Private session evidence under m1-continue-99/nonflash/live/policy/stage32
includes the guarded loader, SWD logs, Windows checks and synthetic capture.
Never distribute private images or host metadata.

| Artifact | SHA-256 |
|---|---|
| ARM image | `783f3ac9d2ddc11376463e81a9bb7702c84f6c11189f345c9b02c0e8c02a1d7d` |
| Sparse spans | `d09596755213ca27634cb5bc1d753b7e8234a44a7973daed29049c7c9c4e6e85` |
| Generated GPT disk | `525351e138040ca9a14e739002e522388b955d7b8fdc02b87c95144100723258` |

## Single-port reconnect and low-space staging

2026-12-22 · #24–26, #28 · T-DIAG-04, MW-USB-01, MW-SEC-01.
Private SRAM only on development base 47d5d2a. Same 6,596-byte expanded
staging image and disk spans as above. The new metadata replay runs on the
host. No physical drives, assigned production identifier or flash writes.

Windows 11 exposed MOUNTWEAZLE and the CDC port on the same private
controller. The RAM volume had 9,216 bytes free out of 24,576. Exclusive
temporary files reserved all but two, one and zero 512-byte clusters in
turn. A separate 513-byte write with flush and readback succeeded with two
free. Windows reported disk full with one and zero. Removing only those
test files restored exactly 9,216 bytes every time. This models an editor's
space requirement. It does not establish GUI rollback behavior.

The probe and GW shared a hub. The first eject attempt failed. An ordinary
retry succeeded and Windows held the device for eject (problem 47). A
one-time administrator helper checked the exact hub and parent, the two
distinct port numbers and both connected device descriptors before asking
Windows to [cycle only the GW port](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/usbioctl/ni-usbioctl-ioctl_usb_hub_cycle_port).
Controller counters advanced from 2 to 4 resets and 1 to 2 configurations.
The original parent, COM5, H:, disk and partition GUIDs, 14 original files,
two hidden assets and free space matched. SWD was available afterward.
One observed reconnect supports repeating this test on the same topology.
It does not establish electrical isolation, loss of target power, physical
unplug behavior or continuous debugger connectivity. Never reset the hub.
Keep the data cable disconnected for SWD image changes and stock reset.

Thirteen CDC echo writes of 1–1,024 bytes each were interleaved with
write-through storage and a flush before each echo read. Both paths
matched all 3,170 bytes. The 102 ms host loop is not a sustained throughput
measurement. A subsequent 4 KiB long-name temporary file and BENCH.INI
edit passed readback. Eject returned 23 with veto 0, then 0 on retry.
No forced removal. After physical disconnection the probe recorded
180 completed reads of 2,252 blocks and zero OUT rejects. SWD captured
the RAM bank, reset to stock and independently verified stock operation.

Strict wide replay refused slot 20. Windows retained seven deleted test
entries at slots 12–18, placing the live alias at 27. A private offline
copy checked the seven known aliases after deletion, attributes, lengths
and cluster fields, verified the unallocated residual sectors byte for
byte against the known scratch patterns, then compacted the directory and
restored those free sectors from the pristine fixture. Existing replay
accepted generation 2, candidate 5 ms, active unchanged. General recovery
of deleted entries remains open. Never infer ownership from deletion alone.

Private evidence under the ignored abc830 session includes space.log,
after.log, postattempt.log, retry.log, replug.log, postcycle.log,
remounted.log, echo.log, live.log, clean-replay.py, stock.log and
stockpre.log. Keep raw captures and machine identifiers private.

## Private CDC trace during synthetic storage

2026-12-22 · #24–26, #27 · 47d5d2a. A separate private harness linked
the core console with a fixture-specific packet adapter and exposed its
internal methods in an isolated build copy. No change to the released API.
Code occupied 11,968 bytes from 0x20022000 below the 0x20026000 mailbox.
The console used reserved space at 0x20026400 below the stack guard.
ARM emulation measured a 1,212-byte stack watermark, not a hardware maximum.
All 16 loader scenarios passed. SRAM SHA-256
`6f2bd14be160ff5cd490be50e452adefac403b9a2dbc366256472e526684c206`.

After SWD readback, Windows matched the preceding device and volume checks.
A mixed-case FOLLOW TRACE split across two writes enabled live reporting.
Four 512-byte write-through blocks matched on readback. The host consumed
19 CommandAccepted records, STATS reported 19 observed and zero dropped,
and STOP acknowledged. The board reported zero OUT rejects. All six level
names were acknowledged. Reopening the port returned zero observed and
zero dropped. This tests command handling and one event source only.
Timing uses sampled USB frames, not persistent wall time. Sustained load,
live severity filtering, full adapter integration, interrupted transfers
and persistent journal behavior still need independent evidence.

Normal eject returned 23 then succeeded on retry. The operator removed
the USB cable. SWD verified the image and returned to stock. Independent
preflight passed. Private abc830/console logs include sim.log, mock.log,
load.log, attached.log, trace.log, obs.log, levels.log and stockpre.log.

## Low-space diagnostic capture replay

2026-12-22 · #26 · T-DIAG-04 · ADR-011 · MW-SEC-01.
Offline replay of the existing abc830/live.log capture (13,824 bytes)
found seven deleted scratch entries ahead of the saved file. These moved
its short entry from slot 20 to 27. The original strict projection
rejected this layout.

The test harness now checks that particular low-space and CDC overlap
history, including deleted aliases, attributes, lengths and allocation.
It regenerates ten sectors of residual test data, verifies the clusters
are free before and after, and normalizes only a copy for strict projection.
Unknown residuals or claimed clusters fail. No change to device permissions
or automatic activation. The Rust replay restored generation 2 with
a 5 ms head-settle candidate and unchanged active settings. See private
fix891/replay.log (15 dirty, 10 free). Arbitrary editor histories and
persistent recovery remain open.

## Guarded 16 KiB window · 2026-12-23 UTC

M1 #24/#25, MW-USB-01/03, MW-SEC-01. Development base `2468a88`.
The owner confirmed the isolated V4.1 bench. GW USB data and physical
drives stayed disconnected. External power and SWD remained connected.
No flash or option programming. The private controls stay outside Git.

The 8 KiB path remains available. The larger experiment borrows another
8 KiB of the stock stream ring only while stock is halted with DMA idle.
Keep exclusive ownership through reset. No concurrent Flux operation.

* Relink the previous read-only three-LUN control with RAM origin
  `0x20022000`, length 16 KiB, 512 vector bytes and 8,192 bytes of
  intentional linker padding before code. Compare all vectors and the
  remaining 5,732 bytes to the previous 6,244-byte control. Entry
  `0x200244B1` and MSP `0x20028000` stay fixed. This tests placement
  across the old boundary. It adds no new executable feature.
* Use a pinned flat image only. The ELF LOAD segment starts below the
  window. The logical limit is the mailbox at `0x20026000`, followed by
  the guard at `0x20027000`. The independent span table occupies
  `[0x20030000, 0x20031540)`. Verify offline with
  `python3 mountweazle/probes/usb-pma/check_sram_control.py private.sram spans.bin`.
  The checker pins both digests. It has no SWD transport.
* Cortex-M4 emulation passed for all three LUNs, with a 1,256-byte
  observed stack peak. Nineteen private loader simulations passed,
  including interruption, corrupt code and corrupt span readback.
  A separate offline check rejected 520 altered or out-of-range inputs.
* The stock preflight passed. The loader verified all 14,436 image bytes,
  span data, vector and guard before execution. With the qualified timer
  and interrupt isolation sequence, the SRAM heartbeat advanced without
  host traffic. A second full code comparison passed before reset.
  Stock vectors, running CPU, disabled debug and independent preflight
  passed. Private evidence is in the split1077 session under
  `split-adapter/next/guard` (pre, load, back and stock logs).

Only this padded control ran on target. A full 16 KiB fill passed in
emulation only. The integrated split link needs a separate startup,
resource review and hardware qualification.

## Guarded 96 KiB SRAM trial

2026-12-23 UTC, M1 #24/#25, Option A. Private V4.1, AT32F403ACCT7
mask 2, extended SRAM confirmed, stock 1.6. No general-purpose downloader.
The smaller control remains available. These are separate, pinned builds.

| Address range, end exclusive | Integrated use |
|---|---|
| 20000000–20008000 | Stock low memory, preserve including boot flag |
| 20008000–2000E000 | Relocated writable sections, BSS ends at 2000D608, sentinel at 2000DFFC |
| 2000E000–20026000 | 512 B vectors, code, constants and initializers, 98,304 B limit |
| 20026000–20026800 | Counters and sentinel at 200267FC |
| 20026800–20028000 | IRQ and thread stacks with separate 64 B paint guards, initial MSP 20028000 |
| 20028000–20038000 | Preserve upper 64 KiB, no integrated loader writes |

This uses the inactive stock stream ring while stock is halted. It cannot
coexist with Flux streaming. The full-window control relocates vectors,
keeps the earlier IRQ control code at 20024200, fills gaps with Thumb UDF
and uses its own guard at 20027000 and 5,440 B span table at 20030000.
Only the control needs that table. Its entire 96 KiB was written and
compared before launch and checked again before reset. Execution,
heartbeat, zero idle traffic, reset to stock and independent preflight
passed without a host connection. Padding exercises transfer boundaries,
not the execution of 96 KiB of instructions.

Run offline from the repository root with private artifacts available.

```sh
probe=mountweazle/probes/usb-pma
python3 -B "$probe/test_sram_window.py"
python3 -B "$probe/sram_window.py" control/private.sram control/spans.bin
python3 -B "$probe/sram_window.py" full/private.sram
```

The offline policy mirrors the private SWD adapter. It validates pins,
vector bounds and payload readback in memory. CI uses artificial bytes.
The live adapter, private USB identity, captures and images stay local.
A rebuild needs review and its own pin. Passing the offline check never
authorizes a halt, core register write, launch or flash operation.

For the isolated trial keep drives and GW USB disconnected, enable
jumpers open, independent power and three-wire SWD only. Require the
known stock CPU, memory option, clock, vectors, flash status, DMA and
interrupt state. Halt before transfer. Compare every planned word before
redirecting VTOR, quiesce Timer 5 and stock IRQ sources and recheck
pending state before release. Require healthy core, stack guards,
heartbeat, expanded PMA and IRQ20 alone before host attachment. Stop on
mismatch. For normal return require safe eject and confirmed cable removal,
image and guard verification, then stock reset, debug release and a fresh
stock check. Never blindly retry an interrupted loader.

### Launch address verification after relinking

During the #24 read-only BOT trial on the V4.1, the local loader
verified the new image but wrote the previous build's PC, 0x2000EA98.
The new Thumb vector was 0x2000EA55. Execution therefore began inside
the stack painting routine, skipping startup. The idle check stopped
the trial with no mailbox signature or heartbeat. The GW USB data cable
and all drives remained disconnected. After a cold restart, the stock
preflight passed and all 262,144 flash bytes matched both independent
stock 1.6 backups. This comparison cannot establish what ran before the
cold restart.

For every relink, compare the ELF launch symbol against the pinned
image's reset vector with its Thumb bit removed. Derive register 15
from that vector. After complete readback, independently compare VTOR,
the vector word read from SRAM and the halted PC immediately before
release. A comparison with the register assignment table alone cannot
detect a stale entry in that table. Reject any mismatch before release.
Apply this rule when generating a private loader. Do not reuse an older
adapter with a hand-entered PC.

The offline transfer now returns the derived PC. Window tests exercise
both addresses, the missing Thumb bit and stale readback. The private
adapter also rejected a simulated stale PC before release in its 22-case
suite. Public payload hashes and allowed memory ranges are unchanged.
