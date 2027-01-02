/* SPDX-License-Identifier: MIT */
/* Stack sizes and guard intervals from journal-sram/stack_profile.py.
   The synthetic harness initializes the fixture on a distinct stack. */
_ram = DEFINED(mw_ram);
_control = _ram ? 0x20026000 : 0x2000a000;
_fixture = _ram ? 0x20028000 : 0x20010000;
_entry_stack = _ram ? 0x20028000 : 0x20008000;
_boot_bottom = _ram ? 0x20030040 : 0x20000000;
_boot_top = _ram ? 0x20034040 : 0x20008000;
_thread_guard = _ram ? 0x20035000 : 0x2000c000;
_thread_stackbottom = _thread_guard + 64;
_thread_stacktop = _thread_stackbottom + 4096;
_irq_guard = _thread_stacktop;
_irq_stackbottom = _irq_guard + 64;
_irq_stacktop = _irq_stackbottom + 1024;
_bot_trace = _control + 80;
ASSERT(_bot_trace + 128 <= _thread_guard, "BOT trace overlaps guard")
ASSERT(!_ram || _bot_trace + 128 <= _fixture, "BOT trace overlaps fixture")
_timer = _control + 32;
_ep0_trace = _timer + 12;
_scheduled_arena_peak = _control + 16;
_scheduled_irq_token = _control + 20;
EXTERN(mw_split_tick mw_split_irq mw_split_poll mw_split_idle mw_split_bus_reset)

ASSERT(_ep0_trace + 32 <= _thread_guard, "mailbox overlaps guard")
ASSERT(_boot_top <= _thread_guard, "boot stack overlaps thread guard")
ASSERT(_ram || (_boot_top <= _control && _irq_stacktop <= _fixture), "application overlap")
ASSERT(!_ram || (_ep0_trace + 32 <= _fixture && _fixture + 32K + 64 <= _boot_bottom), "SRAM overlap")
ASSERT(_irq_stacktop <= 0x20038000 && _fixture + 32K <= 0x20038000, "SRAM overflow")

/* The direct-call sentinel occupies the final application word.
   The SRAM replay gets exactly the existing 96 KiB upload window. */
ENTRY(board_reset)
MEMORY {
  CODE (rx) : ORIGIN = _ram ? 0x2000e000 : 0x08004000, LENGTH = _ram ? 96K : 128K - 4
}
ASSERT(!_ram || ORIGIN(CODE) + LENGTH(CODE) == _control, "invalid SRAM window")
SECTIONS {
  .vectors : { _vectors = .; KEEP(*(.vectors)) } > CODE
  ASSERT(ADDR(.vectors) == ORIGIN(CODE) && SIZEOF(.vectors) == 512, "invalid vectors")
  .text : { _code_start = .; *(.text .text.*) _code_end = .; *(.rodata .rodata.*) . = ALIGN(4); } > CODE
  .data : { *(.data .data.* .bss .bss.* COMMON) } > CODE
  ASSERT(SIZEOF(.data) == 0, "unexpected static data")
  /DISCARD/ : { *(.ARM.exidx* .ARM.extab*) }
}
