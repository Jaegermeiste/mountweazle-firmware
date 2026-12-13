# M0 stock update erase envelope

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

Prefer the second boundary for **planning normal packaged updates**, subject to confirmed device geometry. Keep actual storage unassigned until the owner resolves installed density, supported recovery channels, enforceable bounds and backup/restore or explicit loss policy. Neither candidate guarantees retention on mass erase. An existing package marking/photo or sanitized density observation can narrow the geometry without changing hardware. Any new read on a device needs authorization. Wear, power-loss recovery and physical update qualification remain outstanding. Host tooling adds zero firmware bytes.
