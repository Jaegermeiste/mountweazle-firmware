# Upstream source investigation guide

The [M0 execution record](engineering/M0_EXECUTION.md) and [resource budget](engineering/M0_RESOURCE_BUDGET.md) give the checked results for the investigation areas below, including the distinct packer and bootloader bounds. Use those measured and source-backed results when assessing earlier provisional figures.

The validated firmware 1.8 baseline is `e6396e9ca5fa8b58b8bfbb76805443cc215c339c` on `mountweazle-dev`. Its tree matches the locally recorded `upstream/master`. Tag `v1.6` (`c839984`) is an ancestor. Use the [stock build evidence](engineering/M0_STOCK_BUILD.md) for build results and keep the official host tools repository as the protocol oracle. The source inventory and hardware constraints below still require review.

| Source area (verify path at baseline) | Investigation |
|---|---|
| `Makefile`, `Rules.mk` | MCU targets, C flags (previously GNU99, -Os, -nostdlib, cortex-m4 soft float), packaging, toolchain integration |
| `src/main.c` | Cooperative usb_process/floppy_process loop, startup, watchdog, scheduler insertion |
| `src/floppy.c` | Legacy parser mixed with drive logic; command inventory, motor/seek/home timing, async flux operations, noclick/change handling, safety gate |
| `src/mcu/at32f4/floppy.c` | Timer2 capture/PWM DMA channels, GPIO/drive signals, pin34 mapping; retain timing-critical implementation |
| `src/mcu/at32f4/stm32.c` | Clock, flash size detection, SRAM configuration, reset/board capability |
| `src/usb/core.c`, `src/usb/config.c`, `src/usb/defs.h`, `inc/usb.h`, USB Makefile | CDC-specific class dispatch, descriptors, EP primitives and composite limits; minimal generalization |
| `src/target.ld.S`, linker scripts, startup | Boot/app addresses, memory boundaries and dynamic flux buffer allocation; Rust section integration |
| `scripts/mk_update.py`, bootloader source | Image size/checksum/model/version acceptance and flash erase ranges, recovery; verify both builder and bootloader limit |
| Host tools repo | Exact upstream protocol commands/parameters, update compatibility, fixtures and behavior |

Prior working figures requiring confirmation at pinned revision and physical board: AT32F403A Cortex-M4 at 216 MHz, configured SRAM 224 KiB, upstream app limit 48 KiB at 0x08004000 with 16 KiB bootloader, `u_buf` up to 128 KiB dependent on remaining SRAM. Actual flash capacity may vary; do not allocate beyond verified usable flash. 48 KiB update cap may be enforced by packer AND bootloader; simply editing one limit is not safe. Persistent regions must survive updates by verified layout/erase contract; stock update may erase them, document/export if needed. Link map and runtime capacity first; no bootloader modification without owner authorization and proven recovery. Previous source observations: fixed motor delay around 750 ms, home limit 256, asynchronous raw flux DMA, pin34 PB15 and Timer2 CH1 capture/CH3 PWM on AT32F4. These are hypotheses to confirm; no hardcoded copied register assumptions. Track payload sizes: 18×512=9216, 15×512=7680, plus codec/flux overhead; synthetic full disk much larger than SRAM. Measure actual SRAM/flash overhead for Rust.

Deliver M0 source inventory with file/line/commit references, exact build flags and command, official update validation, memory and endpoint table, safety-critical call sites and command coverage. Keep stock target independent. Do not globally reformat inherited files; changes narrow and documented.
