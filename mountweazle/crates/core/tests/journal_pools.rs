// SPDX-License-Identifier: MIT
use mountweazle_core::{
    events::{Event, Kind},
    flash_service::{Fault, Operation, State},
    journal_pools::{JournalPools, Pool},
    persistence::Error,
    record::{self, MARKER_BYTES, PAGE_BYTES, Store},
};
use std::num::NonZeroU32;
#[path = "support/journal_nor.rs"]
mod journal_nor;
use journal_nor::{CRITICAL_PAGES, FILTER, Nor, ROUTINE_PAGES, event, pools};

#[test]
fn measure_bursts_sparse_flushes_and_preserve_reserved_pages() {
    let     (mut owner, mut nor) = (pools(), Nor::default());
    let mut scratch              = [0; PAGE_BYTES];
    assert_eq!(
        owner.enqueue(event(Kind::JournalUnavailable, 0), &FILTER),
        None
    );
    let mut tick = 0;

    for batch in 0..32 {
        let arrivals = if batch % 2 == 0 { 1 } else { 10 };

        for i in 0..arrivals {
            assert_eq!(
                owner.enqueue(event(Kind::BotReset, batch * 10 + i), &FILTER),
                Some(i < 7)
            );
        }

        if batch == 0 {
            owner.enqueue(event(Kind::UsbControllerFault, 1), &FILTER);
        }

        assert_eq!(
            owner.poll(tick, false, &mut nor, &mut scratch).unwrap(),
            None
        );
        let mut first = true;

        loop {
            tick += 1;
            let result          = owner.poll(tick, true, &mut nor, &mut scratch).unwrap();
            let Some((pool, _)) = result else { break };

            if first && batch == 0 {
                assert_eq!(pool, Pool::Critical);
            }

            first = false;
        }
    }

    let workload = owner.service(Pool::Routine).workload();
    assert_eq!(
        (
            workload.batches,
            workload.committed_events,
            workload.erase_starts,
            workload.smallest_batch,
            workload.largest_batch
        ),
        (32, 128, 28, Some(1), 7)
    );
    let faults = owner.service(Pool::Critical).workload();
    assert_eq!(
        (faults.batches, faults.committed_events, faults.erase_starts),
        (1, 1, 0)
    );
    assert_eq!(owner.service(Pool::Routine).dropped(),  48);
    assert_eq!(owner.service(Pool::Critical).dropped(), 0);
    let fault = record::inspect(&nor.pages[0], Store::Events)
                    .unwrap()
                    .unwrap();
    assert_eq!((fault.generation, fault.payload.len()), (1, 18));
    assert!(nor.pages[1].iter().all(|&byte| byte == 255));
    let mut erases = [0; 6];

    for (i, op) in nor.starts {
        if op == Operation::Erase {
            erases[i] += 1;
        }
    }

    assert_eq!(erases, [0, 0, 7, 7, 7, 7]);

    for (i, page) in nor.pages[2..].iter().enumerate() {
        let record = record::inspect(page, Store::Events).unwrap().unwrap();
        assert_eq!(record.generation,    i as u32 + 29);
        assert_eq!(record.payload.len(), if i % 2 == 0 { 18 } else { 7 * 18 });
    }
}

#[test]
fn critical_arrival_cannot_hijack_busy_routine_controller() {
    let     (mut owner, mut nor) = (pools(), Nor::default());
    let mut scratch              = [0; PAGE_BYTES];
    owner.enqueue(event(Kind::BotReset, 1), &FILTER);
    nor.pages.pop();
    assert_eq!(
        owner.poll(0, true, &mut nor, &mut scratch),
        Err(Error::Size)
    );
    assert!(nor.starts.is_empty());
    nor.pages.push([0xff; PAGE_BYTES]);
    owner.poll(1, true, &mut nor, &mut scratch).unwrap();
    owner.enqueue(event(Kind::UsbControllerFault, 2), &FILTER);
    nor.stuck = true;
    let reads = nor.reads.get();
    assert_eq!(
        owner.poll(4, false, &mut nor, &mut scratch).unwrap(),
        Some((Pool::Routine, State::VolatileOnly(Fault::BusyTimeout)))
    );
    nor.stuck = false;
    assert_eq!(
        owner.poll(5, true, &mut nor, &mut scratch),
        Err(Error::Unavailable)
    );
    assert_eq!(owner.quarantined(), Some(Fault::BusyTimeout));
    assert_eq!(nor.reads.get(),     reads);
    assert_eq!(nor.starts,          [(2, Operation::ProgramBody)]);
    assert_eq!(
        owner.service(Pool::Critical).volatile_event(0),
        Some(event(Kind::UsbControllerFault, 2))
    );
}

#[test]
fn upper_sram_keeps_diagnostic_image_intact_during_journal_commit() {
    use mountweazle_core::{
        arena::{AT32F403A_SERIES, Arena, BASE, CAPACITY, EXTENDED_SRAM_KIB, Layout},
        diagnostic_fat::{Volume, Workspace},
        diagnostic_store::{self, Bank},
    };
    let mut memory = vec![0xa5; CAPACITY];
    let     layout = Layout {
        series    : AT32F403A_SERIES,
        sram_kib  : EXTENDED_SRAM_KIB,
        bss_end   : 0x2000_8000,
        ring_start: 0x2000_8000,
        ring_bytes: 128 * 1024,
    };
    let mut arena   = Arena::new(layout, BASE, &mut memory).unwrap();
    let     storage = arena.storage().unwrap();
    assert_eq!(arena.remaining(), 56 * 1024);
    assert!(storage.image.iter().flatten().all(|byte| *byte == 0));
    assert_eq!(storage.journal, &[0; PAGE_BYTES]);
    let mut workspace = Workspace::empty();
    let mut volume    = Volume::new(b"status", b"active", &mut workspace).unwrap();
    volume.write(8, &[0x52; 512]).unwrap();
    let erased: Bank = [[0xff; PAGE_BYTES]; 3];
    assert_eq!(
        diagnostic_store::prepare(&volume, [&erased; 2], None, storage.image),
        Ok((0, 1))
    );
    let mut readback             = *storage.image;
    let     (mut owner, mut nor) =  (pools(), Nor::default());
    owner.enqueue(event(Kind::UsbControllerFault, 1), &FILTER);

    for tick in 0..16 {
        if owner
            .poll(tick, true, &mut nor, storage.journal)
            .unwrap()
            .is_none()
        {
            break;
        }
    }

    assert_eq!(owner.service(Pool::Critical).workload().committed_events, 1);
    diagnostic_store::verify(storage.image, &readback, false).unwrap();
    readback[2][PAGE_BYTES - MARKER_BYTES..].fill(0);
    diagnostic_store::verify(storage.image, &readback, true).unwrap();
    assert!(memory[8192..].iter().all(|byte| *byte == 0xa5));
}

// Capacity sensitivity only. No choice of physical addresses or production split.
const SETTINGS_PAGES  : usize = 2;
const DIAGNOSTIC_PAGES: usize =
    2 * size_of::<mountweazle_core::diagnostic_store::Bank>() / PAGE_BYTES;
const RECEIPT_PAGES   : usize = 2;
const NON_ROUTINE     : usize = RECEIPT_PAGES + SETTINGS_PAGES + DIAGNOSTIC_PAGES + CRITICAL_PAGES;
const BATCHES         : usize = 128;

fn rotation<const ROUTINE: usize>(available: usize, arrivals: usize) {
    assert_eq!(NON_ROUTINE + ROUTINE, available);
    let mut owner =
        JournalPools::<CRITICAL_PAGES, ROUTINE, 8, PAGE_BYTES>::new(NonZeroU32::new(8).unwrap(), 0)
            .unwrap();
    let mut nor   = Nor {
        pages: vec![[0xff; PAGE_BYTES]; CRITICAL_PAGES + ROUTINE],
        ..Nor::default()
    };
    let mut scratch = [0; PAGE_BYTES];
    let mut tick    = 0;

    for batch in 0..BATCHES {
        if batch == 0 {
            assert_eq!(
                owner.enqueue(event(Kind::UsbControllerFault, 0), &FILTER),
                Some(true)
            );
        }

        for i in 0..arrivals {
            assert_eq!(
                owner.enqueue(
                    event(Kind::BotReset, (batch * arrivals + i) as u32),
                    &FILTER
                ),
                Some(i < 7)
            );
        }

        let mut idle = false;

        for _ in 0..16 {
            tick += 1;

            if owner
                .poll(tick, true, &mut nor, &mut scratch)
                .unwrap()
                .is_none()
            {
                idle = true;
                break;
            }
        }

        assert!(idle);
    }

    let service  = owner.service(Pool::Routine);
    let accepted = arrivals.min(7);
    assert_eq!(service.dropped() as usize,               BATCHES * (arrivals - accepted));
    assert_eq!(service.workload().erase_starts as usize, BATCHES - ROUTINE);
    assert_eq!(
        service.workload().committed_events as usize,
        BATCHES * accepted
    );
    let fault = record::inspect(&nor.pages[0], Store::Events)
                    .unwrap()
                    .unwrap();
    assert_eq!( fault.generation,    1);
    assert_eq!(&fault.payload[..2], &3u16.to_le_bytes());
    assert!(nor.pages[1].iter().all(|&byte| byte == 0xff));
    let mut retained = vec![];

    for page in &nor.pages[CRITICAL_PAGES..] {
        let entry = record::inspect(page, Store::Events).unwrap().unwrap();
        assert_eq!(entry.payload.len(), accepted * 18);
        retained.push(entry.generation as usize);
    }

    retained.sort_unstable();
    assert_eq!(
        retained,
        (BATCHES - ROUTINE + 1..=BATCHES).collect::<Vec<_>>()
    );
}

#[test]
fn cct7_layouts_preserve_critical_events_under_sparse_and_burst_rotation() {
    // The former 48/64 KiB experiments no longer represent legal budgets.
    let timeout = NonZeroU32::new(8).unwrap();

    for bad in [
        JournalPools::<2, 85, 8, PAGE_BYTES>::new(timeout, 0).err(),
        JournalPools::<2, 77, 8, PAGE_BYTES>::new(timeout, 0).err(),
        JournalPools::<2, 44, 8, PAGE_BYTES>::new(timeout, 0).err(),
    ] {
        assert_eq!(bad, Some(Error::Size));
    }

    for arrivals in [1, 10] {
        rotation::<4>(16, arrivals);
        rotation::<43>(55, arrivals);
    }
}

#[test]
fn first_rotation_skips_torn_slots_and_never_overwrites_unknown_history() {
    for blank in [None, Some(0), Some(1), Some(3)] {
        let (mut owner, mut nor) = (pools(), Nor::default());

        for (i, page) in nor.pages[2..].iter_mut().enumerate() {
            if Some(i) != blank {
                page[0] = 0;
            }
        }

        owner.enqueue(event(Kind::BotReset, 1), &FILTER);
        let result = owner.poll(0, true, &mut nor, &mut [0; PAGE_BYTES]);

        match blank {
            Some(index) => {
                assert!(result.is_ok());
                assert_eq!(nor.starts, [(2 + index, Operation::ProgramBody)]);
            }

            None => {
                assert_eq!(result, Err(Error::Damaged));
                assert!(nor.starts.is_empty());
            }
        }
    }
}

#[test]
fn frozen_stats_and_live_cdc_status_do_not_touch_the_controller() {
    use mountweazle_core::{composite::Composite, diagnostic_fat::Sector};
    let mut owner     = pools();
    let mut nor       = Nor::default();
    let mut scratch   = [0; PAGE_BYTES];
    let mut composite = Composite::default();
    assert!(composite.configure(2));
    let     port   = composite.diagnostics().unwrap();
    let mut status = |state| {
        let ticket  = port.arm_out().unwrap();
        let command = b"STATUS\r\n";
        assert_eq!(port.received(ticket, command, state), Some(command.len()));
        let (ticket, reply) = port.send().unwrap();
        assert!(port.sent(ticket));
        reply
    };
    assert_eq!(status(owner.diagnostic_state()), b"journal idle\r\n");

    for sequence in 0..9 {
        owner.enqueue(event(Kind::BotReset, sequence), &FILTER);
    }

    assert_eq!(status(owner.diagnostic_state()), b"journal pending\r\n");

    // Body launch/readback, then marker launch/readback. A start is not an ACK.
    for (tick, state) in [State::Pending, State::Pending, State::Pending, State::Idle]
        .into_iter()
        .enumerate()
    {
        owner
            .poll(tick as u64, true, &mut nor, &mut scratch)
            .unwrap();
        assert_eq!(owner.diagnostic_state(), state);
    }

    let mut buffer  = [0; size_of::<Sector>()];
    let     earlier = owner.stats(&mut buffer);
    assert!(
        earlier.ends_with(b"routine,00000000,00000001,00000007,00000002,00000007,00000007\r\n")
    );
    owner.enqueue(event(Kind::UsbControllerFault, 10), &FILTER);
    owner.poll(10, true, &mut nor, &mut scratch).unwrap();
    nor.stuck = true;
    let reads  = nor.reads.get();
    let starts = nor.starts.len();
    owner.poll(13, true, &mut nor, &mut scratch).unwrap();
    assert_eq!(
        status(owner.diagnostic_state()),
        b"journal volatile: busy timeout\r\n"
    );
    let mut later = [0; size_of::<Sector>()];
    assert_eq!(owner.stats(&mut later),             earlier);
    assert_eq!((nor.reads.get(), nor.starts.len()), (reads, starts));
}

// Independent host ledger for EXP-16. Keep each accepted event until the
// simulated controller completes its marker and the service verifies the page.
#[derive(Default, Debug)]
struct Ledger {
    pending  : std::collections::VecDeque<(Event, u64)>,
    committed: u32,
    batches  : u32,
    dropped  : u32,
    max_wait : u64,
    smallest : Option<usize>,
    largest  : usize,
}

impl Ledger {
    fn retire(&mut self, page: &[u8], tick: u64) {
        use mountweazle_core::events::EVENT_BYTES;
        let stored = record::inspect(page, Store::Events).unwrap().unwrap();
        self.batches += 1;
        assert_eq!(stored.generation, self.batches);
        let (rows, tail) = stored.payload.as_chunks::<EVENT_BYTES>();
        assert!(tail.is_empty() && !rows.is_empty());
        self.smallest = Some(self.smallest.unwrap_or(rows.len()).min(rows.len()));
        self.largest  = self.largest.max(rows.len());

        for row in rows {
            let (expected, arrival) = self.pending.pop_front().unwrap();
            assert_eq!(row[..2],   (expected.kind as u16).to_le_bytes());
            assert_eq!(row[2..6],  expected.boot_id.to_le_bytes());
            assert_eq!(row[6..10], expected.sequence.to_le_bytes());
            assert_eq!(row[10..],  expected.uptime_us.to_le_bytes());
            self.committed += 1;
            self.max_wait = self.max_wait.max(tick - arrival);
        }
    }
}

fn replay<const DEPTH: usize>(completion_ticks: u64, window_period: u64) -> [Ledger; 2] {
    const ARRIVAL_TICKS: u64   = 128;
    const FAULT_PERIOD : u64   =  16;
    const BURST_TICK   : u64   = ARRIVAL_TICKS / 2;
    const EXTRA_FAULTS : usize =   8;
    const DRAIN_BUDGET : u64   = 256;
    const TIMEOUT_TICKS: u32   =   8;
    let mut pools    = JournalPools::<CRITICAL_PAGES, ROUTINE_PAGES, DEPTH, PAGE_BYTES>::new(
                           NonZeroU32::new(TIMEOUT_TICKS).unwrap(),
                           0,
                       )
                       .unwrap();
    let mut nor      = Nor::default();
    let mut scratch  = [0; PAGE_BYTES];
    let mut sequence = 0;
    let mut ready_at = 0;
    let mut ledgers  = [Ledger::default(), Ledger::default()];

    for tick in 0..ARRIVAL_TICKS + DRAIN_BUDGET {
        if tick < ARRIVAL_TICKS {
            let faults = usize::from(tick % FAULT_PERIOD == 0)
                + if tick == BURST_TICK { EXTRA_FAULTS } else { 0 };

            for ((kind, count), ledger) in [(Kind::UsbControllerFault, faults), (Kind::BotReset, 1)]
                .into_iter()
                .zip(&mut ledgers)
            {
                for _ in 0..count {
                    sequence += 1;
                    let arrival = event(kind, sequence);

                    if pools.enqueue(arrival, &FILTER).unwrap() {
                        ledger.pending.push_back((arrival, tick));
                    } else {
                        ledger.dropped += 1;
                    }
                }
            }
        }

        let window = tick % window_period == 0;
        nor.stuck = tick < ready_at;
        let marker = nor.pending.as_ref().and_then(|(index, operation, _)| {
                         (*operation == Operation::ProgramMarker && !nor.stuck).then_some(*index)
                     });
        let starts = nor.starts.len();
        pools.poll(tick, window, &mut nor, &mut scratch).unwrap();
        assert_eq!(pools.quarantined(), None);

        if nor.starts.len() != starts {
            assert!(window);
            assert_eq!(nor.starts.len(), starts + 1);
            ready_at = tick + completion_ticks;
        }

        if let Some(index) = marker {
            let ledger = &mut ledgers[usize::from(index >= CRITICAL_PAGES)];
            ledger.retire(&nor.pages[index], tick);
        }

        for (pool, ledger) in [Pool::Critical, Pool::Routine].into_iter().zip(&ledgers) {
            let service = pools.service(pool);
            assert_eq!(service.dropped(),                   ledger.dropped);
            assert_eq!(service.workload().committed_events, ledger.committed);
            assert_eq!(service.workload().batches,          ledger.batches);

            for (offset, (pending, _)) in ledger.pending.iter().enumerate() {
                assert_eq!(service.volatile_event(offset), Some(*pending));
            }

            assert!(service.volatile_event(ledger.pending.len()).is_none());
        }

        if tick >= ARRIVAL_TICKS && pools.diagnostic_state() == State::Idle {
            assert!(nor.pending.is_none());
            assert!(ledgers.iter().all(|ledger| ledger.pending.is_empty()));
            let mut erases = [0u32; CRITICAL_PAGES + ROUTINE_PAGES];

            for (index, op) in nor.starts {
                if op == Operation::Erase {
                    erases[index] += 1;
                }
            }

            let     (critical, routine) = erases.split_at(CRITICAL_PAGES);
            let mut expected            = String::from(
                "MWST1 hex per boot\r\npool,erase_starts,batches,events,dropped,min_batch,max_batch\r\n",
            );

            for ((label, pages), ledger) in [("critical", critical), ("routine", routine)]
                .into_iter()
                .zip(&ledgers)
            {
                let erases = pages.iter().sum::<u32>();
                assert!(pages.iter().max().unwrap() - pages.iter().min().unwrap() <= 1);
                expected.push_str(&format!(
                    "{label},{erases:08X},{:08X},{:08X},{:08X},{:08X},{:08X}\r\n",
                    ledger.batches,
                    ledger.committed,
                    ledger.dropped,
                    ledger.smallest.unwrap_or_default(),
                    ledger.largest,
                ));
            }

            let mut report = [0; size_of::<mountweazle_core::diagnostic_fat::Sector>()];
            assert_eq!(pools.stats(&mut report), expected.as_bytes());
            println!(
                "depth={DEPTH} delay={completion_ticks} period={window_period} drain_tick={tick} erases={erases:?} {ledgers:?}"
            );
            return ledgers;
        }
    }

    panic!("journal did not drain after arrivals stopped");
}

#[test]
fn journal_load_is_accounted_through_delays_and_closed_windows() {
    // Measured regression vectors for this synthetic arrival pattern only.
    // Changes to scheduling or queue policy require reviewing losses and delay.
    // Each pair counts dropped faults and routine events, in depth order.
    for (delay, period, fault_wait, losses) in [
        (1, 1,  9, [(1, 55), (0, 47), (0, 40), (0, 8)]),
        (3, 1, 19, [(1, 86), (0, 80), (0, 75), (0, 53)]),
        (3, 5, 21, [(2, 107), (1, 104), (0, 101), (0, 87)]),
    ] {
        let trials = [
            replay::<8>(delay, period),
            replay::<9>(delay, period),
            replay::<10>(delay, period),
            replay::<16>(delay, period),
        ];

        for ([faults, routine], expected) in trials.into_iter().zip(losses) {
            assert_eq!(faults.committed + faults.dropped,   16);
            assert_eq!(routine.committed + routine.dropped, 128);
            assert_eq!((faults.dropped, routine.dropped),   expected);
            assert_eq!(faults.max_wait,                     fault_wait);
        }
    }
}

const CRASH_TEXT: &[u8] =
    b"CRITICAL Rust assert boot=7 last_uptime_s=42\r\nprobe.rs:1:2 in run\r\n";

#[test]
fn archive_first_fault_across_each_program_boundary_and_before_retirement() {
    use mountweazle_core::{
        journal_pools::Archive,
        retained::{self, Retained},
    };

    // Reset before body, after body, after marker launch or after durable
    // readback. A lost completion may mean the last operation finished.
    for cut in 0..=4 {
        for completed in [false, true] {
            let retained = Retained::empty();
            assert!(retained.capture(CRASH_TEXT));
            let mut nor             = Nor::default();
            let mut recovered_bytes = [0; mountweazle_core::retained::REPORT_BYTES];
            let mut scratch         = [0; PAGE_BYTES];
            let mut owner           = pools();
            assert_eq!(
                owner.archive_crash(&retained, &nor, &mut recovered_bytes),
                Ok(Archive::Pending)
            );
            assert_eq!(
                owner.archive_crash(&retained, &nor, &mut recovered_bytes),
                Err(Error::Busy)
            );
            assert_eq!(
                owner.poll(0, false, &mut nor, &mut scratch).unwrap(),
                Some((Pool::Critical, State::Pending))
            );
            assert!(nor.starts.is_empty());

            for tick in 0..cut {
                owner.poll(tick, true, &mut nor, &mut scratch).unwrap();
            }

            assert!(retained.recover(&mut recovered_bytes).unwrap().is_some());

            if completed && nor.pending.is_some() {
                use mountweazle_core::flash_service::Flash;
                nor.completion();
            }

            nor.pending = None;
            let mut restarted = pools();
            let     starts    = nor.starts.len();

            match restarted
                .archive_crash(&retained, &nor, &mut recovered_bytes)
                .unwrap()
            {
                Archive::Verified => assert_eq!(starts, nor.starts.len()),

                Archive::Pending => {
                    assert_eq!(
                        restarted.enqueue(event(Kind::UsbControllerFault, 42), &FILTER),
                        Some(true)
                    );

                    for tick in 0..10 {
                        if restarted.poll(tick, true, &mut nor, &mut scratch).unwrap()
                            == Some((Pool::Critical, State::Idle))
                        {
                            break;
                        }
                    }

                    assert_eq!(
                        restarted.archive_crash(&retained, &nor, &mut recovered_bytes),
                        Ok(Archive::Verified)
                    );
                    assert_eq!(
                        restarted.service(Pool::Critical).volatile_event(0),
                        Some(event(Kind::UsbControllerFault, 42))
                    );
                }

                Archive::Empty => panic!("lost evidence"),
            }

            assert_eq!(retained.recover(&mut recovered_bytes), Ok(None));
            assert_eq!(
                restarted.archive_crash(&retained, &nor, &mut recovered_bytes),
                Ok(Archive::Empty)
            );
            let recovered: Vec<_> = nor
                                        .pages
                                        .iter()
                                        .filter_map(|page| retained::archived(page).unwrap())
                                        .collect();
            assert_eq!(recovered, [CRASH_TEXT]);
            assert!(nor.starts.iter().all(|(index, _)| *index < CRITICAL_PAGES));
        }
    }
}

#[test]
fn quarantine_preserves_crash_without_recursively_logging_to_failed_flash() {
    use mountweazle_core::{journal_pools::Archive, retained::Retained, telemetry::ControllerLog};
    let slot = Retained::empty();
    slot.capture(CRASH_TEXT);
    let mut log             = ControllerLog::new(8, pools());
    let mut nor             = Nor::default();
    let mut recovered_bytes = [0; mountweazle_core::retained::REPORT_BYTES];
    assert_eq!(
        log.archive(&slot, &nor, &mut recovered_bytes),
        Ok(Archive::Pending)
    );
    let mut scratch = [0; PAGE_BYTES];
    log.poll(0, true, &mut nor, &mut scratch).unwrap();
    nor.stuck = true;
    assert_eq!(
        log.poll(4, true, &mut nor, &mut scratch),
        Ok(Some((
            Pool::Critical,
            State::VolatileOnly(Fault::BusyTimeout)
        )))
    );
    let reads = nor.reads.get();
    assert_eq!(
        log.pools.crash_snapshot(&nor, &mut recovered_bytes),
        Err(Error::Unavailable)
    );
    assert_eq!(
        log.archive(&slot, &nor, &mut recovered_bytes),
        Err(Error::Unavailable)
    );

    for tick in 5..100 {
        assert_eq!(
            log.poll(tick, true, &mut nor, &mut scratch),
            Err(Error::Unavailable)
        );
    }

    assert_eq!(nor.reads.get(),                                     reads);
    assert_eq!(log.runtime.pop().unwrap().kind,                     Kind::JournalUnavailable);
    assert_eq!(log.runtime.pop(),                                   None);
    assert_eq!(log.pools.service(Pool::Critical).volatile_event(0), None);
    assert_eq!(
        slot.recover(&mut recovered_bytes).unwrap().unwrap().text(),
        CRASH_TEXT
    );
}

#[test]
fn committed_crash_survives_cold_start_and_is_frozen_outside_flash() {
    use mountweazle_core::{
        diagnostic_fat::{Reports, Volume, Workspace},
        journal_pools::Archive,
        retained::{REPORT_BYTES, Retained},
        telemetry::ControllerLog,
    };
    let mut log             = ControllerLog::new(8, pools());
    let mut nor             = Nor::default();
    let mut recovered_bytes = [0; mountweazle_core::retained::REPORT_BYTES];
    let mut scratch         = [0; PAGE_BYTES];
    let     slot            = Retained::empty();
    slot.capture(CRASH_TEXT);
    assert_eq!(
        log.archive(&slot, &nor, &mut recovered_bytes),
        Ok(Archive::Pending)
    );
    let mut copy = [0; REPORT_BYTES];
    assert_eq!(log.pools.crash_snapshot(&nor, &mut copy), Err(Error::Busy));

    for tick in 0..8 {
        if log.poll(tick, true, &mut nor, &mut scratch).unwrap()
            == Some((Pool::Critical, State::Idle))
        {
            break;
        }
    }

    assert_eq!(
        log.archive(&slot, &nor, &mut recovered_bytes),
        Ok(Archive::Verified)
    );
    assert_eq!(log.runtime.pop().unwrap().kind, Kind::CrashArchived);
    slot.initialize_cold();
    let     rebooted = pools();
    let mut reports  = Reports::default();
    reports.set_crash(rebooted.crash_snapshot(&nor, &mut copy).unwrap());
    nor.pages[0].fill(0xff);
    let mut workspace = Workspace::empty();
    let mut volume    = Volume::with_reports(b"", b"", reports, &mut workspace).unwrap();
    let mut sector    = [0; 512];
    const CRASH_SECTOR: u32 = mountweazle_core::diagnostic_fat::SECTORS - 2;
    volume.read(CRASH_SECTOR, &mut sector).unwrap();
    assert_eq!(&sector[..CRASH_TEXT.len()], CRASH_TEXT);
    assert!(volume.write(CRASH_SECTOR, &[0; 512]).is_err());
}

#[test]
fn invalid_retention_and_wrong_geometry_never_start_the_controller() {
    use mountweazle_core::{
        retained::{REPORT_BYTES, Retained},
        telemetry::ControllerLog,
    };
    let mut log  = ControllerLog::new(1, pools());
    let mut nor  = Nor::default();
    let     slot = Retained::empty();
    let mut copy = [0; REPORT_BYTES];
    assert!(slot.capture(b"not a panic"));
    assert_eq!(
        log.archive(&slot, &nor, &mut copy),
        Err(Error::InvalidCrash)
    );
    assert_eq!(log.runtime.pop().unwrap().kind, Kind::RetainedInvalid);
    nor.pages.pop();
    assert_eq!(log.pools.crash_snapshot(&nor, &mut copy), Err(Error::Size));
    assert_eq!(log.archive(&slot, &nor, &mut copy),       Err(Error::Size));
    assert_eq!(log.runtime.pop().unwrap().kind,           Kind::JournalUnavailable);
    assert!(nor.starts.is_empty());
    assert_eq!(nor.reads.get(), 0);
}

#[test]
fn incompatible_and_torn_critical_batches_keep_first_fault_in_ram() {
    use mountweazle_core::retained::{REPORT_BYTES, Retained, archived};
    let mut owner = pools();
    let mut nor   = Nor::default();
    let     slot  = Retained::empty();
    assert!(slot.capture(CRASH_TEXT));
    let mut copy = [0; REPORT_BYTES];

    for page in &mut nor.pages[..CRITICAL_PAGES] {
        page[0] = 0;
    }

    assert_eq!(owner.crash_snapshot(&nor, &mut copy), Err(Error::Damaged));

    for (payload, ordinary) in [(b"invalid".as_slice(), false), (&[0; 18], true)] {
        let first = &mut nor.pages[0];
        record::prepare(first, Store::Events, 1, payload).unwrap();
        first[PAGE_BYTES - MARKER_BYTES..].fill(0);

        if ordinary {
            assert_eq!(archived(first), Ok(None));
        } else {
            assert!(archived(first).is_err());
            assert_eq!(
                owner.archive_crash(&slot, &nor, &mut copy),
                Err(Error::Damaged)
            );
            assert_eq!(slot.recover(&mut copy).unwrap().unwrap().text(), CRASH_TEXT);
        }
    }
}

#[test]
fn journal_retry_is_visible_but_never_enqueues_another_write() {
    use mountweazle_core::telemetry::ControllerLog;
    let mut log     = ControllerLog::new(1, pools());
    let mut nor     = Nor::default();
    let mut scratch = [0; PAGE_BYTES];
    log.emit(Kind::UsbControllerFault);
    log.poll(0, true, &mut nor, &mut scratch).unwrap();
    let (_, operation, image) = nor.pending.as_mut().unwrap();
    assert_eq!(*operation, Operation::ProgramBody);
    image[0] ^= 1;
    log.poll(1, true, &mut nor, &mut scratch).unwrap();
    assert_eq!(log.runtime.pop().unwrap().kind, Kind::UsbControllerFault);
    assert_eq!(log.runtime.pop().unwrap().kind, Kind::JournalRetry);
    assert!(log.pools.service(Pool::Routine).volatile_event(0).is_none());

    for tick in 2..10 {
        log.poll(tick, true, &mut nor, &mut scratch).unwrap();
    }

    assert_eq!(log.pools.diagnostic_state(), State::Idle);
}

#[test]
fn repeated_critical_readback_failure_preserves_retained_report() {
    use mountweazle_core::retained::{REPORT_BYTES, Retained};
    use mountweazle_core::telemetry::ControllerLog;
    let mut log     = ControllerLog::new(1, pools());
    let mut nor     = Nor::default();
    let mut scratch = [0; PAGE_BYTES];
    log.emit(Kind::UsbControllerFault);

    for tick in 0..=5 {
        log.poll(tick, true, &mut nor, &mut scratch).unwrap();

        if let Some((_, Operation::ProgramBody, image)) = nor.pending.as_mut() {
            image[0] ^= 1;
        }
    }

    assert_eq!(
        log.pools.diagnostic_state(),
        State::VolatileOnly(Fault::Readback)
    );
    let slot = Retained::empty();
    assert!(slot.capture(CRASH_TEXT));
    let mut copy = [0; REPORT_BYTES];
    assert_eq!(
        log.pools.archive_crash(&slot, &nor, &mut copy),
        Err(Error::Unavailable)
    );
    assert_eq!(slot.recover(&mut copy).unwrap().unwrap().text(), CRASH_TEXT);
}

/// Synthetic USB fault storm. While no write window exists, traffic
/// may fill the routine queue but must not consume the critical reserve.
#[test]
fn closed_window_preserves_controller_fault_through_routine_overload() {
    use mountweazle_core::telemetry::ControllerLog;
    const BURSTS   : u64 =         32;
    const MINUTE_US: u64 = 60_000_000;
    let mut log     = ControllerLog::new(41, pools());
    let mut nor     = Nor::default();
    let mut scratch = [0; PAGE_BYTES];

    for burst in 0..BURSTS {
        assert!(log.sample(burst * MINUTE_US));
        log.emit(Kind::BotReset);
        assert_eq!(
            log.poll(burst, false, &mut nor, &mut scratch).unwrap(),
            None
        );
    }

    log.emit(Kind::UsbControllerFault);
    assert!(log.pools.service(Pool::Routine).dropped() > 0);
    assert!(nor.starts.is_empty());
    let pending = log.pools.service(Pool::Critical).volatile_event(0).unwrap();
    assert_eq!(pending.kind,      Kind::UsbControllerFault);
    assert_eq!(pending.uptime_us, (BURSTS - 1) * MINUTE_US);
    let mut drained = false;

    for tick in BURSTS..BURSTS + 64 {
        let Some((pool, _)) = log.poll(tick, true, &mut nor, &mut scratch).unwrap() else {
            drained = true;
            break;
        };

        if tick == BURSTS {
            assert_eq!(pool, Pool::Critical);
        }
    }

    assert!(drained);
    assert_eq!(
        log.pools
            .service(Pool::Critical)
            .workload()
            .committed_events,
        1
    );
    assert!(log.pools.service(Pool::Routine).workload().committed_events > 0);
    assert!(log.pools.quarantined().is_none());
}

/// Stress envelope only. RESET indications do not establish actual configuration
/// counts or a measured rate. Assume every one produces a fresh configuration.
#[test]
fn repeated_usb_reconfiguration_keeps_history_and_limits_journal_pressure() {
    use mountweazle_core::{composite::Drained, telemetry::ControllerLog};
    const INDICATIONS: u32 =       794;
    const SECOND_US  : u64 = 1_000_000;
    let mut log     = ControllerLog::new(41, pools());
    let mut nor     = Nor::default();
    let mut scratch = [0; PAGE_BYTES];
    log.emit(Kind::UsbControllerFault);

    for iteration in 0..INDICATIONS {
        // Ten reattachments per second, no available programming windows.
        let time = u64::from(iteration) * SECOND_US / 10;
        assert!(log.sample(time));
        log.record_drain(&Drained::Unconfigured);
        log.emit        ( Kind::UsbConfigured);
        assert_eq!(log.poll(time, false, &mut nor, &mut scratch).unwrap(), None);
    }

    assert!(nor.starts.is_empty());
    assert_eq!(log.suppressed(), (INDICATIONS - 80, INDICATIONS - 2, 0));
    let routine = log.pools.service(Pool::Routine);
    assert_eq!(routine.dropped(),                            0);
    assert_eq!(routine.volatile_event(0).unwrap().uptime_us, 0);
    assert_eq!(routine.volatile_event(1).unwrap().uptime_us, 60 * SECOND_US);
    assert!(routine.volatile_event(2).is_none());
    let critical = log.pools.service(Pool::Critical);
    assert_eq!(
        critical.volatile_event(0).unwrap().kind,
        Kind::UsbControllerFault
    );

    for tick in 0..64 {
        if log
            .poll(80 * SECOND_US + tick, true, &mut nor, &mut scratch)
            .unwrap()
            .is_none()
        {
            break;
        }
    }

    assert_eq!(
        log.pools
            .service(Pool::Critical)
            .workload()
            .committed_events,
        1
    );
    assert_eq!(
        log.pools.service(Pool::Routine).workload().committed_events,
        2
    );
}

#[path = "support/shared_store.rs"]
mod shared_store;

#[test]
fn discovery_yields_with_no_launch_and_critical_preempts_before_freeze() {
    use mountweazle_core::retained::{REPORT_BYTES, Retained};
    let mut owner = pools();
    let mut nor   = Nor {
        incremental: true,
        ..Nor::default()
    };
    let mut scratch = [0; PAGE_BYTES];
    let mut report  = [0; REPORT_BYTES];
    assert_eq!(owner.enqueue(event(Kind::BotReset, 1), &FILTER), Some(true));
    assert_eq!(
        owner.poll(0, true, &mut nor, &mut scratch),
        Ok(Some((Pool::Routine, State::Pending)))
    );
    assert_eq!(owner.poll(1, false, &mut nor, &mut scratch), Ok(None));
    assert_eq!(nor.reads.get(),                              1);
    assert_eq!(owner.crash_snapshot(&nor, &mut report),      Err(Error::Busy));
    assert_eq!(
        owner.archive_crash(&Retained::empty(), &nor, &mut report),
        Err(Error::Busy)
    );
    assert_eq!(
        owner.enqueue(event(Kind::UsbControllerFault, 2), &FILTER),
        Some(true)
    );

    // Two critical pages, then a separate batch preparation turn.
    for tick in 2..5 {
        assert_eq!(
            owner.poll(tick, true, &mut nor, &mut scratch),
            Ok(Some((Pool::Critical, State::Pending)))
        );
        assert!(nor.starts.is_empty());
    }

    assert_eq!(nor.reads.get(), 3);

    for tick in 5..9 {
        owner.poll(tick, true, &mut nor, &mut scratch).unwrap();
    }

    assert_eq!(nor.starts[0], (0, Operation::ProgramBody));
    let reads = nor.reads.get();

    for tick in 9..13 {
        assert_eq!(
            owner.poll(tick, true, &mut nor, &mut scratch),
            Ok(Some((Pool::Routine, State::Pending)))
        );
        assert_eq!(nor.reads.get(), reads + tick as usize - 8);
    }

    for tick in 13..18 {
        owner.poll(tick, true, &mut nor, &mut scratch).unwrap();
    }

    assert_eq!(owner.diagnostic_state(), State::Idle);
    assert_eq!(nor.starts[2],            (CRITICAL_PAGES, Operation::ProgramBody));
}

#[test]
fn late_conflict_discards_scan_without_losing_queue_or_overwriting_history() {
    let mut owner = pools();
    let mut nor   = Nor {
        incremental: true,
        ..Nor::default()
    };
    let mut scratch = [0; PAGE_BYTES];
    owner.enqueue(event(Kind::BotReset, 1), &FILTER);

    for page in &mut nor.pages[CRITICAL_PAGES..] {
        record::prepare(page, Store::Events, 1, &[]).unwrap();
        page[PAGE_BYTES - MARKER_BYTES..].fill(0);
    }

    nor.pages[3].fill(0xff);
    nor.pages[4].fill(0xff);

    for tick in 0..3 {
        owner.poll(tick, true, &mut nor, &mut scratch).unwrap();
    }

    assert_eq!(
        owner.poll(3, true, &mut nor, &mut scratch),
        Err(Error::Damaged)
    );
    assert!(nor.starts.is_empty());
    assert_eq!(owner.diagnostic_state(), State::Pending);
    nor.pages[5].fill(0xff);
    owner.poll(4, true, &mut nor, &mut scratch).unwrap();
    assert_eq!(nor.reads.get(), 5);
    assert!(nor.starts.is_empty());
}

// A fresh owner has no queue or scan cursor. The next event must pick
// its page and generation solely from surviving sealed records.
#[test]
fn restart_full_rings_after_each_interrupted_rotation_phase() {
    const MARKER: usize = PAGE_BYTES - MARKER_BYTES;

    for (start, count, kind) in [
        (0,              CRITICAL_PAGES, Kind::UsbControllerFault),
        (CRITICAL_PAGES, ROUTINE_PAGES,  Kind::BotReset),
    ] {
        let mut base    = Nor::default();
        let mut owner   = pools();
        let mut scratch = [0; PAGE_BYTES];
        let mut oldest  = [0xff; PAGE_BYTES];

        // Fill the ring, then capture an independently completed rotation.
        for seq in 1..=count + 1 {
            assert_eq!(owner.enqueue(event(kind, seq as u32), &FILTER), Some(true));

            for tick in 0..8 {
                owner.poll(tick, true, &mut base, &mut scratch).unwrap();

                if owner.diagnostic_state() == State::Idle {
                    break;
                }
            }

            assert_eq!(owner.diagnostic_state(), State::Idle);

            if seq == count {
                // Retain the original oldest page to model a torn erase.
                oldest.copy_from_slice(&base.pages[start]);
            }
        }

        let rotated = base.pages[start];
        assert_eq!(
            record::inspect(&oldest, Store::Events)
                .unwrap()
                .unwrap()
                .generation,
            1
        );

        for erase in [true, false] {
            for cut in [
                0,
                1,
                12,
                MARKER / 2,
                MARKER - 4,
                MARKER - 1,
                MARKER,
                MARKER + 1,
                PAGE_BYTES,
            ] {
                let mut nor = Nor {
                    incremental: true,
                    pages      : base.pages.clone(),
                    ..Nor::default()
                };
                let victim = &mut nor.pages[start];

                if erase {
                    *victim = oldest;
                    victim[..cut].fill(0xff);
                } else {
                    victim[cut..].fill(0xff);
                }

                let     durable     = !erase && cut == PAGE_BYTES;
                let     destination =  start + usize::from(durable);
                let     before      =  nor.pages.clone();
                let mut restarted   =  pools();
                assert_eq!(restarted.enqueue(event(kind, 99), &FILTER), Some(true));

                for tick in 0..count + 8 {
                    restarted
                        .poll(tick as u64, true, &mut nor, &mut scratch)
                        .unwrap();

                    if restarted.diagnostic_state() == State::Idle {
                        break;
                    }
                }

                assert_eq!(restarted.diagnostic_state(), State::Idle);
                assert!(nor.starts.iter().all(|(index, _)| *index == destination));
                let batch = record::inspect(&nor.pages[destination], Store::Events)
                                .unwrap()
                                .unwrap();
                assert_eq!(batch.generation, count as u32 + 1 + u32::from(durable));
                assert_ne!(nor.pages[destination], rotated);
                nor.pages[destination] = before[destination];
                assert_eq!(nor.pages, before);
            }
        }
    }
}

#[test]
fn rejected_history_does_not_starve_the_other_queue() {
    for incremental in [false, true] {
        for damaged in [Pool::Critical, Pool::Routine] {
            for exhausted in [false, true] {
                sibling_commit(incremental, damaged, exhausted);
            }
        }
    }
}

fn sibling_commit(incremental: bool, damaged: Pool, exhausted: bool) {
    let mut owner   = pools();
    let mut nor     = Nor {
        incremental,
        ..Nor::default()
    };
    let mut scratch = [0; PAGE_BYTES];

    let (start, healthy, blocked, accepted) = match damaged {
        Pool::Critical => (0, CRITICAL_PAGES, Kind::UsbControllerFault, Kind::BotReset),
        Pool::Routine  => (CRITICAL_PAGES, 0, Kind::BotReset, Kind::UsbControllerFault),
    };

    let failed = event(blocked, 1);

    for (index, page) in nor.pages[start..start + 2].iter_mut().enumerate() {
        let generation = if exhausted {
            u32::MAX - (1 - index) as u32
        } else {
            1
        };

        record::prepare(page, Store::Events, generation, &[0; 18]).unwrap();
        page[PAGE_BYTES - MARKER_BYTES..].fill(0);
    }

    let mut expected = nor.pages.clone();
    owner.enqueue(failed, &FILTER);
    let mut tick = 0;
    let mut poll = |owner: &mut JournalPools<2, 4, 8, PAGE_BYTES>, nor: &mut Nor, window| {
        tick += 1;
        assert!(tick < 32);
        owner.poll(tick, window, nor, &mut scratch)
    };

    loop {
        match poll(&mut owner, &mut nor, true) {
            Ok(Some((_, State::Pending))) => continue,

            Err(error) => {
                assert_eq!(
                    error,
                    if exhausted {
                        Error::FullGeneration
                    } else {
                        Error::Damaged
                    }
                );
                break;
            }

            other => panic!("unexpected planning result {other:?}"),
        }
    }

    assert!(nor.starts.is_empty());
    owner.enqueue(event(accepted, 2), &FILTER);
    assert_eq!(poll(&mut owner, &mut nor, false), Ok(None));

    loop {
        let (pool, state) = poll(&mut owner, &mut nor, true).unwrap().unwrap();
        assert_ne!(pool, damaged);

        if state == State::Idle {
            break;
        }

        assert_eq!(state, State::Pending);
    }

    assert_eq!(owner.quarantined(),                                None);
    assert_eq!(owner.service(damaged).volatile_event(0),           Some(failed));
    assert_eq!(owner.service(damaged).workload().committed_events, 0);
    assert_eq!(
        nor.starts,
        [
            (healthy, Operation::ProgramBody),
            (healthy, Operation::ProgramMarker)
        ]
    );
    let saved = record::inspect(&nor.pages[healthy], Store::Events)
                    .unwrap()
                    .unwrap();
    assert_eq!(saved.generation,   1);
    assert_eq!(saved.payload[..2], (accepted as u16).to_le_bytes());
    expected[healthy] = nor.pages[healthy];
    assert_eq!(nor.pages, expected);
}

#[test]
fn readback_failure_leaves_the_other_pool_schedulable() {
    for (failed, bad_event, healthy, good_event) in [
        (
            Pool::Critical,
            Kind::UsbControllerFault,
            Pool::Routine,
            Kind::BotReset,
        ),
        (
            Pool::Routine,
            Kind::BotReset,
            Pool::Critical,
            Kind::UsbControllerFault,
        ),
    ] {
        let mut owner   = pools();
        let mut nor     = Nor::default();
        let mut scratch = [0; PAGE_BYTES];
        owner.enqueue(event(bad_event, 1), &FILTER);

        for tick in 0..=5 {
            owner.poll(tick, true, &mut nor, &mut scratch).unwrap();

            if let Some((_, Operation::ProgramBody, image)) = nor.pending.as_mut() {
                image[0] ^= 1;
            }
        }

        let disabled = State::VolatileOnly(Fault::Readback);
        assert_eq!(owner.service(failed).state(), disabled);
        owner.enqueue(event(good_event, 2), &FILTER);

        for tick in 6..16 {
            owner.poll(tick, true, &mut nor, &mut scratch).unwrap();
        }

        assert_eq!(owner.poll(16, true, &mut nor, &mut scratch).unwrap(), None);
        assert_eq!(owner.service(healthy).workload().committed_events,    1);
        assert_eq!(owner.service(failed).workload().committed_events,     0);
        assert_eq!(owner.service(failed).state(),                         disabled);
        assert_eq!(
            owner.service(failed).volatile_event(0).unwrap().kind,
            bad_event
        );
    }
}

#[test]
fn crash_visibility_and_retirement_require_unambiguous_critical_history() {
    use mountweazle_core::{
        journal_pools::Archive,
        retained::{REPORT_BYTES, Retained},
        telemetry::ControllerLog,
    };
    // Seed the last committed crash directly. A lost acknowledgement can
    // replay it, but another panic must never replace it at generation MAX.
    let mut payload = [0; REPORT_BYTES + 4];
    payload[..4]                    .copy_from_slice(b"MWC1");
    payload[4..4 + CRASH_TEXT.len()].copy_from_slice(CRASH_TEXT);
    let other: &[u8] = b"CRITICAL Rust panic later fault\r\nprobe.rs:2:1 in run\r\n";

    for conflict in [false, true] {
        for incoming in [CRASH_TEXT, other] {
            let mut nor  = Nor::default();
            let mut log  = ControllerLog::new(1, pools());
            let mut copy = [0; REPORT_BYTES];
            let     slot = Retained::empty();
            assert!(slot.capture(incoming));
            let first = if conflict { 1 } else { u32::MAX - 1 };
            let last  = if conflict { 1 } else { u32::MAX };
            record::prepare(&mut nor.pages[0], Store::Events, first, &[0; 18]).unwrap();
            record::prepare(&mut nor.pages[1], Store::Events, last, &payload).unwrap();

            for page in &mut nor.pages[..CRITICAL_PAGES] {
                page[PAGE_BYTES - MARKER_BYTES..].fill(0);
            }

            let snapshot = log.pools.crash_snapshot(&nor, &mut copy);

            if conflict {
                assert_eq!(snapshot, Err(Error::Damaged));
            } else {
                assert_eq!(snapshot.unwrap(), CRASH_TEXT);
            }

            if !conflict && incoming == CRASH_TEXT {
                assert_eq!(log.archive(&slot, &nor, &mut copy), Ok(Archive::Verified));
                assert_eq!(log.archive(&slot, &nor, &mut copy), Ok(Archive::Empty));
                assert_eq!(log.runtime.pop().unwrap().kind,     Kind::CrashArchived);
                assert_eq!(slot.recover(&mut copy),             Ok(None));
            } else {
                let error = if conflict {
                    Error::Damaged
                } else {
                    Error::FullGeneration
                };

                for _ in 0..2 {
                    assert_eq!(log.archive(&slot, &nor, &mut copy).unwrap_err(), error);
                    assert_eq!(slot.recover(&mut copy).unwrap().unwrap().text(), incoming);
                }

                assert_eq!(log.runtime.pop().unwrap().kind, Kind::JournalUnavailable);
            }

            assert_eq!(log.runtime.pop(),            None);
            assert_eq!(log.pools.diagnostic_state(), State::Idle);
            assert!(nor.starts.is_empty());
        }
    }
}
