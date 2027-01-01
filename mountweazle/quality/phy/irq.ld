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
