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
            Self::Erase => 0..page,
            Self::ProgramBody => 0..page - 2,
            Self::ProgramMarker => page - 2..page,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ticket {
    submission: Submission,
    epoch: u32,
    serial: u32,
}

struct Command<const P: usize> {
    ticket: Ticket,
    slot: usize,
    op: Op,
    image: [u8; P],
}

struct Bench<const P: usize> {
    pages: [[u8; P]; 2],
    writer: JournalWriter<4, P>,
    hardware: Option<Command<P>>,
    controller: Controller,
    waiting: Option<Ticket>,
    epoch: u32,
    serial: u32,
}

impl<const P: usize> Bench<P> {
    fn new() -> Self {
        Self {
            pages: [[0xff; P]; 2],
            writer: JournalWriter::default(),
            hardware: None,
            controller: Controller::default(),
            waiting: None,
            epoch: 1,
            serial: 0,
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
            .begin(&self.pages.each_ref().map(|p| p.as_slice()), &mut [0; 36])
            .unwrap();
    }
    /// One cooperative poll. Even after invalidating a callback, wait for
    /// the previous physical command to stop before inspecting or writing.
    fn poll(&mut self) {
        if self.hardware.is_some() || self.waiting.is_some() {
            return;
        }
        let Some(plan) = self.writer.pending() else {
            return;
        };
        let slot = plan.index;
        let page = &self.pages[slot];
        if plan.verify_after_marker(page).is_ok() {
            self.writer.acknowledge(slot, page).unwrap();
            return;
        }
        let op = if plan.verify_before_marker(page).is_ok() {
            Op::ProgramMarker
        } else if page.iter().all(|b| *b == 0xff) {
            Op::ProgramBody
        } else {
            Op::Erase
        };
        self.serial = self.serial.checked_add(1).unwrap();
        let ticket = Ticket {
            submission: self.controller.submit().unwrap(),
            epoch: self.epoch,
            serial: self.serial,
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
        let span = command.op.span(P);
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
        let length = self.hardware.as_ref().unwrap().op.span(P).len();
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
        self.serial = 0;
        self.waiting = None;
        if cold {
            self.writer = JournalWriter::default();
        }
    }
    fn newest(&self) -> u32 {
        self.pages
            .iter()
            .filter_map(|p| record::inspect(p, Store::Events).unwrap())
            .map(|r| r.generation)
            .max()
            .unwrap_or(0)
    }
}

fn exercise<const P: usize>(op: Op, cut: usize, cold: bool) {
    let mut b = Bench::<P>::new();
    for seq in 1..=2 {
        b.enqueue(seq);
        b.begin();
        b.finish_batch();
    }
    let prior = b.pages[1]; // Generation 2, outside the page being recycled.
    b.enqueue(3);
    b.begin();
    b.enqueue(4);
    b.poll();
    while b.hardware.as_ref().unwrap().op != op {
        b.finish_command();
        b.poll();
    }
    let stale = b.waiting.unwrap();
    b.invalidate(cold);
    b.poll();
    assert_eq!(b.hardware.as_ref().unwrap().ticket, stale); // still draining
    assert!(!b.deliver(stale));
    assert_eq!(b.stop_hardware(cut), stale);
    assert!(!b.deliver(stale));
    let durable = if op == Op::ProgramMarker && cut == 2 {
        3
    } else {
        2
    };
    assert_eq!(b.newest(), durable);
    assert_eq!(b.pages[1], prior);
    if cold {
        assert!(b.writer.pending().is_none());
        b.enqueue(10);
        b.begin();
        assert_eq!(b.writer.pending().unwrap().generation, durable + 1);
    }
    b.poll();
    assert!(!b.deliver(stale)); // after reissue, including same slot/generation
    if b.hardware.is_some() {
        let current = b.hardware.as_ref().unwrap().ticket;
        assert!(current.epoch > stale.epoch);
        b.finish_command();
        assert!(!b.deliver(current)); // duplicate notification
    }
    b.finish_batch();
    let final_gen = if cold { durable + 1 } else { 3 };
    assert_eq!(b.newest(), final_gen);
    let stored = b
        .pages
        .iter()
        .filter_map(|p| record::inspect(p, Store::Events).unwrap())
        .find(|r| r.generation == final_gen)
        .unwrap();
    assert_eq!(stored.payload.len(), 18);
    let seq = if cold { 10u32 } else { 3 };
    assert_eq!(stored.payload[6..10], seq.to_le_bytes());
    if !cold {
        b.begin();
        b.finish_batch();
        let tail = record::inspect(&b.pages[1], Store::Events)
            .unwrap()
            .unwrap();
        assert_eq!(tail.generation, 4);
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
        let n = op.span(2048).len();
        let mut cuts = vec![0, 1, 2, n / 2, n - 1, n];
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
    let mut b = Bench::<64>::new();
    b.enqueue(1);
    b.begin();
    b.poll();
    let late = b.stop_hardware(0); // Driver completion held in the host queue.
    b.poll();
    assert!(b.hardware.is_none()); // no second program while completion is pending
    b.invalidate(false);
    b.poll();
    let valid = b.stop_hardware(62);
    assert_eq!(late.serial, valid.serial);
    assert_ne!(late.epoch, valid.epoch);
    assert!(!b.deliver(late)); // hardware idle, same local serial
    assert_eq!(b.waiting, Some(valid));
    assert!(b.deliver(valid));
    b.finish_batch();
    assert_eq!(b.newest(), 1);
}
