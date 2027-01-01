/* SPDX-License-Identifier: MIT */
/* No writable globals or peripheral addresses in this offline image. */
ENTRY(matrix_entry)
MEMORY { CODE (rx) : ORIGIN = 0x08000000, LENGTH = 128K - 4 }
SECTIONS {
  .text : { *(.text .text.*) *(.rodata .rodata.*) } > CODE
  .data : { *(.data .data.* .bss .bss.* COMMON) } > CODE
  ASSERT(SIZEOF(.data) == 0, "unexpected static data")
  /DISCARD/ : { *(.ARM.exidx* .ARM.extab*) }
}
