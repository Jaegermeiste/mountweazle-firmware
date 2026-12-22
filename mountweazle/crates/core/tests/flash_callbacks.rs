// SPDX-License-Identifier: MIT
//! Host-only two-page NOR model. The device finishing a command and the
//! software receiving its notification are independently scheduled events.
use mountweazle_core::{
    events::{Event, Kind},
    persistence::{Controller, JournalWriter, Submission},
    record::{self, Store},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Erase,
    ProgramBody,
    ProgramMarker,
}

impl Op {
    fn span(self, page: usize) -> std::ops::Range<usize> {
        match self {
            Self::Erase         => 0..page,
            Self::ProgramBody   => 0..page - 2,
            Self::ProgramMarker => page - 2..page,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ticket {
    submission: Submission,
    epoch     : u32,
    serial    : u32,
}

struct Command<const PAGE_BYTES: usize> {
    ticket: Ticket,
    slot  : usize,
    op    : Op,
    image : [u8; PAGE_BYTES],
}

struct Bench<const PAGE_BYTES: usize> {
    pages     : [[u8; PAGE_BYTES]; 2],
    writer    : JournalWriter<4, PAGE_BYTES>,
    hardware  : Option<Command<PAGE_BYTES>>,
    controller: Controller,
    waiting   : Option<Ticket>,
    epoch     : u32,
    serial    : u32,
}

impl<const PAGE_BYTES: usize> Bench<PAGE_BYTES> {
    fn new() -> Self {
        Self {
            pages     : [[0xff; PAGE_BYTES]; 2],
            writer    : JournalWriter::default(),
            hardware  : None,
            controller: Controller::default(),
            waiting   : None,
            epoch     : 1,
            serial    : 0,
        }
    }

    fn enqueue(&mut self, seq: u32) {
        assert!(self.writer.enqueue(Event {
            boot_id: self.epoch,
            sequence: seq,
            uptime_us: 0,
            kind: Kind::BotReset
        }));
    }

    fn begin(&mut self) {
        assert!(self.hardware.is_none() && self.waiting.is_none());
        self.writer
            .begin(
                &self.pages.each_ref().map(|page| page.as_slice()),
                &mut [0; 36],
            )
            .unwrap();
    }

    /// One cooperative poll. Even after invalidating a callback, wait for
    /// the previous physical command to stop before inspecting or writing.
    fn poll(&mut self) {
        if self.hardware.is_some() || self.waiting.is_some() {
            return;
        }

        let Some(plan) =  self.writer.pending() else {
            return;
        };
        let slot       =  plan.index;
        let page       = &self.pages[slot];

        if plan.verify_after_marker(page).is_ok() {
            self.writer.acknowledge(slot, page).unwrap();
            return;
        }

        let op = if plan.verify_before_marker(page).is_ok() {
            Op::ProgramMarker
        } else if page.iter().all(|byte| *byte == 0xff) {
            Op::ProgramBody
        } else {
            Op::Erase
        };

        self.serial = self.serial.checked_add(1).unwrap();
        let ticket = Ticket {
            submission: self.controller.submit().unwrap(),
            epoch     : self.epoch,
            serial    : self.serial,
        };
        self.hardware = Some(Command {
                            ticket,
                            slot,
                            op,
                            image: plan.prepared().try_into().unwrap(),
                        });
        self.waiting = Some(ticket);
    }

    /// Interrupted erase is modeled as an erased byte prefix. Body and marker
    /// programming may only clear bits. Odd cuts stress torn halfwords too.
    fn stop_hardware(&mut self, bytes: usize) -> Ticket {
        let command = self.hardware.take().unwrap();
        let span    = command.op.span(PAGE_BYTES);
        assert!(bytes <= span.len());

        for offset in span.take(bytes) {
            let cell = &mut self.pages[command.slot][offset];

            match command.op {
                Op::Erase => *cell = 0xff,

                Op::ProgramBody | Op::ProgramMarker => {
                    let desired = if command.op == Op::ProgramMarker {
                        0
                    } else {
                        command.image[offset]
                    };

                    assert_eq!(
                        *cell & desired,
                        desired,
                        "model forbids programming zero back to one"
                    );
                    *cell &= desired;
                }
            }
        }

        if self.waiting.is_none() {
            assert!(self.controller.drain(true));
        }

        command.ticket
    }

    fn deliver(&mut self, ticket: Ticket) -> bool {
        // Compare the shared implementation to the independent epoch model.
        let accepted = self
                           .controller
                           .complete(ticket.submission, self.hardware.is_none());
        assert_eq!(
            accepted,
            self.hardware.is_none() && self.waiting == Some(ticket)
        );

        if accepted {
            self.waiting = None;
            true
        } else {
            false
        }
    }

    fn finish_command(&mut self) {
        let length   = self.hardware.as_ref().unwrap().op.span(PAGE_BYTES).len();
        let callback = self.stop_hardware(length);
        assert!(self.deliver(callback));
    }

    fn finish_batch(&mut self) {
        for _ in 0..4 {
            self.poll();

            if self.writer.pending().is_none() {
                return;
            }

            self.finish_command();
        }

        panic!("batch exceeded erase, body, marker and readback sequence");
    }

    fn invalidate(&mut self, cold: bool) {
        self.controller.cancel();
        assert_eq!(
            self.controller.drain(self.hardware.is_none()),
            self.hardware.is_none()
        );
        self.epoch += 1;
        self.serial  = 0;
        self.waiting = None;

        if cold {
            self.writer = JournalWriter::default();
        }
    }

    fn newest(&self) -> u32 {
        self.pages
            .iter()
            .filter_map(|page| record::inspect(page, Store::Events).unwrap())
            .map(|record| record.generation)
            .max()
            .unwrap_or(0)
    }
}

fn exercise<const PAGE_BYTES: usize>(op: Op, cut: usize, cold: bool) {
    let mut bench = Bench::<PAGE_BYTES>::new();

    for seq in 1..=2 {
        bench.enqueue(seq);
        bench.begin();
        bench.finish_batch();
    }

    let prior = bench.pages[1]; // Generation 2, outside the page being recycled.
    bench.enqueue(3);
    bench.begin();
    bench.enqueue(4);
    bench.poll();

    while bench.hardware.as_ref().unwrap().op != op {
        bench.finish_command();
        bench.poll();
    }

    let stale = bench.waiting.unwrap();
    bench.invalidate(cold);
    bench.poll();
    assert_eq!(bench.hardware.as_ref().unwrap().ticket, stale); // still draining
    assert!(!bench.deliver(stale));
    assert_eq!(bench.stop_hardware(cut), stale);
    assert!(!bench.deliver(stale));

    let durable = if op == Op::ProgramMarker && cut == 2 {
        3
    } else {
        2
    };

    assert_eq!(bench.newest(), durable);
    assert_eq!(bench.pages[1], prior);

    if cold {
        assert!(bench.writer.pending().is_none());
        bench.enqueue(10);
        bench.begin();
        assert_eq!(bench.writer.pending().unwrap().generation, durable + 1);
    }

    bench.poll();
    assert!(!bench.deliver(stale)); // after reissue, including same slot/generation

    if bench.hardware.is_some() {
        let current = bench.hardware.as_ref().unwrap().ticket;
        assert!(current.epoch > stale.epoch);
        bench.finish_command();
        assert!(!bench.deliver(current)); // duplicate notification
    }

    bench.finish_batch();
    let final_gen = if cold { durable + 1 } else { 3 };
    assert_eq!(bench.newest(), final_gen);
    let stored = bench
                     .pages
                     .iter()
                     .filter_map(|page| record::inspect(page, Store::Events).unwrap())
                     .find(|record| record.generation == final_gen)
                     .unwrap();
    assert_eq!(stored.payload.len(), 18);
    let seq = if cold { 10u32 } else { 3 };
    assert_eq!(stored.payload[6..10], seq.to_le_bytes());

    if !cold {
        bench.begin();
        bench.finish_batch();
        let tail = record::inspect(&bench.pages[1], Store::Events)
                       .unwrap()
                       .unwrap();
        assert_eq!(tail.generation,     4);
        assert_eq!(tail.payload[6..10], 4u32.to_le_bytes());
    }
}

#[test]
fn every_byte_cut_during_ring_reuse_with_delayed_callbacks() {
    for op in [Op::Erase, Op::ProgramBody, Op::ProgramMarker] {
        for cut in 0..=op.span(64).len() {
            for cold in [false, true] {
                exercise::<64>(op, cut, cold);
            }
        }
    }
}

#[test]
fn production_geometry_boundary_cuts_with_delayed_callbacks() {
    for op in [Op::Erase, Op::ProgramBody, Op::ProgramMarker] {
        let     operation_bytes = op.span(2048).len();
        let mut cuts            = vec![
            0,
            1,
            2,
            operation_bytes / 2,
            operation_bytes - 1,
            operation_bytes,
        ];
        cuts.sort_unstable();
        cuts.dedup();

        for cut in cuts {
            for cold in [false, true] {
                exercise::<2048>(op, cut, cold);
            }
        }
    }
}

#[test]
fn old_notification_cannot_complete_a_reused_serial_after_retry() {
    let mut bench = Bench::<64>::new();
    bench.enqueue(1);
    bench.begin();
    bench.poll();
    let late = bench.stop_hardware(0); // Driver completion held in the host queue.
    bench.poll();
    assert!(bench.hardware.is_none()); // no second program while completion is pending
    bench.invalidate(false);
    bench.poll();
    let valid = bench.stop_hardware(62);
    assert_eq!(late.serial, valid.serial);
    assert_ne!(late.epoch, valid.epoch);
    assert!(!bench.deliver(late)); // hardware idle, same local serial
    assert_eq!(bench.waiting, Some(valid));
    assert!(bench.deliver(valid));
    bench.finish_batch();
    assert_eq!(bench.newest(), 1);
}
