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
    fn start(&mut self, index: usize, op: Operation, prepared: &[u8]) -> Result<(), Fault> {
        assert!(self.pending.is_none());
        self.starts.push((index, op));
        self.pending = Some((index, op, prepared.try_into().unwrap()));
        Ok(())
    }
    fn completion(&mut self) -> Completion {
        if self.stuck {
            return Completion::Busy;
        }
        let (i, op, data) = self.pending.take().unwrap();
        match op {
            Operation::Erase => self.pages[i].fill(0xff),
            Operation::ProgramBody => {
                for (slot, b) in self.pages[i][..2046].iter_mut().zip(data) {
                    *slot &= b;
                }
            }
            Operation::ProgramMarker => self.pages[i][2046..].fill(0),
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
    let w = owner.service(Pool::Routine).workload();
    assert_eq!(
        (
            w.batches,
            w.committed_events,
            w.erase_starts,
            w.smallest_batch,
            w.largest_batch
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
    assert!(nor.pages[1].iter().all(|&b| b == 255));
    let mut erases = [0; 6];
    for (i, op) in nor.starts {
        if op == Operation::Erase {
            erases[i] += 1;
        }
    }
    assert_eq!(erases, [0, 0, 7, 7, 7, 7]);
    for (i, p) in nor.pages[2..].iter().enumerate() {
        let r = record::inspect(p, Store::Events).unwrap().unwrap();
        assert_eq!(r.generation, i as u32 + 29);
        assert_eq!(r.payload.len(), if i % 2 == 0 { 18 } else { 7 * 18 });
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
    assert!(storage.image.iter().flatten().all(|b| *b == 0));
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
