// SPDX-License-Identifier: MIT
//! Split probe only. Before entry, the boot owner paints both unused stacks
//! and their guards. Never paint a running stack. No MPU regions are enabled.
use super::{ControllerLog, Fixture};
use mountweazle_core::console::MemorySample;

unsafe extern "C" {
    static _thread_guard: u32;
    static _thread_stackbottom: u32;
    static _thread_stacktop: u32;
    static _irq_guard: u32;
    static _irq_stackbottom: u32;
    static _irq_stacktop: u32;
}

const PAINT         : u32   = 0xa55a_c33c;
const WORD          : usize = size_of::<u32>();
const WORDS_PER_TICK: usize = 32;
const PERIOD_SECONDS: u32   = 60;

struct Region {
    guard : usize,
    bottom: usize,
    top   : usize,
}

fn thread() -> Region {
    Region {
        guard : (&raw const _thread_guard).addr(),
        bottom: (&raw const _thread_stackbottom).addr(),
        top   : (&raw const _thread_stacktop).addr(),
    }
}

fn irq() -> Region {
    Region {
        guard : (&raw const _irq_guard).addr(),
        bottom: (&raw const _irq_stackbottom).addr(),
        top   : (&raw const _irq_stacktop).addr(),
    }
}

impl Region {
    // Never interpret arbitrary stack contents as Rust values. The only
    // result leaving this module is whether an aligned word still has paint.
    fn painted(&self, address: usize) -> bool {
        let value: u32;
        // SAFETY: private callers bound aligned reads to linker-owned,
        // prepainted SRAM. No writes, references or external pointers.
        unsafe {
            core::arch::asm!("ldr {value}, [{address}]", value = out(reg) value,
                address = in(reg) address, options(nostack, readonly, preserves_flags));
        }
        value == PAINT
    }

    fn intact(&self) -> bool {
        (self.guard..self.bottom)
            .step_by(WORD)
            .all(|address| self.painted(address))
    }

    fn advance(&self, scan: &mut Scan) {
        for _ in 0..WORDS_PER_TICK {
            let address = self.bottom + usize::from(scan.offset);

            if address == self.top || !self.painted(address) {
                scan.peak   = scan.peak.max((self.top - address) as u16);
                scan.offset = 0;
                break;
            }

            scan.offset += WORD as u16;
        }
    }
}

#[derive(Default)]
struct Scan {
    offset: u16,
    peak  : u16,
}

#[derive(Default)]
pub(super) struct Monitor {
    thread  : Scan,
    irq     : Scan,
    last    : u32,
    reported: u32,
}

pub(super) fn guards() {
    if !thread().intact() {
        super::super::fatal::guard_failure(
            b"CRITICAL Rust assert thread guard\r\nsplit_memory\r\n",
        );
    }

    if !irq().intact() {
        super::super::fatal::guard_failure(b"CRITICAL Rust assert IRQ guard\r\nsplit_memory\r\n");
    }
}

/// Call from the serialized foreground scheduler with monotonic uptime in
/// whole seconds. Never synthesize elapsed time from USB traffic or catch up.
#[unsafe(no_mangle)]
extern "C" fn mw_split_tick(state: &mut Fixture, log: &mut ControllerLog, seconds: u32) -> u32 {
    guards();
    let monitor = &mut state.monitor;

    // Reject stale ticks using half-range ordering. USB traffic and bus
    // resets cannot accelerate or reopen the logger's admission windows.
    let elapsed = seconds.wrapping_sub(monitor.last);

    if elapsed == 0 || elapsed > i32::MAX as u32 {
        return 0;
    }

    // Scheduled turns sample the log from the millisecond drive clock.
    // A delayed whole-second scan would move that clock backwards.
    #[cfg(not(split_scheduled))]
    {
        const MICROS_PER_SECOND: u64 = 1_000_000;
        let clock = state
                        .runtime
                        .clock
                        .saturating_add(u64::from(elapsed) * MICROS_PER_SECOND);

        if !log.sample(clock) {
            return 0;
        }

        state.runtime.clock = clock;
    }

    monitor.last = seconds;
    thread().advance(&mut monitor.thread);
    irq().advance(&mut monitor.irq);

    if seconds.wrapping_sub(monitor.reported) >= PERIOD_SECONDS {
        monitor.reported = seconds;
        log.console.memory_sample(MemorySample {
            thread_peak: monitor.thread.peak,
            irq_peak   : monitor.irq.peak,
            #[cfg(split_scheduled)]
            arena_peak: super::super::arena_peak(),
            #[cfg(not(split_scheduled))]
            arena_peak: super::super::ARENA_PEAK.load(core::sync::atomic::Ordering::Relaxed),
        });
    }

    1
}

// SAFETY: reset owner only, no caller frame or active IRQ stack. Require
// masked interrupts and initial SP before touching either region. No calls,
// spills or live stack bytes. Linker puts the two regions next to each other.
core::arch::global_asm!(
    r#"
    .pushsection .text.mw_split_paint,"ax",%progbits
    .thumb
    .global mw_split_paint
    .thumb_func
mw_split_paint:
    movs r0, #0
    mrs r1, PRIMASK
    cbz r1, 3f
    ldr r2, =_thread_stacktop
    cmp sp, r2
    bne 3f
    ldr r1, =_irq_guard
    ldr r3, ={pattern}
2:
    str r3, [r1], #4
    cmp r1, r2
    blo 2b
    movs r0, #1
3:
    bx lr
    .ltorg
    .popsection
    "#,
    pattern = const PAINT,
);
