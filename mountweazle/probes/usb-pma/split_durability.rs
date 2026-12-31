// SPDX-License-Identifier: MIT
//! Separate caught-reset probes. Neither exports a USB command.
use super::*;
use core::mem::MaybeUninit;

const CRITICAL_BATCH: u32   =          7;
const ROUTINE_BATCH : u32   =          8;
const ARCHIVE       : u32   =          9;
const OBSERVE       : u32   =         10;
const JOURNAL_GRANT : u32   =         23;
const READ_GRANT    : u32   =          7;
const MINUTE_US     : u64   = 60_000_000;
const DEPTH         : usize =         32;
const TEXT          : &[u8] = b"CRITICAL Rust panic fixture\r\nsynthetic fault\r\n";

unsafe extern "C" {
    fn mw_archive_readback() -> u32;
    fn mw_observed(generation: u32, checksum: u32, subclass: u32, archive: u32) -> !;
}

// Both inputs must independently carry the exact same fixture. The plan is
// copied once by C before returning the grant and immutable until reset.
fn take(task: &mut Maintenance, expected: u32) -> Option<&'static BootPlan> {
    // SAFETY: exclusive reset entry owns both token and startup copy.
    let grant = unsafe { mw_maintenance_take(&mut task.grant, task.command) };

    if grant != expected {
        return None;
    }

    // SAFETY: the successful take initialized the complete offered prefix.
    let plan = unsafe { &*(&raw const mw_boot_plan) };
    (plan.matches(task, true) && plan.request.expected == 0).then_some(plan)
}

#[unsafe(no_mangle)]
extern "C" fn mw_observe(
    pages : &'static mut Pages,
    memory: &'static mut Memory,
    logger: &mut MaybeUninit<ControllerLog>,
    task  : &mut Maintenance,
) -> u32 {
    let Some(plan) = take(task, READ_GRANT) else {
        return REJECTED;
    };

    if task.command != OBSERVE || !super::super::start_log(logger, plan.boot_id) {
        return REJECTED;
    }

    let Some((mut store, attachment)) = Owner::boot(pages, memory) else {
        return REJECTED;
    };

    if store.quarantined || store.generation == 0 || plan.generation != store.generation {
        return REJECTED;
    }

    // Inspect the first storage interface in the descriptor the foreground
    // actually selected. A CDC-only fallback cannot count as activation.
    let mut descriptors = attachment.descriptor();

    let subclass = loop {
        let Some(&length) = descriptors.first() else {
            return REJECTED;
        };

        if length < 2 || length as usize > descriptors.len() {
            return REJECTED;
        }

        if length == 9 && descriptors[1] == 4 && descriptors[5] == 8 {
            break u32::from(descriptors[6]);
        }

        descriptors = &descriptors[length as usize..];
    };

    // SAFETY: start_log succeeded and this entry never enables IRQs.
    let log        =  unsafe { logger.assume_init_ref() };
    let view       =  store.device.journal();
    let scratch    =  (&mut store.journal[..REPORT_BYTES]).try_into().unwrap();
    let Ok(report) =  log.pools.crash_snapshot(&view, scratch) else {
        return REJECTED;
    };
    let checksum   =  record::checksum(store.active);
    let archive    =  record::checksum(report);
    let data       = &plan.request.data;

    if     plan.request.length != 12
        || data[..4]           != checksum.to_le_bytes()
        || data[4..8]          != subclass.to_le_bytes()
        || data[8..12]         != archive.to_le_bytes()
    {
        return REJECTED;
    }

    // SAFETY: standalone read-only link publishes only measurements and resets.
    unsafe { mw_observed(store.generation, checksum, subclass, archive) }
}

fn enqueue(log: &mut ControllerLog, plan: &BootPlan, critical: bool) -> bool {
    let (kind, pool, limit) = if critical {
        (Kind::UsbControllerFault, Pool::Critical, DEPTH)
    } else {
        (Kind::BotReset, Pool::Routine, DEPTH - 1)
    };

    let width = mountweazle_core::events::EVENT_BYTES;

    if plan.request.length as usize != limit * width {
        return false;
    }

    for index in 0..limit + 2 {
        let when = index as u64 * MINUTE_US;

        if index < limit {
            let row = &plan.request.data[index * width..][..width];

            if     row[..2]   != (kind as u16).to_le_bytes()
                || row[2..6]  != plan.boot_id.to_le_bytes()
                || row[6..10] != (index as u32 + 1).to_le_bytes()
                || row[10..]  != when.to_le_bytes()
            {
                return false;
            }
        }

        if !log.sample(when) {
            return false;
        }

        log.emit(kind);

        if index == 0 && !critical {
            log.emit(kind);
        }
    }

    log.pools.service(pool).dropped() == 2 && log.suppressed().1 == u32::from(!critical)
}

#[unsafe(no_mangle)]
extern "C" fn mw_batch(
    pages : &'static mut Pages,
    memory: &'static mut Memory,
    logger: &mut MaybeUninit<ControllerLog>,
    task  : &mut Maintenance,
) -> u32 {
    let Some(plan) = take(task, JOURNAL_GRANT) else {
        return REJECTED;
    };

    let (ring, generation) = match task.command {
        CRITICAL_BATCH => (3, 2),
        ROUTINE_BATCH  => (4, 2),
        ARCHIVE        => (3, 3),
        _              => return REJECTED,
    };

    if      plan.generation          != generation
        ||  destination(pages, ring) != Some((plan.page as usize, generation))
        || !pages[plan.page as usize].iter().all(|&byte| byte == 0xff)
        || !super::super::start_log(logger, plan.boot_id)
    {
        return REJECTED;
    }

    // SAFETY: the exclusive reset entry initialized this slot above.
    let log             = unsafe { logger.assume_init_mut() };
    let Some(mut store) = Owner::open(pages, memory, true) else {
        return REJECTED;
    };

    if store.quarantined {
        return REJECTED;
    }

    if task.command == ARCHIVE {
        // Only this synthetic report can be captured. Never import raw
        // retained RAM from an unknown boot or accept arbitrary host text.
        let data = &plan.request.data;

        if plan.request.length as usize != REPORT_BYTES + 4
            || &data[..4] != b"MWC1"
            || &data[4..4 + TEXT.len()] != TEXT
            || data[4 + TEXT.len()..4 + REPORT_BYTES]
                .iter()
                .any(|&byte| byte != 0)
            || !MW_STORE_RETAINED.capture(TEXT)
            || startup_archive(&mut store, log) != PENDING
        {
            return REJECTED;
        }
    } else if !enqueue(log, plan, ring == 3) {
        return REJECTED;
    }

    // SAFETY: both owners agree on one blank page and its exact payload.
    if unsafe { mw_maintenance_begin(JOURNAL_GRANT, task.command, plan.page as usize) } != 0 {
        return REJECTED;
    }

    let mut verified = false;

    // This entry has no settings writer. Service only the selected journal.
    for tick in 1..=JOURNAL_LIMIT + PAGE_BYTES / 2 + 16 {
        let mut view = store.device.journal();

        match log.poll(tick as u64, true, &mut view, store.journal) {
            Ok(Some((_, State::VolatileOnly(_)))) | Err(_)       => break,
            Ok(_) if log.pools.diagnostic_state() != State::Idle => continue,

            Ok(_) => {
                verified = match task.command {
                    // SAFETY: the controller is idle. Check the physical
                    // snapshot before allowing the reporter to retire.
                    ARCHIVE => {
                        (unsafe { mw_archive_readback() == 1 })
                            && startup_archive(&mut store, log) == COMMITTED
                            && startup_archive(&mut store, log) == IDLE
                    }

                    CRITICAL_BATCH => {
                        log.pools
                            .service(Pool::Critical)
                            .workload()
                            .committed_events
                            == DEPTH as u32
                    }

                    _ => {
                        log.pools.service(Pool::Routine).workload().committed_events
                            == (DEPTH - 1) as u32
                    }
                };
            }
        }

        break;
    }

    // SAFETY: the claimed issuer can only reset or await its watchdog.
    unsafe { mw_maintenance_exit(u32::from(verified)) }
}
