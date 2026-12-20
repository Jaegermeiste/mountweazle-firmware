// SPDX-License-Identifier: MIT
use mountweazle_core::{
    events::{Event, Filter, Kind, Severity},
    flash_service::{Completion, Fault, Flash, Operation, State},
    journal_pools::{JournalFlash, JournalPools, Pool},
    persistence::Error,
    record::{self, Store},
};
use std::{cell::Cell, num::NonZeroU32};

type Pools = JournalPools<2, 4, 8, 2048>;
const FILTER: Filter = Filter {
    default: Severity::Warning,
    usb: None,
    journal: None,
};
struct Nor {
    pages: Vec<[u8; 2048]>,
    pending: Option<(usize, Operation, [u8; 2048])>,
    starts: Vec<(usize, Operation)>,
    reads: Cell<usize>,
    stuck: bool,
}
impl Default for Nor {
    fn default() -> Self {
        Self {
            pages: vec![[0xff; 2048]; 6],
            pending: None,
            starts: vec![],
            reads: Cell::new(0),
            stuck: false,
        }
    }
}
impl JournalFlash for Nor {
    fn page_count(&self) -> usize {
        self.pages.len()
    }
}
impl Flash for Nor {
    fn page(&self, index: usize) -> &[u8] {
        assert!(self.pending.is_none());
        self.reads.set(self.reads.get() + 1);
        &self.pages[index]
    }
    fn start(&mut self, index: usize, operation: Operation, prepared: &[u8]) -> Result<(), Fault> {
        assert!(self.pending.is_none());
        self.starts.push((index, operation));
        self.pending = Some((index, operation, prepared.try_into().unwrap()));
        Ok(())
    }
    fn completion(&mut self) -> Completion {
        if self.stuck {
            return Completion::Busy;
        }
        let (page_index, operation, data) = self.pending.take().unwrap();
        match operation {
            Operation::Erase => self.pages[page_index].fill(0xff),
            Operation::ProgramBody => {
                for (slot, byte) in self.pages[page_index][..2046].iter_mut().zip(data) {
                    *slot &= byte;
                }
            }
            Operation::ProgramMarker => self.pages[page_index][2046..].fill(0),
        }
        Completion::Done
    }
}
fn event(kind: Kind, sequence: u32) -> Event {
    Event {
        kind,
        sequence,
        boot_id: 1,
        uptime_us: sequence.into(),
    }
}
fn pools() -> Pools {
    Pools::new(NonZeroU32::new(3).unwrap(), 1).unwrap()
}

#[test]
fn measure_bursts_sparse_flushes_and_preserve_reserved_pages() {
    let (mut owner, mut nor) = (pools(), Nor::default());
    let mut scratch = [0; 2048];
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
            let result = owner.poll(tick, true, &mut nor, &mut scratch).unwrap();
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
    assert_eq!(owner.service(Pool::Routine).dropped(), 48);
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
        assert_eq!(record.generation, i as u32 + 29);
        assert_eq!(record.payload.len(), if i % 2 == 0 { 18 } else { 7 * 18 });
    }
}

#[test]
fn critical_arrival_cannot_hijack_busy_routine_controller() {
    let (mut owner, mut nor) = (pools(), Nor::default());
    let mut scratch = [0; 2048];
    owner.enqueue(event(Kind::BotReset, 1), &FILTER);
    nor.pages.pop();
    assert_eq!(
        owner.poll(0, true, &mut nor, &mut scratch),
        Err(Error::Size)
    );
    assert!(nor.starts.is_empty());
    nor.pages.push([0xff; 2048]);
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
    assert_eq!(nor.reads.get(), reads);
    assert_eq!(nor.starts, [(2, Operation::ProgramBody)]);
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
    let layout = Layout {
        series: AT32F403A_SERIES,
        sram_kib: EXTENDED_SRAM_KIB,
        bss_end: 0x2000_8000,
        ring_start: 0x2000_8000,
        ring_bytes: 128 * 1024,
    };
    let mut arena = Arena::new(layout, BASE, &mut memory).unwrap();
    let storage = arena.storage().unwrap();
    assert_eq!(arena.remaining(), 56 * 1024);
    assert!(storage.image.iter().flatten().all(|byte| *byte == 0));
    assert_eq!(storage.journal, &[0; 2048]);
    let mut workspace = Workspace::empty();
    let mut volume = Volume::new(b"status", b"active", &mut workspace).unwrap();
    volume.write(8, &[0x52; 512]).unwrap();
    let erased: Bank = [[0xff; 2048]; 3];
    assert_eq!(
        diagnostic_store::prepare(&volume, [&erased; 2], None, storage.image),
        Ok((0, 1))
    );
    let mut readback = *storage.image;
    let (mut owner, mut nor) = (pools(), Nor::default());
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
    readback[2][2046..].fill(0);
    diagnostic_store::verify(storage.image, &readback, true).unwrap();
    assert!(memory[8192..].iter().all(|byte| *byte == 0xa5));
}

// Capacity sensitivity only. No choice of physical addresses or production split.
const SETTINGS_PAGES: usize = 2;
const DIAGNOSTIC_PAGES: usize =
    2 * size_of::<mountweazle_core::diagnostic_store::Bank>() / record::PAGE_BYTES;
const CRITICAL_PAGES: usize = 2;
const RECEIPT_PAGES: usize = 2;
const NON_ROUTINE: usize = RECEIPT_PAGES + SETTINGS_PAGES + DIAGNOSTIC_PAGES + CRITICAL_PAGES;
const BATCHES: usize = 128;

fn rotation<const ROUTINE: usize>(available: usize, arrivals: usize) {
    assert_eq!(NON_ROUTINE + ROUTINE, available);
    let mut owner = JournalPools::<CRITICAL_PAGES, ROUTINE, 8, { record::PAGE_BYTES }>::new(
        NonZeroU32::new(8).unwrap(),
        0,
    )
    .unwrap();
    let mut nor = Nor {
        pages: vec![[0xff; record::PAGE_BYTES]; CRITICAL_PAGES + ROUTINE],
        ..Nor::default()
    };
    let mut scratch = [0; record::PAGE_BYTES];
    let mut tick = 0;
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
    let service = owner.service(Pool::Routine);
    let accepted = arrivals.min(7);
    assert_eq!(service.dropped() as usize, BATCHES * (arrivals - accepted));
    assert_eq!(service.workload().erase_starts as usize, BATCHES - ROUTINE);
    assert_eq!(
        service.workload().committed_events as usize,
        BATCHES * accepted
    );
    let fault = record::inspect(&nor.pages[0], Store::Events)
        .unwrap()
        .unwrap();
    assert_eq!(fault.generation, 1);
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
        JournalPools::<2, 85, 8, 2048>::new(timeout, 0).err(),
        JournalPools::<2, 77, 8, 2048>::new(timeout, 0).err(),
        JournalPools::<2, 44, 8, 2048>::new(timeout, 0).err(),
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
        let result = owner.poll(0, true, &mut nor, &mut [0; 2048]);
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
    let mut owner = pools();
    let mut nor = Nor::default();
    let mut scratch = [0; record::PAGE_BYTES];
    let mut composite = Composite::default();
    assert!(composite.configure(2));
    let port = composite.diagnostics().unwrap();
    let mut status = |state| {
        let ticket = port.arm_out().unwrap();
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
    let mut buffer = [0; size_of::<Sector>()];
    let earlier = owner.stats(&mut buffer);
    assert!(
        earlier.ends_with(b"routine,00000000,00000001,00000007,00000002,00000007,00000007\r\n")
    );
    owner.enqueue(event(Kind::UsbControllerFault, 10), &FILTER);
    owner.poll(10, true, &mut nor, &mut scratch).unwrap();
    nor.stuck = true;
    let reads = nor.reads.get();
    let starts = nor.starts.len();
    owner.poll(13, true, &mut nor, &mut scratch).unwrap();
    assert_eq!(
        status(owner.diagnostic_state()),
        b"journal volatile: busy timeout\r\n"
    );
    let mut later = [0; size_of::<Sector>()];
    assert_eq!(owner.stats(&mut later), earlier);
    assert_eq!((nor.reads.get(), nor.starts.len()), (reads, starts));
}

// Independent host ledger for EXP-16. Keep each accepted event until the
// simulated controller completes its marker and the service verifies the page.
#[derive(Default, Debug)]
struct Ledger {
    pending: std::collections::VecDeque<(Event, u64)>,
    committed: u32,
    batches: u32,
    dropped: u32,
    max_wait: u64,
    smallest: Option<usize>,
    largest: usize,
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
        self.largest = self.largest.max(rows.len());
        for row in rows {
            let (expected, arrival) = self.pending.pop_front().unwrap();
            assert_eq!(row[..2], (expected.kind as u16).to_le_bytes());
            assert_eq!(row[2..6], expected.boot_id.to_le_bytes());
            assert_eq!(row[6..10], expected.sequence.to_le_bytes());
            assert_eq!(row[10..], expected.uptime_us.to_le_bytes());
            self.committed += 1;
            self.max_wait = self.max_wait.max(tick - arrival);
        }
    }
}

fn replay<const DEPTH: usize>(completion_ticks: u64, window_period: u64) -> [Ledger; 2] {
    const ROUTINE_PAGES: usize = 4;
    const ARRIVAL_TICKS: u64 = 128;
    const FAULT_PERIOD: u64 = 16;
    const BURST_TICK: u64 = ARRIVAL_TICKS / 2;
    const EXTRA_FAULTS: usize = 8;
    const DRAIN_BUDGET: u64 = 256;
    const TIMEOUT_TICKS: u32 = 8;
    let mut pools =
        JournalPools::<CRITICAL_PAGES, ROUTINE_PAGES, DEPTH, { record::PAGE_BYTES }>::new(
            NonZeroU32::new(TIMEOUT_TICKS).unwrap(),
            0,
        )
        .unwrap();
    let mut nor = Nor::default();
    let mut scratch = [0; record::PAGE_BYTES];
    let mut sequence = 0;
    let mut ready_at = 0;
    let mut ledgers = [Ledger::default(), Ledger::default()];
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
            assert_eq!(service.dropped(), ledger.dropped);
            assert_eq!(service.workload().committed_events, ledger.committed);
            assert_eq!(service.workload().batches, ledger.batches);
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
            let (critical, routine) = erases.split_at(CRITICAL_PAGES);
            let mut expected = String::from(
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
        (1, 1, 9, [(1, 55), (0, 47), (0, 40), (0, 8)]),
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
            assert_eq!(faults.committed + faults.dropped, 16);
            assert_eq!(routine.committed + routine.dropped, 128);
            assert_eq!((faults.dropped, routine.dropped), expected);
            assert_eq!(faults.max_wait, fault_wait);
        }
    }
}
