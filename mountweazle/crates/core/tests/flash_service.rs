// SPDX-License-Identifier: MIT
use core::{cell::Cell, num::NonZeroU32};
use mountweazle_core::{
    events::{Event, Kind},
    flash_service::*,
    record::{self, Store},
};

struct Nor {
    pages         : [[u8; 64]; 2],
    active        : Option<(usize, Operation, [u8; 64])>,
    result        : Option<Result<bool, Fault>>,
    launch_failure: Option<Fault>,
    detached      : bool,
    starts        : Vec<Operation>,
    reads         : Cell<usize>,
    polls         : usize,
}

impl Nor {
    fn new() -> Self {
        Self {
            pages         : [[0xff; 64]; 2],
            active        : None,
            result        : None,
            launch_failure: None,
            detached      : false,
            starts        : vec![],
            reads         : Cell::new(0),
            polls         : 0,
        }
    }
}

impl Flash for Nor {
    fn requires_erase(&self) -> bool {
        self.detached && self.starts.is_empty()
    }

    fn page(&self, index: usize) -> &[u8] {
        assert!(self.active.is_none());
        self.reads.set(self.reads.get() + 1);
        &self.pages[index]
    }

    fn start(&mut self, index: usize, op: Operation, image: &[u8]) -> Result<(), Fault> {
        assert!(self.active.is_none());
        self.starts.push(op);

        if let Some(fault) = self.launch_failure.take() {
            return Err(fault);
        }

        self.active = Some((index, op, image.try_into().unwrap()));
        Ok(())
    }

    fn completion(&mut self) -> Completion {
        self.polls += 1;
        let Some(outcome)      = self.result.take() else {
            return Completion::Busy;
        };
        let (index, op, image) = self.active.take().unwrap();

        match outcome {
            Err(fault) => Completion::Failed(fault),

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

fn event(sequence: u32) -> Event {
    Event {
        kind   : Kind::BotReset,
        boot_id: 1,
        sequence,
        uptime_us: 0,
    }
}

fn setup(retries: u8) -> (Service<4, 64>, Nor) {
    let mut service = Service::new(NonZeroU32::new(3).unwrap(), retries);
    let mut nor     = Nor::new();

    // Valid older pages force slot zero to be erased for generation three.
    for (i, page) in nor.pages.iter_mut().enumerate() {
        record::prepare(page, Store::Events, i as u32 + 1, &[0; 18]).unwrap();
        page[62..].fill(0);
    }

    service.enqueue(event(7));
    service
        .begin(
            &nor.pages.each_ref().map(|page| page.as_slice()),
            &mut [0; 64],
        )
        .unwrap();
    (service, nor)
}

#[test]
fn matching_prepared_body_cannot_bypass_detached_erase() {
    let (mut service, mut flash) = setup(0);
    service.poll(1, true, &mut flash);
    let (slot, operation, prepared) = flash.active.take().unwrap();
    assert_eq!(operation, Operation::Erase);

    // An interrupted boot left the exact body with its marker erased.
    for detached in [false, true] {
        let (mut fresh, mut backend) = setup(0);
        backend.pages[slot] = prepared;
        backend.detached    = detached;
        assert_eq!(fresh.poll(1, false, &mut backend), State::Pending);
        assert!(backend.starts.is_empty());
        assert_eq!(fresh.poll(2, true, &mut backend), State::Pending);

        let expected = if detached {
            Operation::Erase
        } else {
            Operation::ProgramMarker
        };

        assert_eq!(backend.starts, [expected]);
    }
}

#[test]
fn stuck_busy_quarantines_without_read_or_retry_even_after_late_completion() {
    let (mut service, mut flash) = setup(2);
    assert_eq!(service.poll(10, false, &mut flash), State::Pending);
    assert!(flash.starts.is_empty());
    service.poll(11, true, &mut flash);
    let reads = flash.reads.get();

    for now in [11, 12, 13] {
        assert_eq!(service.poll(now, true, &mut flash), State::Pending);
    }

    assert_eq!(
        service.poll(14, true, &mut flash),
        State::VolatileOnly(Fault::BusyTimeout)
    );
    assert!(service.enqueue(event(8)));
    flash.result = Some(Ok(true));
    let polls = flash.polls;
    assert_eq!(
        service.poll(99, true, &mut flash),
        State::VolatileOnly(Fault::BusyTimeout)
    );
    assert_eq!((flash.reads.get(), flash.polls), (reads, polls));
    assert_eq!(flash.starts,                     [Operation::Erase]);
    assert_eq!(service.volatile_event(0),        Some(event(7)));
    assert_eq!(service.volatile_event(1),        Some(event(8)));
}

#[test]
fn errors_share_one_budget_and_protection_disables_immediately() {
    let (mut service, mut flash) = setup(1);
    service.poll(0, true, &mut flash);
    flash.result = Some(Err(Fault::Erase));
    service.poll(1, true, &mut flash);
    service.poll(2, true, &mut flash);
    flash.result = Some(Ok(true));
    service.poll(3, false, &mut flash);
    service.poll(4, true,  &mut flash);
    flash.result = Some(Err(Fault::Program));
    assert_eq!(
        service.poll(5, true, &mut flash),
        State::VolatileOnly(Fault::Program)
    );
    assert_eq!(
        flash.starts,
        [Operation::Erase, Operation::Erase, Operation::ProgramBody]
    );
    assert_eq!(service.volatile_event(0), Some(event(7)));
    let (mut service, mut flash) = setup(8);
    flash.launch_failure = Some(Fault::Protection);
    assert_eq!(
        service.poll(10, true, &mut flash),
        State::VolatileOnly(Fault::Protection)
    );
    assert!(service.begin(&[], &mut []).is_err());
    assert_eq!(flash.starts.len(), 1);
}

#[test]
fn verify_each_stage_gate_retries_and_preserve_later_arrivals() {
    let (mut service, mut flash) = setup(1);
    service.poll(0, true, &mut flash);
    flash.result = Some(Ok(false));
    assert_eq!(service.poll(1, true, &mut flash),  State::Pending);
    assert_eq!(service.poll(2, false, &mut flash), State::Pending);
    assert_eq!(flash.starts.len(),                 1);
    assert!(service.enqueue(event(8)));

    for (i, op) in [
        Operation::Erase,
        Operation::ProgramBody,
        Operation::ProgramMarker,
    ]
    .into_iter()
    .enumerate()
    {
        service.poll(3 + i as u64 * 2, true, &mut flash);
        assert_eq!(flash.starts.last(), Some(&op));
        flash.result = Some(Ok(true));
        service.poll(4 + i as u64 * 2, false, &mut flash);
    }

    assert_eq!(service.state(),           State::Idle);
    assert_eq!(service.volatile_event(0), Some(event(8)));
    assert_eq!(
        record::inspect(&flash.pages[0], Store::Events)
            .unwrap()
            .unwrap()
            .generation,
        3
    );
}

#[test]
fn native_status_remains_available_when_flash_never_goes_idle() {
    use mountweazle_core::native_usb::DiagnosticPort;
    let (mut service, mut flash) = setup(2);
    service.poll(0, true, &mut flash);
    let     state = service.poll(3, true, &mut flash);
    let mut port  = DiagnosticPort::default();
    assert_eq!(port.receive(0x05, b"STATUS\n", state),        0);
    assert_eq!(port.receive(0x02, b"STA", state),             3);
    assert_eq!(port.receive(0x02, b"TUS\r\nSTATUS\n", state), 5);
    assert_eq!(port.receive(0x02, b"STATUS\n", state),        0);
    assert_eq!(port.take_reply(0x84),                         None);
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
    assert_eq!(flash.polls, 1);
}

#[test]
fn marker_failure_and_false_success_never_retire_unconfirmed_events() {
    for outcome in [Err(Fault::Program), Ok(false)] {
        let (mut service, mut flash) = setup(0);

        for now in [0, 2] {
            service.poll(now, true, &mut flash);
            flash.result = Some(Ok(true));
            service.poll(now + 1, true, &mut flash);
        }

        service.poll(4, true, &mut flash);
        assert_eq!(flash.starts.last(), Some(&Operation::ProgramMarker));
        flash.result = Some(outcome);
        let expected = outcome.err().unwrap_or(Fault::Readback);
        assert_eq!(
            service.poll(5, true, &mut flash),
            State::VolatileOnly(expected)
        );
        assert_eq!(service.volatile_event(0), Some(event(7)));
        assert!(
            record::inspect(&flash.pages[0], Store::Events)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            record::inspect(&flash.pages[1], Store::Events)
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
        assert_eq!(nor.reads.get(),           reads);
        assert_eq!(service.volatile_event(0), Some(event(7)));
        assert_eq!(nor.starts,                [Operation::Erase]);
    }
}

#[test]
fn late_physical_marker_preserves_volatile_batch_until_cold_recovery() {
    let (mut service, mut flash) = setup(1);

    for (start, operation) in [(0, Operation::Erase), (2, Operation::ProgramBody)] {
        service.poll(start, true, &mut flash);
        assert_eq!(flash.starts.last(), Some(&operation));
        flash.result = Some(Ok(true));
        assert_eq!(service.poll(start + 1, true, &mut flash), State::Pending);
    }

    service.poll(4, true, &mut flash);
    assert_eq!(flash.starts.last(), Some(&Operation::ProgramMarker));
    let reads = flash.reads.get();
    flash.result = Some(Ok(true));
    assert_eq!(
        service.poll(7, true, &mut flash),
        State::VolatileOnly(Fault::BusyTimeout)
    );
    assert_eq!(reads,                     flash.reads.get());
    assert_eq!(service.volatile_event(0), Some(event(7)));
    // A subsequent cold recovery may discover the valid record, even though
    // the expired operation was never acknowledged to the running service.
    assert_eq!(
        record::inspect(&flash.pages[0], Store::Events)
            .unwrap()
            .unwrap()
            .generation,
        3
    );
}

#[test]
fn lost_marker_notification_recovers_by_readback_without_another_program() {
    let (mut service, mut flash) = setup(1);

    for tick in [0, 2] {
        service.poll(tick, true, &mut flash);
        flash.result = Some(Ok(true));
        service.poll(tick + 1, false, &mut flash);
    }

    service.poll(4, true, &mut flash);
    let (index, operation, _) = flash.active.unwrap();
    assert_eq!(operation, Operation::ProgramMarker);
    // A real marker followed by a controller error leaves uncertain completion.
    flash.pages[index][62..].fill(0);
    flash.result = Some(Err(Fault::Program));
    assert_eq!(service.poll(5, false, &mut flash),  State::Pending);
    assert_eq!(service.poll(6, false, &mut flash),  State::Idle);
    assert_eq!(flash.starts.len(),                  3);
    assert_eq!(service.workload().committed_events, 1);
}

#[test]
fn truncated_idle_readback_disables_writes() {
    struct Short;
    impl Flash for Short {
        fn start(&mut self, _: usize, _: Operation, _: &[u8]) -> Result<(), Fault> {
            panic!("unexpected write")
        }

        fn completion(&mut self) -> Completion {
            panic!("nothing outstanding")
        }

        fn page(&self, _: usize) -> &[u8] {
            &[0; 63]
        }
    }
    let (mut service, _) = setup(0);
    assert_eq!(
        service.poll(0, true, &mut Short),
        State::VolatileOnly(Fault::Readback)
    );
    assert_eq!(service.volatile_event(0), Some(event(7)));
}

#[test]
fn reversed_clock_quarantines_before_readback_even_if_idle() {
    let (mut service, mut flash) = setup(1);
    service.poll(100, true, &mut flash);
    let reads = flash.reads.get();
    flash.result = Some(Ok(true));
    assert_eq!(
        service.poll(99, true, &mut flash),
        State::VolatileOnly(Fault::BusyTimeout)
    );
    assert_eq!(flash.reads.get(), reads);
    assert_eq!(flash.starts,      [Operation::Erase]);
}
