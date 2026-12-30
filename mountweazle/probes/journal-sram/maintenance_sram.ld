/* SPDX-License-Identifier: MIT */
/* Emulator-only, with a read-only executable mapping and separate data. */
ENTRY(maintenance_reset)
PHDRS {
    code PT_LOAD FLAGS(5);
    data PT_LOAD FLAGS(6);
}
SECTIONS {
    . = 0x20000200;
    .text : {
        _journal_start = .;
        KEEP(*(.journal_vectors))
        _code_start = .;
        *(.journal_window) *(.text*)
        _code_end = .;
        *(.rodata*)
    } :code
    .ARM.exidx : { *(.ARM.exidx*) } :code
    ASSERT(_code_start == 0x20000400, "wrong vector span")
    ASSERT(. <= 0x20006000, "maintenance code overflow")

    /* Data is loaded in place. Keep all uninitialized storage below the request. */
    . = 0x20006000;
    .data : { _sdat = .; *(.data*) . = ALIGN(4); _edat = .; } :data
    .mw_retained (NOLOAD) : { *(.mw_retained*) } :data
    .bss (NOLOAD) : {
        _sbss = .;
        *(.bss*) *(COMMON)
        . = ALIGN(8);
        mw_log_storage = .;
        . += 6656;
        _ebss = .;
    } :data
    ASSERT(_ebss <= 0x20009000, "maintenance state overlaps mailbox")

    /* Mailbox and consumed request occupy three pages before the 55-page
       simulated store. Leave one inaccessible page below the stack. */
    _thread_stackbottom = 0x20027000;
    _thread_stacktop    = 0x20028000;
    mw_split_buffers    = 0x20030000;
    mw_split_buffer_end = 0x20033820;
}
