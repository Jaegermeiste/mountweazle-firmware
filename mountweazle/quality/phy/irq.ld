/* SPDX-License-Identifier: MIT */
/* Stack sizes and guard intervals from journal-sram/stack_profile.py.
   The synthetic harness initializes the fixture on a distinct stack. */
_thread_guard = 0x2000c000;
_thread_stackbottom = 0x2000c040;
_thread_stacktop = 0x2000d040;
_irq_guard = 0x2000d040;
_irq_stackbottom = 0x2000d080;
_irq_stacktop = 0x2000d480;
EXTERN(mw_split_tick mw_split_irq mw_split_poll mw_split_idle mw_split_bus_reset)
_scheduled_arena_peak = 0x2000a010;
_scheduled_irq_token = 0x2000a014;
_boot_top = 0x20008000;
ASSERT(_boot_top <= _scheduled_arena_peak, "boot stack overlaps scheduler")
ASSERT(_scheduled_irq_token + 4 <= _thread_guard, "mailbox overlaps guard")
ASSERT(_thread_stacktop == _irq_guard, "split stack gap")

/* Model the 128 KiB application interval after the 16 KiB bootloader.
   Reserve the last word for the direct-call return sentinel. */
ENTRY(board_reset)
MEMORY { CODE (rx) : ORIGIN = 0x08004000, LENGTH = 128K - 4 }
SECTIONS {
  .vectors : { _vectors = .; KEEP(*(.vectors)) } > CODE
  ASSERT(ADDR(.vectors) == ORIGIN(CODE) && SIZEOF(.vectors) == 512, "invalid vectors")
  .text : { *(.text .text.*) *(.rodata .rodata.*) } > CODE
  .data : { *(.data .data.* .bss .bss.* COMMON) } > CODE
  ASSERT(SIZEOF(.data) == 0, "unexpected static data")
  /DISCARD/ : { *(.ARM.exidx* .ARM.extab*) }
}
