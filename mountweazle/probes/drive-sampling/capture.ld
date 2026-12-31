/* SPDX-License-Identifier: MIT */
ENTRY(capture)
MEMORY {
    code (rx) : ORIGIN = 0x20022000, LENGTH = 16K
}
SECTIONS {
    .text : {
        KEEP(*(.vectors))
        *(.text*) *(.rodata*)
        . = ALIGN(4);
    } > code
    .forbidden : { *(.data*) *(.bss*) *(COMMON) } > code
    ASSERT(SIZEOF(.forbidden) == 0, "unexpected writable sections")
    /DISCARD/ : { *(.comment) *(.ARM.attributes) }
}
