// SPDX-License-Identifier: MIT
use core::{cell::Cell, num::NonZeroU32};
use mountweazle_core::{
    events::{Event, Kind},
    flash_service::*,
    record::{self, Store},
};

struct Nor {
    pages: [[u8; 64]; 2],
    active: Option<(usize, Operation, [u8; 64])>,
    result: Option<Result<bool, Fault>>,
    launch_failure: Option<Fault>,
    starts: Vec<Operation>,
    reads: Cell<usize>,
    polls: usize,
}
impl Nor {
    fn new() -> Self {
        Self {
            pages: [[0xff; 64]; 2],
            active: None,
            result: None,
            launch_failure: None,
            starts: vec![],
            reads: Cell::new(0),
            polls: 0,
        }
    }
}
impl Flash for Nor {
    fn page(&self, index: usize) -> &[u8] {
        assert!(self.active.is_none());
        self.reads.set(self.reads.get() + 1);
        &self.pages[index]
    }
    fn start(&mut self, index: usize, op: Operation, image: &[u8]) -> Result<(), Fault> {
        assert!(self.active.is_none());
        self.starts.push(op);
        if let Some(f) = self.launch_failure.take() {
            return Err(f);
        }
        self.active = Some((index, op, image.try_into().unwrap()));
        Ok(())
    }
    fn completion(&mut self) -> Completion {
        self.polls += 1;
        let Some(outcome) = self.result.take() else {
            return Completion::Busy;
        };
        let (index, op, image) = self.active.take().unwrap();
        match outcome {
            Err(f) => Completion::Failed(f),
            Ok(apply) => {
                if apply {
                    match op {
                        Operation::Erase => self.pages[index].fill(0xff),
                        Operation::ProgramBody => {
                            self.pages[index][..62].copy_from_slice(&image[..62])
                        }
                        Operation::ProgramMarker => self.pages[index][62..].fill(0),
                    }
                }
                Completion::Done
            }
        }
    }
}
fn event(n: u32) -> Event {
    Event {
        kind: Kind::BotReset,
        boot_id: 1,
        sequence: n,
        uptime_us: 0,
    }
}
fn setup(retries: u8) -> (Service<4, 64>, Nor) {
    let mut service = Service::new(NonZeroU32::new(3).unwrap(), retries);
    let mut nor = Nor::new();
    // Valid older pages force slot zero to be erased for generation three.
    for (i, p) in nor.pages.iter_mut().enumerate() {
        record::prepare(p, Store::Events, i as u32 + 1, &[0; 18]).unwrap();
        p[62..].fill(0);
    }
    service.enqueue(event(7));
    service
        .begin(&nor.pages.each_ref().map(|p| p.as_slice()), &mut [0; 64])
        .unwrap();
    (service, nor)
}
#[test]
fn stuck_busy_quarantines_without_read_or_retry_even_after_late_completion() {
    let (mut s, mut f) = setup(2);
    assert_eq!(s.poll(10, false, &mut f), State::Pending);
    assert!(f.starts.is_empty());
    s.poll(11, true, &mut f);
    let reads = f.reads.get();
    for t in [11, 12, 13] {
        assert_eq!(s.poll(t, true, &mut f), State::Pending);
    }
    assert_eq!(
        s.poll(14, true, &mut f),
        State::VolatileOnly(Fault::BusyTimeout)
    );
    assert!(s.enqueue(event(8)));
    f.result = Some(Ok(true));
    let polls = f.polls;
    assert_eq!(
        s.poll(99, true, &mut f),
        State::VolatileOnly(Fault::BusyTimeout)
    );
    assert_eq!((f.reads.get(), f.polls), (reads, polls));
    assert_eq!(f.starts, [Operation::Erase]);
    assert_eq!(s.volatile_event(0), Some(event(7)));
    assert_eq!(s.volatile_event(1), Some(event(8)));
}
#[test]
fn errors_share_one_budget_and_protection_disables_immediately() {
    let (mut s, mut f) = setup(1);
    s.poll(0, true, &mut f);
    f.result = Some(Err(Fault::Erase));
    s.poll(1, true, &mut f);
    s.poll(2, true, &mut f);
    f.result = Some(Ok(true));
    s.poll(3, false, &mut f);
    s.poll(4, true, &mut f);
    f.result = Some(Err(Fault::Program));
    assert_eq!(s.poll(5, true, &mut f), State::VolatileOnly(Fault::Program));
    assert_eq!(
        f.starts,
        [Operation::Erase, Operation::Erase, Operation::ProgramBody]
    );
    assert_eq!(s.volatile_event(0), Some(event(7)));
    let (mut s, mut f) = setup(8);
    f.launch_failure = Some(Fault::Protection);
    assert_eq!(
        s.poll(10, true, &mut f),
        State::VolatileOnly(Fault::Protection)
    );
    assert!(s.begin(&[], &mut []).is_err());
    assert_eq!(f.starts.len(), 1);
}
#[test]
fn verify_each_stage_gate_retries_and_preserve_later_arrivals() {
    let (mut s, mut f) = setup(1);
    s.poll(0, true, &mut f);
    f.result = Some(Ok(false));
    assert_eq!(s.poll(1, true, &mut f), State::Pending);
    assert_eq!(s.poll(2, false, &mut f), State::Pending);
    assert_eq!(f.starts.len(), 1);
    assert!(s.enqueue(event(8)));
    for (i, op) in [
        Operation::Erase,
        Operation::ProgramBody,
        Operation::ProgramMarker,
    ]
    .into_iter()
    .enumerate()
    {
        s.poll(3 + i as u64 * 2, true, &mut f);
        assert_eq!(f.starts.last(), Some(&op));
        f.result = Some(Ok(true));
        s.poll(4 + i as u64 * 2, false, &mut f);
    }
    assert_eq!(s.state(), State::Idle);
    assert_eq!(s.volatile_event(0), Some(event(8)));
    assert_eq!(
        record::inspect(&f.pages[0], Store::Events)
            .unwrap()
            .unwrap()
            .generation,
        3
    );
}

#[test]
fn native_status_remains_available_when_flash_never_goes_idle() {
    use mountweazle_core::native_usb::DiagnosticPort;
    let (mut s, mut f) = setup(2);
    s.poll(0, true, &mut f);
    let state = s.poll(3, true, &mut f);
    let mut port = DiagnosticPort::default();
    assert_eq!(port.receive(0x05, b"STATUS\n", state), 0);
    assert_eq!(port.receive(0x02, b"STA", state), 3);
    assert_eq!(port.receive(0x02, b"TUS\r\nSTATUS\n", state), 5);
    assert_eq!(port.receive(0x02, b"STATUS\n", state), 0);
    assert_eq!(port.take_reply(0x84), None);
    assert_eq!(
        port.take_reply(0x83),
        Some(b"journal volatile: busy timeout\r\n".as_slice())
    );
    assert_eq!(port.receive(0x02, &[b'S'; 64], state), 64);
    assert_eq!(port.receive(0x02, b"STATUS\n", state), 7);
    assert_eq!(
        port.take_reply(0x83),
        Some(b"ERROR unknown command\r\n".as_slice())
    );
    assert_eq!(port.receive(0x02, b"STATUS\n", state), 7);
    assert_eq!(
        port.take_reply(0x83),
        Some(b"journal volatile: busy timeout\r\n".as_slice())
    );
    assert_eq!(f.polls, 1);
}

#[test]
fn marker_failure_and_false_success_never_retire_unconfirmed_events() {
    for outcome in [Err(Fault::Program), Ok(false)] {
        let (mut s, mut f) = setup(0);
        for t in [0, 2] {
            s.poll(t, true, &mut f);
            f.result = Some(Ok(true));
            s.poll(t + 1, true, &mut f);
        }
        s.poll(4, true, &mut f);
        assert_eq!(f.starts.last(), Some(&Operation::ProgramMarker));
        f.result = Some(outcome);
        let expected = outcome.err().unwrap_or(Fault::Readback);
        assert_eq!(s.poll(5, true, &mut f), State::VolatileOnly(expected));
        assert_eq!(s.volatile_event(0), Some(event(7)));
        assert!(
            record::inspect(&f.pages[0], Store::Events)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            record::inspect(&f.pages[1], Store::Events)
                .unwrap()
                .unwrap()
                .generation,
            2
        );
    }
}

#[test]
fn completion_first_seen_at_or_after_deadline_never_retires_a_batch() {
    for elapsed in [3, 4, u64::MAX - 10] {
        let (mut service, mut nor) = setup(2);
        assert_eq!(service.poll(10, true, &mut nor), State::Pending);
        let reads = nor.reads.get();
        nor.result = Some(Ok(true));
        assert_eq!(
            service.poll(10 + elapsed, true, &mut nor),
            State::VolatileOnly(Fault::BusyTimeout)
        );
        assert_eq!(nor.reads.get(), reads);
        assert_eq!(service.volatile_event(0), Some(event(7)));
        assert_eq!(nor.starts, [Operation::Erase]);
    }
}

#[test]
fn late_physical_marker_preserves_volatile_batch_until_cold_recovery() {
    let (mut s, mut f) = setup(1);
    for (start, operation) in [(0, Operation::Erase), (2, Operation::ProgramBody)] {
        s.poll(start, true, &mut f);
        assert_eq!(f.starts.last(), Some(&operation));
        f.result = Some(Ok(true));
        assert_eq!(s.poll(start + 1, true, &mut f), State::Pending);
    }
    s.poll(4, true, &mut f);
    assert_eq!(f.starts.last(), Some(&Operation::ProgramMarker));
    let reads = f.reads.get();
    f.result = Some(Ok(true));
    assert_eq!(
        s.poll(7, true, &mut f),
        State::VolatileOnly(Fault::BusyTimeout)
    );
    assert_eq!(reads, f.reads.get());
    assert_eq!(s.volatile_event(0), Some(event(7)));
    // A subsequent cold recovery may discover the valid record, even though
    // the expired operation was never acknowledged to the running service.
    assert_eq!(
        record::inspect(&f.pages[0], Store::Events)
            .unwrap()
            .unwrap()
            .generation,
        3
    );
}
