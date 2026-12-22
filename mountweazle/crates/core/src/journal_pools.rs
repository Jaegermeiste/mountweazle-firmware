// SPDX-License-Identifier: MIT
//! Single-controller scheduler for disjoint critical and routine erase rings.
//! Backend index zero is the start of the journal reservation, never MCU flash zero.
use crate::{
    events::{Event, Filter, Severity},
    flash_layout::rings_fit,
    flash_service::{Completion, Fault, Flash, Operation, Service, State},
    persistence::Error,
};
use core::num::NonZeroU32;

pub trait JournalFlash: Flash {
    /// Number of whole pages in the dedicated journal reservation.
    fn page_count(&self) -> usize;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pool {
    Critical,
    Routine,
}

struct Ring<'a, Backend> {
    backend   : &'a mut Backend,
    first_page: usize,
    page_count: usize,
}

impl<Backend: JournalFlash> Flash for Ring<'_, Backend> {
    fn page(&self, index: usize) -> &[u8] {
        if index >= self.page_count {
            return &[];
        }

        self.backend.page(self.first_page + index)
    }

    fn start(&mut self, index: usize, operation: Operation, prepared: &[u8]) -> Result<(), Fault> {
        if index >= self.page_count {
            return Err(Fault::Protection);
        }

        self.backend
            .start(self.first_page + index, operation, prepared)
    }

    fn completion(&mut self) -> Completion {
        self.backend.completion()
    }
}

/// Critical and routine rings have independent page counts. Each ring has its own
/// event queue and one page image. The split is experimental.
/// Only this owner may submit operations on the underlying controller.
pub struct JournalPools<
    const CRITICAL_PAGES: usize,
    const ROUTINE_PAGES : usize,
    const QUEUE_DEPTH   : usize,
    const PAGE_BYTES    : usize,
> {
    critical   : Service<QUEUE_DEPTH, PAGE_BYTES>,
    routine    : Service<QUEUE_DEPTH, PAGE_BYTES>,
    active     : Option<Pool>,
    quarantined: Option<Fault>,
}

impl<
    const CRITICAL_PAGES: usize,
    const ROUTINE_PAGES : usize,
    const QUEUE_DEPTH   : usize,
    const PAGE_BYTES    : usize,
> JournalPools<CRITICAL_PAGES, ROUTINE_PAGES, QUEUE_DEPTH, PAGE_BYTES>
{
    pub fn new(timeout_ticks: NonZeroU32, retry_limit: u8) -> Result<Self, Error> {
        if     !rings_fit(CRITICAL_PAGES, ROUTINE_PAGES)
            ||  QUEUE_DEPTH < 2
            || !(64..=crate::record::PAGE_BYTES).contains(&PAGE_BYTES)
            || !PAGE_BYTES.is_multiple_of(2)
        {
            return Err(Error::Size);
        }

        Ok(Self {
            critical   : Service::new(timeout_ticks, retry_limit),
            routine    : Service::new(timeout_ticks, retry_limit),
            active     : None,
            quarantined: None,
        })
    }

    /// Copy the newest surviving crash into caller-owned memory at a quiet
    /// mount boundary. Never leave the filesystem borrowing flash in service.
    pub fn crash_snapshot<'a>(
        &self,
        backend: &impl JournalFlash,
        buffer : &'a mut [u8; crate::retained::REPORT_BYTES],
    ) -> Result<&'a [u8], Error> {
        use crate::record::{self, Store};

        if self.quarantined.is_some() {
            return Err(Error::Unavailable);
        }

        if self.active.is_some() {
            return Err(Error::Busy);
        }

        if backend.page_count() != CRITICAL_PAGES + ROUTINE_PAGES {
            return Err(Error::Size);
        }

        let     pages  = (0..CRITICAL_PAGES).map(|index| backend.page(index));
        let mut latest = 0;
        let mut report = &[][..];

        for page in pages.clone() {
            if let Some(entry) = record::inspect(page, Store::Events).map_err(Error::Record)?
                && let Some(text) =
                    crate::retained::decode(entry.payload).map_err(|_| Error::Damaged)?
                && entry.generation > latest
            {
                latest = entry.generation;
                report = text;
            }
        }

        match crate::persistence::destination(pages, PAGE_BYTES) {
            Ok(_) | Err(Error::FullGeneration) => {}
            Err(error)                         => return Err(error),
        }

        buffer[..report.len()].copy_from_slice(report);
        Ok(&buffer[..report.len()])
    }

    /// Startup only, with exclusive controller ownership. Poll a pending
    /// operation normally, then call again before serving later batches.
    /// A reset after the marker but before retirement finds the same bytes.
    pub fn archive_crash(
        &mut self,
        retained : &crate::retained::Retained,
        backend  : &impl JournalFlash,
        workspace: &mut [u8; crate::retained::REPORT_BYTES],
    ) -> Result<Archive, Error> {
        if self.quarantined.is_some() {
            return Err(Error::Unavailable);
        }

        if self.active.is_some() {
            return Err(Error::Busy);
        }

        if backend.page_count() != CRITICAL_PAGES + ROUTINE_PAGES {
            return Err(Error::Size);
        }

        let Some(report) = retained
            .recover(workspace)
            .map_err(|_| Error::InvalidCrash)?
        else {
            return Ok(Archive::Empty);
        };
        let pages        = (0..CRITICAL_PAGES).map(|index| backend.page(index));

        if self.critical.begin_crash(pages, &report)? {
            self.active = Some(Pool::Critical);
            Ok(Archive::Pending)
        } else {
            retained.retire();
            Ok(Archive::Verified)
        }
    }

    /// None means filtered, Some(false) means dropped. No spill between rings.
    pub fn enqueue(&mut self, event: Event, filter: &Filter) -> Option<bool> {
        if !filter.accepts(event.kind, true) {
            return None;
        }

        Some(if event.kind.severity() == Severity::Critical {
            self.critical.enqueue(event)
        } else {
            self.routine.enqueue(event)
        })
    }

    pub fn service(&self, pool: Pool) -> &Service<QUEUE_DEPTH, PAGE_BYTES> {
        match pool {
            Pool::Critical => &self.critical,
            Pool::Routine  => &self.routine,
        }
    }

    pub fn quarantined(&self) -> Option<Fault> {
        self.quarantined
    }

    /// Sample both rings for the native CDC STATUS command without polling
    /// flash. A pending queue can exist even before a safe write window.
    pub fn diagnostic_state(&self) -> State {
        if let Some(fault) = self.quarantined {
            return State::VolatileOnly(fault);
        }

        let mut result = State::Idle;

        for service in [&self.critical, &self.routine] {
            match service.state() {
                fault @ State::VolatileOnly(_)                     => return fault,
                State::Idle if service.volatile_event(0).is_none() => {}
                _                                                  => result = State::Pending,
            }
        }

        result
    }

    /// A single immutable STATS.TXT snapshot. Counts are per boot and saturate.
    /// No flash reads or event production, even while the controller is busy.
    pub fn stats<'a>(&self, output: &'a mut crate::diagnostic_fat::Sector) -> &'a [u8] {
        const HEADER: &[u8] = b"MWST1 hex per boot\r\npool,erase_starts,batches,events,dropped,min_batch,max_batch\r\n";
        const WIDTH: usize = 2 * size_of::<u32>();
        let mut used = HEADER.len();
        output[..used].copy_from_slice(HEADER);

        for (name, service) in [
            (b"critical".as_slice(), &self.critical),
            (b"routine",             &self.routine),
        ] {
            output[used..used + name.len()].copy_from_slice(name);
            used += name.len();
            let counts = service.workload();

            for value in [
                counts.erase_starts,
                counts.batches,
                counts.committed_events,
                service.dropped(),
                u32::from(counts.smallest_batch.unwrap_or_default()),
                u32::from(counts.largest_batch),
            ] {
                output[used] = b',';
                used += 1;
                crate::events::hex(&mut output[used..used + WIDTH], &value.to_le_bytes());
                used += WIDTH;
            }

            output[used..used + 2].copy_from_slice(b"\r\n");
            used += 2;
        }

        &output[..used]
    }

    /// One batch retains its owner through readback. A new batch may start
    /// only with a safe window. A shared protection/timeout fault quarantines
    /// both rings until external recovery has established physical idle.
    pub fn poll(
        &mut self,
        now_ticks   : u64,
        write_window: bool,
        backend     : &mut impl JournalFlash,
        scratch     : &mut [u8],
    ) -> Result<Option<(Pool, State)>, Error> {
        if self.quarantined.is_some() {
            return Err(Error::Unavailable);
        }

        if backend.page_count() != CRITICAL_PAGES + ROUTINE_PAGES {
            return Err(Error::Size);
        }

        let pool = match self.active {
            Some(pool) => pool,

            None if write_window => {
                let Some(pool) =
                    [Pool::Critical, Pool::Routine]
                        .into_iter()
                        .find(|&candidate_pool| {
                            self.service(candidate_pool).state() == State::Idle
                                && self.service(candidate_pool).volatile_event(0).is_some()
                        })
                else {
                    return Ok(None);
                };

                // Keep the idle backend borrowed across one scan. Avoid a
                // stack table of two machine words per page and share the
                // same scan for both pools regardless of their lengths.
                let (service, page_range) = match pool {
                    Pool::Critical => (&mut self.critical, 0..CRITICAL_PAGES),

                    Pool::Routine => (
                        &mut self.routine,
                        CRITICAL_PAGES..CRITICAL_PAGES + ROUTINE_PAGES,
                    ),
                };

                service.begin_iter(
                    page_range.map(|page_index| backend.page(page_index)),
                    scratch,
                )?;
                self.active = Some(pool);
                pool
            }

            None => return Ok(None),
        };

        let (service, first_page, page_count) = match pool {
            Pool::Critical => (&mut self.critical, 0, CRITICAL_PAGES),
            Pool::Routine  => (&mut self.routine, CRITICAL_PAGES, ROUTINE_PAGES),
        };

        let state = service.poll(
                        now_ticks,
                        write_window,
                        &mut Ring {
                            backend,
                            first_page,
                            page_count,
                        },
                    );

        if state != State::Pending {
            self.active = None;
        }

        if let State::VolatileOnly(fault @ (Fault::Protection | Fault::BusyTimeout)) = state {
            self.quarantined = Some(fault);
        }

        Ok(Some((pool, state)))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Archive {
    Empty,
    Pending,
    Verified,
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Backend {
        pages  : [[u8; 1]; 4],
        started: Option<usize>,
    }

    impl JournalFlash for Backend {
        fn page_count(&self) -> usize {
            self.pages.len()
        }
    }

    impl Flash for Backend {
        fn page(&self, index: usize) -> &[u8] {
            &self.pages[index]
        }

        fn start(&mut self, index: usize, _: Operation, _: &[u8]) -> Result<(), Fault> {
            self.started = Some(index);
            Ok(())
        }

        fn completion(&mut self) -> Completion {
            Completion::Done
        }
    }

    #[test]
    fn reject_neighboring_pool_and_overflow_before_translation() {
        let mut backend = Backend {
            pages  : [[0], [1], [2], [3]],
            started: None,
        };
        let     count = backend.page_count();
        let mut ring  = Ring {
            backend   : &mut backend,
            first_page: 1,
            page_count: count - 2,
        };
        assert_eq!(ring.page(0), &[1]);
        assert_eq!(ring.page(1), &[2]);
        ring.start(1, Operation::Erase, &[]).unwrap();
        assert!(matches!(ring.completion(), Completion::Done));
        assert_eq!(ring.backend.started.take(), Some(2));

        for page in [ring.page_count, usize::MAX] {
            assert!(ring.page(page).is_empty());

            for command in [
                Operation::Erase,
                Operation::ProgramBody,
                Operation::ProgramMarker,
            ] {
                assert_eq!(ring.start(page, command, &[]), Err(Fault::Protection));
            }
        }

        assert_eq!(backend.started, None);
    }
}
