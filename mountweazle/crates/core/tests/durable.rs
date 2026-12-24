// SPDX-License-Identifier: MIT
//! Persistent medium survives controller reconstruction. No physical flash.
use mountweazle_core::{
    arena::AT32F403A_SERIES,
    durable::{Controller, Medium},
    flash_layout::{Plan, STORE_BASE, STORE_PAGES},
    flash_service::{Completion, Fault, Flash, Operation},
    journal_pools::JournalFlash,
    record::{self, PAGE_BYTES, Store},
    settings::{self, Limits},
    settings_writer::Writer,
};
use std::num::NonZeroU32;

type  Page             = [u8; PAGE_BYTES];
const MARKER  : usize  = PAGE_BYTES - 2;
const SETTINGS: &[u8]  = b"[system]\nschema_version=2\n\
    [drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=p\n[profile.p]\nhead_settle_ms=4\n";
const LIMITS  : Limits = [Some(2..=8), None];

struct Nor {
    needs_erase: bool,
    pages      : Vec<Page>,
    writes     : Vec<(usize, usize)>,
    fail       : Option<usize>,
}

impl Nor {
    fn new() -> Self {
        Self {
            needs_erase: false,
            pages      : vec![[0xff; PAGE_BYTES]; STORE_PAGES],
            writes     : vec![],
            fail       : None,
        }
    }

    fn open<'a>(&'a mut self, transfer: &'a mut Page) -> Controller<'a, &'a mut Self> {
        let layout = Plan::checked(AT32F403A_SERIES, 256, PAGE_BYTES, STORE_BASE, 2, 3).unwrap();
        Controller::new(layout, self, transfer)
    }
}

impl Medium for &mut Nor {
    fn requires_erase(&self) -> bool {
        self.needs_erase
    }

    fn read(&self, page: usize) -> &Page {
        &self.pages[page]
    }

    fn erase(&mut self, page: usize) -> Result<(), Fault> {
        self.pages[page].fill(0xff);
        self.needs_erase = false;
        Ok(())
    }

    fn program(&mut self, page: usize, offset: usize, value: u16) -> Result<(), Fault> {
        assert!(offset.is_multiple_of(2));
        assert_ne!(value, u16::MAX);
        assert_eq!(self.pages[page][offset..offset + 2], [0xff; 2]);

        if self.fail == Some(offset) {
            return Err(Fault::Program);
        }

        self.writes.push((page, offset));
        self.pages[page][offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        Ok(())
    }
}

#[test]
fn reject_unowned_ranges_and_wrong_record_before_erase() {
    let mut nor      = Nor::new();
    let mut transfer = [0; PAGE_BYTES];
    let mut image    = [0; PAGE_BYTES];
    record::prepare(&mut image, Store::Events, 1, b"log").unwrap();
    let mut device = nor.open(&mut transfer);
    assert_eq!(
        device.settings().start(0, Operation::Erase, &image),
        Err(Fault::Protection)
    );
    assert!(device.settings().page(2).is_empty());
    let mut journal = device.journal();
    assert!(journal.yield_after_page());
    assert!(journal.accepts_partition(2, 3));
    assert!(!journal.accepts_partition(3, 2));
    assert!(!journal.accepts_partition(2, 4));
    assert_eq!(journal.page_count(), 5);
    assert!(journal.page(5).is_empty());
    assert_eq!(
        journal.start(usize::MAX, Operation::Erase, &image),
        Err(Fault::Protection)
    );
    assert_eq!(
        journal.start(0, Operation::Erase, &image[..8]),
        Err(Fault::Protection)
    );
    assert_eq!(
        journal.start(0, Operation::ProgramMarker, &image),
        Err(Fault::Readback)
    );
    assert!(matches!(
        journal.completion(),
        Completion::Failed(Fault::Protection)
    ));
    image[MARKER] = 0;
    assert_eq!(
        journal.start(0, Operation::Erase, &image),
        Err(Fault::Protection)
    );
    assert!(nor.writes.is_empty());
}

#[test]
fn journal_ranges_freeze_the_input_and_exclude_other_clients() {
    let mut nor      = Nor::new();
    let mut transfer = [0; PAGE_BYTES];
    let mut image    = [0; PAGE_BYTES];
    record::prepare(&mut image, Store::Events, 3, b"log").unwrap();
    let mut device = nor.open(&mut transfer);

    for index in [0, 1, 2, 4] {
        device
            .journal()
            .start(index, Operation::ProgramBody, &image)
            .unwrap();
        image[0] = 0;
        assert!(device.settings().page(0).is_empty());
        assert!(matches!(
            device.settings().progress(true),
            Completion::Failed(Fault::Protection)
        ));
        let mut log = device.journal();
        assert_eq!(
            log.start(index, Operation::Erase, &image),
            Err(Fault::Protection)
        );

        for _ in 0..MARKER / 2 - 1 {
            assert!(matches!(log.progress(true), Completion::Busy));
        }

        assert!(matches!(log.completion(), Completion::Busy));
        assert!(matches!(log.progress(true), Completion::Done));
        image[0] = b'M';
        assert_eq!(log.page(index), image);
        assert_eq!(
            log.start(index, Operation::ProgramBody, &image),
            Err(Fault::Program)
        );
        log.start(index, Operation::ProgramMarker, &image).unwrap();
        assert!(matches!(log.completion(), Completion::Done));
    }

    let committed: Vec<_> = nor
                                .writes
                                .iter()
                                .filter(|(_, offset)| *offset == MARKER)
                                .map(|(page, _)| *page)
                                .collect();
    assert_eq!(committed, [8, 9, 10, 12]);

    for (index, page) in nor.pages.iter().enumerate() {
        if !committed.contains(&index) {
            assert_eq!(*page, [0xff; PAGE_BYTES]);
        }
    }
}

#[test]
fn restart_after_failed_or_completed_programming_selects_only_a_committed_set() {
    let mut nor      = Nor::new();
    let mut transfer = [0; PAGE_BYTES];
    let mut image    = [0; PAGE_BYTES];
    record::prepare(&mut nor.pages[0], Store::Settings, 7, SETTINGS).unwrap();
    nor.pages[0][MARKER..].fill(0);
    let     old = nor.pages[0];
    let mut new = SETTINGS.to_vec();
    new.extend_from_slice(b"[diagnostics]\nvisibility=Disabled\n");

    for failure in [Some(0), Some(12), Some(MARKER), None] {
        nor.fail = failure;
        nor.pages[1].fill(0x55);
        nor.writes.clear();
        let mut device = nor.open(&mut transfer);
        let mut writer = Writer::new(&mut image, NonZeroU32::new(2048).unwrap());
        let mut view   = device.settings();
        writer
            .prepare_bytes([view.page(0), view.page(1)], Some(7), &new, &LIMITS)
            .unwrap();

        for tick in 0..1100 {
            let result = writer.poll(&mut view, tick, tick != 7, &LIMITS);

            if failure.is_some() && result.is_err() {
                assert!(writer.reserved());
                break;
            }

            if let Some(generation) = result.unwrap() {
                assert_eq!(generation, 8);
                break;
            }
        }

        assert_eq!(nor.pages[0], old);
        let (generation, candidate) = settings::recover(&old, &nor.pages[1], &LIMITS)
                                          .unwrap()
                                          .unwrap();

        if failure.is_some() {
            assert_eq!(generation,             7);
            assert_eq!(nor.pages[1][MARKER..], [0xff; 2]);
        } else {
            assert_eq!(generation,            8);
            assert_eq!(candidate.diagnostics, settings::Diagnostics::Disabled);
            assert_eq!(nor.writes.last(),     Some(&(1, MARKER)));
        }
    }
}

#[test]
fn journal_failure_releases_only_after_a_terminal_result() {
    let mut nor = Nor::new();
    nor.fail = Some(0);
    let mut transfer = [0; PAGE_BYTES];
    let mut image    = [0; PAGE_BYTES];
    record::prepare(&mut image, Store::Events, 1, b"batch").unwrap();
    let mut device = nor.open(&mut transfer);
    let mut log    = device.journal();
    log.start(2, Operation::Erase, &image).unwrap();
    assert!(matches!(log.completion(), Completion::Done));
    log.start(2, Operation::ProgramBody, &image).unwrap();
    assert!(matches!(
        log.progress(true),
        Completion::Failed(Fault::Program)
    ));
    assert!(log.page(2).iter().all(|byte| *byte == 0xff));
    let mut settings = device.settings();
    record::prepare(&mut image, Store::Settings, 2, SETTINGS).unwrap();
    assert!(matches!(
        settings.completion(),
        Completion::Failed(Fault::Protection)
    ));
    assert_eq!(
        settings.start(0, Operation::ProgramMarker, &image),
        Err(Fault::Readback)
    );
    settings.start(0, Operation::ProgramBody, &image).unwrap();
    assert!(matches!(
        device.journal().progress(true),
        Completion::Failed(Fault::Protection)
    ));
    assert!(matches!(
        device.settings().progress(true),
        Completion::Failed(Fault::Program)
    ));
    nor.pages[0][0] = 0;
    assert_eq!(
        nor.open(&mut transfer)
            .settings()
            .start(0, Operation::ProgramBody, &image),
        Err(Fault::Program)
    );
}

#[test]
fn detached_journal_requires_a_fresh_erase_even_on_a_blank_page() {
    use mountweazle_core::{
        events::{Event, Filter, Kind, Severity},
        flash_service::State,
        journal_pools::{JournalPools, Pool},
    };
    let filter = Filter {
        default    : Severity::Warning,
        usb        : None,
        journal    : None,
        diagnostics: None,
        settings   : None,
    };
    let event = Event {
        kind     : Kind::BotReset,
        boot_id  : 1,
        sequence : 1,
        uptime_us: 0,
    };

    let mut nor = Nor::new();
    nor.needs_erase = true;
    let mut transfer = [0; PAGE_BYTES];
    let mut scratch  = [0; PAGE_BYTES];
    let mut device   = nor.open(&mut transfer);
    let mut log      = device.journal();
    let mut pools    =
        JournalPools::<2, 3, 4, PAGE_BYTES>::new(NonZeroU32::new(2048).unwrap(), 0).unwrap();
    assert_eq!(pools.enqueue(event, &filter), Some(true));

    for tick in 1..=2048 {
        match pools.poll(tick, true, &mut log, &mut scratch).unwrap() {
            Some((Pool::Routine, State::Pending)) => continue,
            Some((Pool::Routine, State::Idle))    => break,
            other                                 => panic!("Unexpected journal state {other:?}"),
        }
    }

    let counts = pools.service(Pool::Routine).workload();
    assert_eq!(counts.erase_starts,     1);
    assert_eq!(counts.committed_events, 1);
    assert!(!nor.needs_erase);
    assert_eq!(nor.writes.last(), Some(&(10, MARKER)));
}

#[test]
fn deadline_and_closed_window_do_not_launch_another_halfword() {
    use mountweazle_core::{
        events::{Event, Filter, Kind, Severity},
        flash_service::State,
        journal_pools::{JournalPools, Pool},
    };
    let filter = Filter {
        default    : Severity::Warning,
        usb        : None,
        journal    : None,
        diagnostics: None,
        settings   : None,
    };
    let event = Event {
        kind     : Kind::BotReset,
        boot_id  : 1,
        sequence : 1,
        uptime_us: 0,
    };

    for finish in [0, 8] {
        let mut nor      = Nor::new();
        let mut transfer = [0; PAGE_BYTES];
        let mut scratch  = [0; PAGE_BYTES];
        let mut device   = nor.open(&mut transfer);
        let mut log      = device.journal();
        let mut pools    =
            JournalPools::<2, 3, 4, PAGE_BYTES>::new(NonZeroU32::new(3).unwrap(), 1).unwrap();
        assert_eq!(pools.enqueue(event, &filter), Some(true));

        // Three page inspections, prepare, reserve, one halfword, pause.
        for tick in 1..=7 {
            assert_eq!(
                pools.poll(tick, tick != 7, &mut log, &mut scratch),
                Ok(Some((Pool::Routine, State::Pending)))
            );
        }

        assert_eq!(
            pools.poll(finish, true, &mut log, &mut scratch),
            Ok(Some((
                Pool::Routine,
                State::VolatileOnly(Fault::BusyTimeout)
            )))
        );
        assert_eq!(pools.quarantined(),                            Some(Fault::BusyTimeout));
        assert_eq!(pools.service(Pool::Routine).volatile_event(0), Some(event));
        assert_eq!(nor.writes,                                     [(10, 0)]);
    }
}

#[test]
fn restart_between_settings_and_journal_commits_keeps_both_histories() {
    let mut nor      = Nor::new();
    let mut transfer = [0; PAGE_BYTES];
    let mut image    = [0; PAGE_BYTES];
    record::prepare(&mut nor.pages[0], Store::Settings, 7, SETTINGS).unwrap();
    nor.pages[0][MARKER..].fill(0);
    record::prepare(&mut nor.pages[8], Store::Events, 1, b"prior").unwrap();
    nor.pages[8][MARKER..].fill(0);
    let mut next = SETTINGS.to_vec();
    next.extend_from_slice(b"[diagnostics]\nvisibility=AutoLetter\n");
    record::prepare(&mut image, Store::Settings, 8, &next).unwrap();

    // Drop all controller state with an unacknowledged but durable marker.
    {
        let mut device = nor.open(&mut transfer);
        let mut view   = device.settings();
        view.start(1, Operation::ProgramBody, &image).unwrap();

        for _ in 1..MARKER / 2 {
            assert!(matches!(view.progress(true), Completion::Busy));
        }

        assert!(matches!(view.progress(true), Completion::Done));
        view.start(1, Operation::ProgramMarker, &image).unwrap();
    }

    record::prepare(&mut image, Store::Events, 2, b"next").unwrap();

    // Replay every prefix of the actual programming sequence without
    // copying a prepared record directly into the medium.
    for steps in 0..=MARKER / 2 {
        nor.pages[9].fill(0xff);
        nor.writes.clear();

        {
            let mut device = nor.open(&mut transfer);
            let mut log    = device.journal();
            log.start(1, Operation::ProgramBody, &image).unwrap();

            for step in 1..=steps {
                let status = log.progress(true);
                assert_eq!(matches!(status, Completion::Done), step == MARKER / 2);
            }
        }

        transfer.fill(0);
        let mut fresh                = nor.open(&mut transfer);
        let     settings             = fresh.settings();
        let     (generation, active) =
            settings::recover(settings.page(0), settings.page(1), &LIMITS)
            .unwrap()
            .unwrap();
        assert_eq!(generation,         8);
        assert_eq!(active.diagnostics, settings::Diagnostics::AutoLetter);
        let log = fresh.journal();
        assert_eq!(
            record::inspect(log.page(0), Store::Events)
                .unwrap()
                .unwrap()
                .generation,
            1
        );
        assert!(
            record::inspect(log.page(1), Store::Events)
                .unwrap()
                .is_none()
        );
    }
}
