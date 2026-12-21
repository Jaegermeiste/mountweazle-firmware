# AT32F403A USBFS packet memory feasibility

M0 investigation EXP-19, 2026-12-12. Checkout `mountweazle-dev@6f91b83`; stock build baseline `e6396e9`. **512 bytes is the reset mapping, not the silicon maximum.** Raising the allocation limit alone would leave both stock CPU pointers in the wrong window. All three expanded budgets below are design limits. At M0, only stock build equivalence, host arithmetic and compilation of the isolated probe had been verified. No peripheral, timing or Windows measurements were available at M0.

M1 [physical pattern tests](STOCK_BENCH.md#qualified-sram-handoff-and-packet-memory) passed for 512 and 1,280 logical bytes on one V4.1 with USB held in reset and both CAN clocks off. Keep the production default unchanged pending live USB tests. The intermediate capacities remain unmeasured.

[Disconnected endpoint rehearsal](STOCK_BENCH.md#disconnected-usb-endpoint-rehearsal) passed C → E → C register and buffer-table readback with USB out of reset and addressing disabled. USB transactions remain untested.

## Primary evidence and applicability

| Source observation | Engineering consequence |
|---|---|
| Artery RM 2.06 p.49, p.73 and §24.3.3 table 24-1. CRM_MISC1 at CRM+0x30 bit 24 defaults to zero. | At zero the base is 0x40006000 and the logical capacity is 512 regardless of CAN. At one, use 0x40007800. With both CAN enabled the last CPU window byte is 0x40007DFF (768 logical bytes), with one 0x40007FFF (1024), with neither 0x400081FF (1280). The general memory map extends to 0x400083FF. Never infer additional usable bytes from that larger reservation. |
| §24.3.3–4 describes a 32-bit APB aperture to 16-bit memory. | Each logical halfword occupies the low half of a 4-byte CPU slot. CPU slot address = base + 2 × even logical byte offset. Endpoint address fields and BTABLE offsets remain logical bytes. Final 1280-byte bank slot starts at 0x400081FC. Upstream uses aligned volatile word loads/stores. BSP uses volatile halfword accesses with a skipped halfword between slots. Neither supports dense byte copying to PMA. |
| Artery BSP v2.2.3 `at32f403a_407_usb.c:usb_usbbufs_enable` changes both software base and CRM bit. `usbd_core.c` calls it before device initialization under USB_BUFFER_SIZE_EX. The F403A composite_vcp_msc example ships with this define commented out. | Corroborates selection and shows a vendor composite example. Its endpoint, traffic and application contract differs from Greaseweazle flux streaming. No vendor code copied. |
| ES0002 2.0.17 covers B and C. At 0x1FFFF7F1 bits 6:4, B=1 and C=2. Historical 2.0.10 §1.13 records broadcast-hub enumeration and address/IN endpoint defects fixed in B. Current §1.8.4 warns about UID reads during zero-wait flash erase. | Qualify the installed mask and compare package markings; read UID fields outside flash operations. Avoid logging the unique serial. Neither sheet establishes sustained double-buffer throughput. Do not extrapolate to A or AT32F403. |
| V4.1 U2 BOM comment says F415 while the order code C528437 identifies F403ACGT7. A previously saved running-board report identifies F403A, 216 MHz and 224 KiB SRAM. | Strong family evidence; installed mask still unknown. F403 also selects USBD, F415 selects DWC OTG with independent FIFOs. F407/407A manual coverage alone adds no target. STM32 F1/F7 remain separate. |
| RM table describes enabled CAN controllers; BSP describes the same maxima but sets no explicit size field. USBFS §24.4 shares IRQ19/20 with CAN1 unless remapped. | Two independent questions remain: whether APB clock gating alone controls arbitration and when a changed CAN state takes effect. No transition with live packets is justified. Probe admits only both clocks off, unchanged throughout use. Treat any future CAN enable as requiring quiesce, recomputation and IRQ review. |

FAQ0088 v2.0.0 independently describes the alternate USB interrupt mapping for simultaneous CAN use. It gives no clock-only PMA resize guarantee. [Artery FAQ0088](https://www.arterytek.com/download/FAQ/FAQ0088_How_to_use_USB_and_CAN_simultaneously_EN_V2.0.0.pdf)

Retrieve the exact documents using the [pinned manifest](reference-manifest.json). [Manufacturer manual](https://www.arterychip.com/download/RM/RM_AT32F403A_407_EN_V2.06.pdf) · [Historical errata](https://www.arterychip.com/download/Errata/ES0002_AT32F403A_407_Errata_Sheet_EN_V2.0.10.pdf) · [Artery library and examples](https://github.com/ArteryTek/AT32F403A_407_Firmware_Library/tree/ff2e35beda7d96421754dc7c990cc53cd9e50fc9)

## Stock driver and handoff

- `f1_regs.h` fixes USB_BUF_BASE at 0x40006000. `hw_usbd.h` constructs constant table and packet pointers from that base. `at32/f4_regs.h` exposes RCC_MISC but defines only HSI_NODIV there. AT32 startup sets APB1 enables to zero; no CAN1/2 enable or bit-24 selection was found on the boot or app path. USB initialization enables its APB1 clock and releases power-down/reset. Deinit gates that clock. USB bus reset and MCU reset have different scopes.
- Eight endpoint registers, one type and endpoint address per register. A double-buffered bulk direction takes both halves of its descriptor row; EP0 uses control TX and RX and cannot double-buffer. Driver indexes by endpoint number, so composite plans use distinct register numbers for noncontrol directions. BTABLE reset offset zero, 8-byte alignment, four halfwords per row; fixed reservation 64 logical bytes (128 CPU address bytes). Six used rows still reserve eight.
- The stock reset handler clears software endpoint state, pending address and EP0 work, sets the bump cursor to 64 and configures EP0. It relies on reset BTABLE. SET_CONFIGURATION calls the CDC handler again without reclaiming noncontrol allocations or distinguishing configuration zero. A repeat can overflow even the stock layout. No capacity, overlap or general size-alignment check precedes descriptor writes. PMAOVR reporting occurs after a controller condition and cannot enforce allocator bounds.
- Stock descriptors advertise 64-byte interrupt IN, with zero bytes reserved because it sends no notifications. OUT sizing is hardwired to 0x8400. Both double-buffered transfer loops copy 32 halfwords per packet. IRQ19 and per-endpoint counters bridge a **single pair** of software rings, 2 × (64-byte data + 4-byte count) per direction. Two double-buffered INs or OUTs would index the same storage. `stall` manipulates TX; a BOT implementation needs direction-aware HALT, CLEAR_FEATURE/DATA0 and both reset paths. Rate limiting CDC does not fix ring aliasing.
- ROM handoff is not assumed. `fw_update.c:main` can jump to the app stack/PC before starting the bootloader USB controller. Update/legacy transitions call USB deinit and system reset. App identifies the MCU and initializes peripherals before USB. Retain the original bootloader on both production and debug paths; test power-on, warm reset, updater entry/return and cable reset separately.
- Production integration would require capability selection keyed by silicon and clocks, consistent base for table **and** all polling/IRQ payload accesses, a validated configuration-wide plan, and controlled deconfiguration/reconfiguration. Freeze/mask interrupts, quiesce endpoints, cancel class jobs, restore toggles, address and queues, then enable the validated layout. Generalize packet-size encoding and copy lengths before a reduced-MPS configuration. For composite, add descriptor/class request routing, independent queue ownership, BOT recovery and host/drive arbitration. Keep family-specific backends.

[USBD driver](../../../src/usb/hw_usbd_at32f4.c) · [MMIO definitions](../../../src/usb/hw_usbd.h) · [core](../../../src/usb/core.c) · [CDC configuration](../../../src/usb/cdc_acm.c) · [descriptors](../../../src/usb/config.c) · [clock and identification](../../../src/mcu/at32f4/stm32.c) · [bootloader](../../../src/fw_update.c)

## Reconstructing the external composite

At parent `ef878d1` of Jamie Craig's revert `27cf1ae`, SET_CONFIGURATION opens CDC before MSC. Table and EP0 consume [0,192). Notification 81 has size zero. Composite explicitly selects single CDC banks: 02 [192,256), 83 [256,320), MSC 84 [320,384), 05 [384,448). **448 used; 64 free.** Substituting double CDC gives 02 [192,320), 83 [320,448), 84 [448,512), 05 [512,576): the first invalid bank is MSC OUT. The double-CDC variant is reconstructed from the reported trial; the checked-in parent implements the single-CDC variant. The current reviewed tip is d77345f. The code and revert give no evidence of selecting USBBUFS, changing the base, or testing expanded memory. Private experiments are unknown.

The revert reports single-buffer flux overflow/underflow and double-buffer MSC bus resets. Expansion covers that 64-byte address deficit. It cannot restore packets lost to host scheduling, excessive IRQ latency, unserviced foreground work, shared queues or competing drive commands. These causes require distinct counters and controlled tests. [Revert and author report](https://github.com/jamesacraig/greaseweazle-firmware/commit/27cf1ae4c0750fb4671ea8dfd70b45014bd67b77) · [Original assessment](../EXTERNAL_UFI_REVIEW.md)

## Endpoint layouts

Logical byte offsets below. Every row starts with table [0,64), EP0 control 80 IN [64,128) and 00 OUT [128,192), MPS 64 each. For noncontrol endpoints, cells give **start / MPS × banks**. Columns specify direction and type. Notification 16 is a proposed descriptor change that fits a 10-byte serial-state message. All example starts are even and sizes need zero rounding padding. RX encoding uses ceiling(MPS/2) two-byte blocks through 62, then ceiling(MPS/32) 32-byte blocks encoded as blocks minus one. OUT 16 = 0x2000, OUT 64 = 0x8400. Extra LUNs share the same BOT pipe.

| Candidate | 81 interrupt IN | 02 CDC bulk OUT | 83 CDC bulk IN | 84 MSC bulk IN | 05 MSC bulk OUT | Used | Free at 512 / 768 / 1024 / 1280 |
|---|---|---|---|---|---|---:|---|
| A stock app | unsent, advertised 64 | 192/64×2 | 320/64×2 | — | — |448|64 / 320 / 576 / 832|
| B MSC, floppy LUNs + diagnostic LUN | — | — | — |192/64×1|256/64×1|320|192 / 448 / 704 / 960|
| C diagnostic CDC + MSC |192/16×1|208/64×1|272/64×1|336/64×1|400/64×1|464|48 / 304 / 560 / 816|
| D double CDC + single MSC |192/16×1|208/64×2|336/64×2|464/64×1|528/64×1|592|−80 / 176 / 432 / 688|
| E double CDC + double MSC |192/16×1|208/64×2|336/64×2|464/64×2|592/64×2|720|−208 / 48 / 304 / 560|
| F separate personalities | A in legacy; B or C in native | | | | |448 / 320 or 464|Per active row; never sum|
| G double CDC + reduced MSC |192/16×1|208/64×2|336/64×2|464/16×1|480/16×1|496|16 / 272 / 528 / 784|

B can renumber the standalone pair to 81 IN and 02 OUT. With an actual 64-byte notification instead of 16, add 48 to C/D/E/G and shift following offsets by 48. E then fills 768 exactly. G with MPS 32 instead of 16 uses 528 and misses the default pool by 16. Stock bootloader uses 320 with single CDC banks and unsent notification.

| Candidate | Ordinary SRAM allowance and expected performance | Driver and Windows implications |
|---|---|---|
| A | Existing RX/TX rings total 272 B in static SRAM; baseline flux reference. | Existing CDC identity. Measure sustained flux and timing against stock. |
| B | Example staging allowance: one 512-byte synthetic sector, 31-byte CBW, 13-byte CSW (556 B if distinct), plus per-LUN sense/generation and BOT state. No measured MSC implementation size. | Implement BOT and LUN routing. Probe USBSTOR, GET_MAX_LUN and independent media status. No evidence of floppy classification or drive letters. |
| C | B plus bounded CDC telemetry queue. Candidate one 64-byte packet each way adds 128 B plus indices. Single banks allow NAK gaps; prioritize EP0/BOT. | Implement diagnostics, independent class reset and IAD/union routing; verify Usbccgp, Usbser and USBSTOR binding without custom INF. |
| D | A rings plus B staging and class queues. Full-speed bus and IRQ time shared; double buffering can reduce NAK gaps without guaranteeing flux rate. | Same composite binding tests as C plus GW tool discovery and cancellation. Only one owner can address a mechanism. |
| E | D plus independent MSC double-buffer rings (another 272 B at stock depth); account concurrent class metadata and high-water. | Per-function rings and HP IRQ arbitration prerequisite. Capture latency, ring starvation and HALT/toggle reset under both functions. |
| F | Can overlay mutually exclusive mode storage after cancellation; reserve maximum live set plus common handoff state. Peak USB traffic is isolated. | Disconnect/re-enumerate with validated identifiers, host safe release and generation invalidation. Test Windows handle teardown, port identity and rediscovery. |
| G | D staging still required. Four 16-byte transactions per 64 bytes of payload, increasing service and bus overhead. | Correct descriptor MPS, packetization, RX count, residue and ZLP handling. Windows full-speed bulk compatibility and realistic command timeouts need tests. |

The SRAM examples exclude the flux ring, stacks, DMA, track buffers and diagnostics filesystem. Separate budgets must fit concurrently before promoting a layout. No measured rate, jitter, CPU margin or Windows classification is claimed.

## Isolated build and host evidence

The [probe](../../../mountweazle/probes/usb-pma/build.sh) exports the pinned checkout to a new directory. Only its expanded export applies the [integration patch](../../../mountweazle/probes/usb-pma/integration.patch); the selector is MW_PMA=expanded, AT32F4 application only. Build from the repository root:

```sh
cc -std=c11 -Wall -Wextra -Werror -fsanitize=undefined mountweazle/probes/usb-pma/test_layout.c -o /tmp/mw-pma-test
/tmp/mw-pma-test
bash mountweazle/probes/usb-pma/build.sh /tmp/mw-pma-new
```

The probe pins the default map for other processors and leaves the bootloader unpatched at compile time. B/C plus both CAN clocks off selects relocation; an unmatched revision or clock precondition retains stock behavior. Before enumeration it holds the controller in reset, checks USBBUFS readback and writes then reads distinct halfword patterns across all 1280 logical bytes. A mismatch stops with the controller held in reset. The probe clears the table and reserves [64,192) for EP0, deliberately leaves [192,512) unused, places 81 at 512, 02 at 576/640 and 83 at 704/768; end exclusive 832. Both MMIO pointers relocate. Configuration 0 disables noncontrol endpoints, 1 reuses fixed validated slots; invalid requests stall. Quiesce and class reset run under IRQ masking. A bus reset restarts EP0; deinit asserts reset before restoring the map. This exercises live CDC placement above 511 in the **built image**. No code path above was executed on silicon.

The [shared allocator](../../../mountweazle/probes/usb-pma/layout.h) rejects exhausted or odd cursors, table intrusion, duplicate register use, unsupported sizes or bank counts before advancing. Monotone aligned reservations prevent aliasing; the device pattern checks physical aliasing separately. Host tests passed for 1–64 byte RX sizes, duplicate EPs, exact boundaries, four capacities and A–G. The test is arithmetic only. IRQ state races and USB reset remain bench gates.

| ELF text / data / BSS, bytes | Stock | Expanded probe |
|---|---|---|
| Production app | 16056 / 52 / 6220 | 16852 / 60 / 6276 |
| Debug app | 17672 / 52 / 6348 | 18468 / 60 / 6404 |
| Production bootloader | 9444 / 44 / 4504 | same |
| Debug bootloader | 11112 / 44 / 4632 | same |

ARM GCC 14.2.1; four Make targets exited 0 with zero compiler/linker warnings. App load increases 804 B and static data+BSS increases 64 B in each level. All 16 stock distributables (BIN/HEX/UPD/DFU), plus both probe bootloaders in all four formats, match the [M0 manifest](M0_STOCK_SHA256SUMS.txt). ELF debug metadata is path dependent. Expanded application BIN SHA-256: prod `0f8e4b632385e93c6970b2c781d4f4fddc39c0125387bf7d2613d733761315a5`, debug `5d5ea352af1a0862bd8cd2cd76fea5e8775e0602fe4f93d2a24fc463e3ee3be0`. Four logs, sizes and 40 artifact hashes retained locally in `docs/mountweazle/.session/pma-evidence/`.

## Bench procedure awaiting authorization

1. Identify V4.1 PCB, U2 suffix/marking, revision bits, flash density, SRAM option, APB clocks and recoverable bootloader. Record sanitized evidence. Start with drives disconnected, no inserted media, approved USB identifiers, recovery and power removal available. Review stock `floppy_init` option-byte behavior **before** running a stock-derived image; use a USB-only fixture if current options would trigger programming. No option-byte change is authorized here.
2. Offline from host transfers, record CRM/APB enable/reset and both base selections across power-on, application handoff and deinit. Use a quiescent scratch layout, compare address-dependent patterns across the entire permitted pool, sentinels on each bank and BTABLE, last valid halfword and alias checks back to low slots. Reject a one-byte over-allocation in software; do not probe beyond the mapped range. On a separate isolated fixture test zero/one/two CAN enabled, clock-only versus controller-enabled states; keep allocation at the minimum during transitions. Never disturb active CAN traffic.
3. Enumerate control-only then CDC with lower/upper banks. Capture descriptors and EP0 SET_ADDRESS, GET_DESCRIPTOR, configuration 0/1/repeat/invalid, HALT, bus reset in flight, disconnect and reconnect. Verify base, BTABLE, data toggles and stale queues after every event. Test direct ports and hubs. Record failures with register snapshots, lengths and counters.
4. Substitute a loopback application for the stock flux protocol. Run sequenced payloads with checksums, short packets, ZLPs and backpressure for both CDC directions. Sweep rates to saturation; report throughput, dropped/duplicate packets, NAKs, IRQ maximum latency, EP0 deadlines, ring high-water, PMAOVR and reset counts. Compare same host, cable and workloads with stock and reduced MPS.
5. Use synthetic/RAM-backed BOT sectors only. Run B then C then D/E where ring ownership exists. Verify GET_MAX_LUN and per-LUN patterns/sense, BOT direction/residue, HALT, reset recovery, concurrent diagnostics and host unplug/reconnect. On Windows 11 capture descriptors, IAD/union, parent/child drivers, class/subclass/protocol, LUN visibility and GW tool discovery. Advance from diagnostics to synthetic floppy identity only after the ADR-004 gate. Record actual assignments separately.
6. Exercise forced cancellation, slow host, IRQ starvation and denial of raw access while native owns synthetic media. Verify safe release, queue drain, no stale/replayed command or double owner and re-enumeration of F. Under **separate media authorization** repeat legacy read-only flux throughput against stock with known expendable fixtures; investigate any mismatch in counts, timing or decoded sectors. Physical writes and release qualification have independent gates.

Start with C and F; consider D only as a transport experiment with exclusive ownership. Defer E until independent rings and measured latency justify it. Keep G as a measured tradeoff. Capacity alone grants no basis to change ADR-001/003/004/011 or to close MW-HW-03, MW-ENG-06, MW-USB-01/02/03/05, MW-LEG-01/03 or MW-TST-01. No ratified ADR fixes 512 bytes. Promoting a production personality, changing ownership policy, public identifier allocation and device testing need their respective approvals. [M0 resource investigation](https://github.com/Jaegermeiste/mountweazle-firmware/issues/21) · [M1 personality validation](https://github.com/Jaegermeiste/mountweazle-firmware/issues/25)
