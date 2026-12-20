# AT32F4 resource budget

M0 evidence, 2026-12-12. Applies to the V4.1 development board and the AT32F4 stock tree at `e6396e9`. The project base is `9a012db`. Recompute the ELF rows for each build. Preserve separate ledgers for MCU SRAM, peripheral packet memory and eraseable flash. The [M0 assessment](M0_EXECUTION.md) identifies the work package, commands and open gates.

## Board identity and variants

| Basis | Finding | Limit |
|---|---|---|
| Saved Windows stock capture, read this session | Host Tools 1.23 reports V4.1, AT32F403A, 216 MHz, 224 KiB SRAM, 128 KiB buffer, full-speed USB and firmware 1.6. The USB-tree capture shows CDC control/data and 64-byte endpoints 81 IN, 02 OUT and 83 IN. | Evidence of the existing unit running 1.6. No evidence of running the 1.8 stock image, a Rust image, MSC or a particular flash density. |
| V4.1 assembly BOM, U2 | The comment says AT32F415. Order code C528437 identifies AT32F403ACGT7, a 1 MiB part. The saved observation agrees with the latter family. | The order code supports a design estimate. Confirm the installed suffix or density register before assigning additional flash. |
| 403A vendor limits | CC/CE/CG densities are 256/512/1024 KiB. The SRAM option selects 96 or 224 KiB and changes the zero-wait flash allocation. | Verify density, option bytes and flash bank characteristics separately. |
| Firmware-selected variants | `identify_mcu` reads density at `0x1ffff7e0`, series at `0x1ffff7f3` and, for 403/403A, the SRAM option. The two use USBD. The 415 uses DWC OTG, 32 KiB SRAM and stock 144 MHz; the family has 64–256 KiB flash. Bootloader clock defaults to 144 MHz; the 403A application configures 216 MHz. | The part ID definitions also list other MCUs. Only the three branches accepted by initialization are under consideration here. No secondary board qualification. |

The archived design ZIP is `GW_V41_231112.zip`, SHA-256 `5c90b2f05338f72f3948082da8077534ef31e5c0efcbd9654a4fe877c7acafde`, from wiki revision `a0231928126a6ecfecab7dacd7a0380a6f29413d`. The local capture digests are recorded in the private evidence bundle. The public record omits serials, USB topology and host identifiers. [Design files](https://github.com/keirf/greaseweazle/wiki/Design-Files#v41) · [U2 order code](https://www.lcsc.com/product-detail/Microcontroller-Units-MCUs-MPUs-SOCs_ARTERY-AT32F403ACGT7_C528437.html) · [Artery 403A datasheet, table 2](https://atkap.arterytek.com/download/DS/DS_AT32F403A_V2.04_EN.pdf#page=10) · [Artery 415 family](https://arterytek.com/en/product/AT32F415.jsp)

## Flash, memory and timing

| Budget, bytes unless indicated | Production | Debug | Evidence or use |
|---|---:|---:|---|
| Bootloader reservation / stock load | 16,384 / 9,488 | 16,384 / 11,156 | Measured load = text + initialized data. Boot begins at 0x08000000. |
| Application reservation / stock load | 49,152 / 16,108 | 49,152 / 17,724 | Application begins at 0x08004000, nominal end exclusive 0x08010000. |
| Mixed proof load / remaining linker space | 16,168 / 32,984 | 17,784 / 31,368 | Measured +60 flash, comprising +52 text and +8 ARM exception index. Footer and erase-page constraints below. |
| Stock and mixed app static SRAM through `_ebss` | 6,272 | 6,400 | Measured from 0x20000000, includes 4-byte reset word, data, alignment, both reserved stacks and BSS. Linker allows 32 KiB static RAM in this multi-MCU image. |
| Stack reservations, IRQ / thread | 512 / 1,024 | 512 / 1,024 | Map symbols and source. C wrapper uses 8 bytes and the Rust leaf saves 8, for 16 additional bytes on that call path. Worst-case nesting, fault handling and stack high-water remain unmeasured. |
| 224 KiB machine, stock flux ring / arithmetic remainder | 131,072 / 92,032 | 131,072 / 91,904 | Derived after static RAM and ring. No allocator or validated cache reservation covers this remainder. |
| 32 KiB machine, stock flux ring / arithmetic remainder | 16,384 / 10,112 | 16,384 / 9,984 | Same ELF and ring algorithm. One 18×512 decoded track alone consumes 9,216 bytes. Copies, metadata, DMA, scratch and safety margin must fit separately. |
| Persistent configuration, staging, journal, crash record, wear spare | 0 allocated | 0 allocated | Independent regions, erase geometry, update survival, power-cut recovery, erase latency and endurance/load budget require validation before M1 persistence work. |
| Cache, decoder workspace and new Rust queues | 0 allocated | 0 allocated | Native track payloads include 7,680 bytes for 15 sectors and 9,216 for 18. Budget overlapping lifetimes per mode before selecting a cache size. |

`floppy_mcu_init` on 403/403A can program option bytes and reset to extend SRAM. This behavior was inspected in source. No option byte was accessed. Stock assigns the largest power-of-two ring up to 128 KiB that fits after rounding the static high address up to KiB. The bootloader separately uses a 2,048-byte upload buffer at its own `u_buf`. The 128 KiB value in the Windows report is ordinary MCU buffer space. Peripheral packet memory has its own limits below. [Linker layout](../../../scripts/stm32.ld.S) · [MCU identification](../../../src/mcu/at32f4/stm32.c) · [Flux buffer allocation](../../../src/mcu/at32f4/floppy.c)

| Shared hardware | Stock allocation and constraint |
|---|---|
| Flux and DMA | TIM2 CH1 on PA15 captures RDATA through DMA1 channel 5. TIM2 CH3 on PA2 generates WDATA, with timer updates using DMA1 channel 2. Source sample clock is 72 MHz. The single shared 512×16-bit DMA ring plus indexes occupies 1,028 bytes in BSS. Quiesce timer requests and DMA before giving the engine or its buffer to another owner. |
| Timers and IRQ | SysTick supplies the timebase, TIM5/IRQ50 supplies the timer queue. On the PMA backend IRQ19 services double buffering. INDEX on PB10 uses EXTI/IRQ40. Encoded project priority levels are reset 0, index 2, timer 4, USB 6 (lower number preempts). Preserve polling responsiveness and these preemption relationships. |
| V4.1 GPIO | PB4 TRACK0, PB3 WP, PB8 DIR, PB6 STEP, PB7 WGATE, PB5 HEAD, PB15 connector pin 34. Pins 10/12/14/16 map to PA3/PB9/PA4/PA1. PC13–15 identify the board. Select, motor, polarity, change latch and shared FD-505 wiring require mechanism qualification. |
| USB software buffers in static SRAM | `usb_packet` 520 B. USBD RX/TX rings 136 B each. DWC RX control 68 B and common noncontrol array 2,176 B. The ELF includes both backends. These sizes are already in the static SRAM row. |
| CPU, latency, wear | One bounded eight-iteration checksum at initialization, no code added to the poll loop or ISRs by the proof. CPU utilization, maximum poll gap, DMA latency, host deadlines, erase/program stalls, flash cycles per day and motor spacing have no measured values. Record worst cases under load, projected writes/day against the identified part's endurance and pair stack marks with IRQ nesting before allocating production budgets. |

Source anchors include [drive map](../../../src/mcu/at32f4/board.c), [flux engine](../../../src/floppy.c), [timebase](../../../src/time.c), [timer queue](../../../src/timer.c) and [priorities](../../../inc/util.h).

## Flash update boundary

The linker and normal Python packer allow 48 KiB raw application and 16 KiB raw bootloader images. The host sends the selected entry **including its eight-byte footer**. The stock bootloader checks word alignment and remaining physical flash, then erases pages intersecting the transfer starting at 0x08004000. Its bound is the detected physical end. It has no MountWeazle persistence boundary. Stock uses 1 KiB pages when reported flash is at most 128 KiB and 2 KiB otherwise. The main firmware's separate bootloader-update path checks the received length against 16 KiB. [Linker](../../../src/target.ld.S) · [Packer](../../../scripts/mk_update.py) · [Updater](../../../src/fw_update.c) · [Official host entry extraction](https://github.com/keirf/greaseweazle/blob/a0ae343d7e2603b9f3fdc0149ef8e89de5399f58/src/greaseweazle/tools/update.py)

Offline packer cases accepted aligned raw sizes 49,144 and 49,152 and rejected 49,156 and 49,151. At the nominal maximum, the transfer is 49,160 bytes. Calculated on a 2 KiB-page device, the last touched page is [0x08010000, 0x08010800). A 64 KiB device cannot accept that whole transfer. The 16,384-byte bootloader case similarly produces a 16,392-byte transfer that the main firmware rejects. For a prospective protected region, check the **page-rounded end of the complete transfer** against its start for every approved update and recovery method. Factory DFU/full-image servicing has a separate erase policy. No part of unassigned flash has a demonstrated persistence guarantee. Preserve the stock bootloader and leave storage unassigned pending owner review.

## USB resource ledger

### AT32F403A USBFS packet memory

Logical byte offsets below are half-open. Common prefix for every row is BTABLE [0,64), EP0 IN [64,128), EP0 OUT [128,192). Eight entries × eight bytes reserve the table. The CPU window is sparse. Use 8-byte BTABLE alignment, even buffer addresses, 2-byte RX blocks through 62 bytes and 32-byte blocks above that. All OUT endpoints below use 64-byte packets. Stock encodes that size as 0x8400. The firmware uses the default 512-byte mapping. [Driver](../../../src/usb/hw_usbd_at32f4.c) · [Artery USBFS buffer table](https://static.chipdip.ru/lib/639/DOC046639644.pdf#page=405)

| Personality | Non-control addresses, banks and placement after byte 192 | Used / free |
|---|---|---:|
| Stock bootloader CDC | 81 interrupt IN 0 allocated, 02 OUT [192,256), 83 IN [256,320), one bank each | 320 / 192 |
| Stock application legacy CDC | 81 interrupt IN 0 allocated, 02 OUT [192,320), 83 IN [320,448), two 64-byte banks each | 448 / 64 |
| Standalone reference MSC or minimal BOT | 81 IN [192,256), 02 OUT [256,320), single bulk banks | 320 / 192 |
| Reverted full-speed legacy plus MSC | Stock legacy layout then 84 IN [448,512), 05 OUT [512,576). Fails default capacity even without notification storage. | 576 / −64 |
| Native MSC plus diagnostic CDC, 64-byte notification | 81 interrupt IN [192,256), 02 CDC OUT [256,320), 83 CDC IN [320,384), 84 MSC IN [384,448), 05 MSC OUT [448,512). Single banks. | 512 / 0 |
| Native candidate with a 16-byte notification | 81 interrupt IN [192,208), 02 CDC OUT [208,272), 83 CDC IN [272,336), 84 MSC IN [336,400), 05 MSC OUT [400,464). Advertise and allocate the same notification MPS. | 464 / 48 |

The saved tree shows stock advertises a 64-byte interrupt endpoint. Its zero allocation cannot service a real notification in a new design. The 16-byte IN proposal leaves room for a ten-byte CDC serial-state notification. Validate descriptors, interrupt scheduling and actual Windows use. A native/ref layout omitting notification storage occupies 448 bytes with single CDC banks. Jamie Craig reported flux failure with single buffering in legacy. Preserve double buffering for legacy and keep control/data on separate personalities. Native CDC throughput may be rate-limited; the required telemetry and independent fallback still need a working path.

The F403A manual permits an alternate buffer mapping (768/1,024/1,280 bytes with two/one/zero CAN controllers enabled). Assign **zero extra bytes** in the working budget until silicon revision, CAN configuration, remapping, reset and throughput are validated. F403 also selects the stock USBD driver; qualify its own manual/errata before reusing alternate-map limits. Rebuild the endpoint plan on bus reset, deconfiguration, repeated configuration and personality change. Check endpoint number/direction, bank non-overlap, bounds, HALT and ownership before enabling traffic.

### AT32F415 DWC OTG full speed

The AT32 code selects `PORT_FS`, `MAX_MPS=64`, four endpoint numbers 0–3. The stock FIFO partition is 320 32-bit words: shared RX [0,160), TX0 [160,200), TX1 [200,240), TX2 [240,280), TX3 [280,320). This is 640 B RX and 160 B per TX, 1,280 B allocated in the driver. There is no PMA descriptor table. Use the source allocation in words; confirm effective FIFO depth and revision on any 415 under test. [Driver](../../../src/usb/hw_dwc_otg.c) · [Target constants](../../../src/usb/hw_dwc_otg.h) · [Artery 415 reference manual](https://www.arterytek.com/download/RM/RM_AT32F415_V2.05_EN.pdf)

| Personality | Address allocation using that FIFO partition | Constraint |
|---|---|---|
| Legacy CDC | EP0 control IN/OUT; 81 notification IN, 02 bulk OUT, 83 bulk IN | One noncontrol OUT ring; upstream maps the double-buffer type to bulk on this backend. Validate actual legacy throughput separately. |
| Minimal MSC | EP0; 81 bulk IN, 02 bulk OUT | One noncontrol OUT ring. GET MAX LUN and additional LUNs share the same bulk pair. |
| Native composite candidate | EP0; 81 notification IN, 82/02 CDC bulk IN/OUT, 83/03 MSC bulk IN/OUT | Fits three nonzero IN numbers and two OUT directions on paper. The existing driver shares one software ring across all noncontrol OUT endpoints. Provide independently owned rings, direction-specific HALT/DATA0 and reset handling first. EP4/5 from the PMA plan cannot be used unchanged. |

### Host and personality gates

One BOT interface can route two physical units and a configurable diagnostic LUN without extra endpoints per LUN. A three-LUN candidate returns highest LUN 2 and serializes CBW/data/CSW, with independent sense, UNIT ATTENTION, removal and identity state. A UFI floppy subclass applies to the interface. The Windows behavior of a mixed removable-floppy/fixed diagnostic LUN set and letter policy is unknown. Evaluate a separate MSC interface only with a new endpoint and SRAM budget. Use sparse synthetic sectors and test diagnostics, logging, config, fallback and live file submission before identity. Compare UFI 08/04/50 with transparent SCSI and the TEAC oracle on Windows 11. Verify real driver binding, A/B availability, per-LUN tooling and safe-release behavior with authorized identifiers. A personality transition must drain accepted work, confirm host release, invalidate generations and recover enumeration. Keep raw legacy traffic free of telemetry. [USB and host procedure](../USB_HOST.md) · [External implementation assessment](../EXTERNAL_UFI_REVIEW.md)

The [expanded PMA feasibility record](USB_PMA.md) pins Artery RM 2.06, revision-specific errata, BSP examples, A–G allocations, isolated build deltas and the bench protocol. The qualified allocation remains unchanged pending board measurements.

The [offline update-envelope comparison](FLASH_UPDATE_ENVELOPE.md) measures six archived transfers and evaluates two candidate persistence boundaries.
