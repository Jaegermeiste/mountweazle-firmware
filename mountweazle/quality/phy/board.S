/* SPDX-License-Identifier: MIT
 * Cortex-M4 replay only. Vector table starts at the virtual image base.
 * The scheduler and all jobs remain synthetic. No physical entry point. */
.syntax unified
.thumb
.section .vectors,"a",%progbits
.word _entry_stack, board_reset
.rept 34
.word board_stop
.endr
.word board_usb
.rept 91
.word board_stop
.endr

.section .text.board,"ax",%progbits
.global board_stop, board_reset, board_usb, board_loop, board_result
.thumb_func
board_stop:
    cpsid i
    bkpt #1
    b board_stop

.thumb_func
board_usb:
    ldr r0, =0x40005c00
    b mw_split_irq

.thumb_func
board_reset:
    cpsid i
    /* Leave the loader entry stack before the first call or spill. */
    ldr r0, =_boot_top
    msr msp, r0
    isb
    bl board_start
    cmp r0, #0
    beq board_stop
    mov r4, r0
    ldr r5, =_control + 8
    ldr r5, [r5]
    ldr r6, =0x40006000
    ldr r7, =0x40005c00
    /* No live boot frames. Use PSP in privileged thread mode, MSP in IRQ. */
    ldr r0, =_thread_stacktop
    msr psp, r0
    ldr r0, =_irq_stacktop
    msr msp, r0
    movs r0, #2
    msr control, r0
    isb
    movs r0, #0
    mov r8, r0
    bl board_enable
    cbz r0, board_stop_local
    cpsie i
    isb
board_loop:
#ifdef MW_TIMED_SRAM
    bl board_time
    cbnz r0, poll
    cpsid i
    bl board_time_stop
    b board_stop
poll:
#endif
    /* An idle poll requires initialized endpoints. Wait for the first
     * IRQ handoff while continuing to service the monotonic clock. */
    cmp r8, #0
    bne dispatch
    ldr r0, =_scheduled_irq_token
    ldr r0, [r0]
    cbnz r0, dispatch
    movs r0, #1
    b board_result
dispatch:
    mov r0, r4
    mov r1, r5
    mov r2, r6
    mov r3, r7
    bl mw_split_poll
board_result:
    cmp r0, #0
    bne board_loop
    cpsid i
    mov r0, r4
    mov r1, r5
    bl board_drain
    cbz r0, board_stop_local
    mov r8, r0
    bl board_enable
    cbz r0, board_stop_local
    cpsie i
    isb
    b board_loop
board_stop_local:
    b board_stop
