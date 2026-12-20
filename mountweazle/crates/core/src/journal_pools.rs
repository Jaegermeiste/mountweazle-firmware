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
    backend: &'a mut Backend,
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
    const ROUTINE_PAGES: usize,
    const QUEUE_DEPTH: usize,
    const PAGE_BYTES: usize,
> {
    critical: Service<QUEUE_DEPTH, PAGE_BYTES>,
    routine: Service<QUEUE_DEPTH, PAGE_BYTES>,
    active: Option<Pool>,
    quarantined: Option<Fault>,
}

impl<
    const CRITICAL_PAGES: usize,
    const ROUTINE_PAGES: usize,
    const QUEUE_DEPTH: usize,
    const PAGE_BYTES: usize,
> JournalPools<CRITICAL_PAGES, ROUTINE_PAGES, QUEUE_DEPTH, PAGE_BYTES>
{
    pub fn new(timeout_ticks: NonZeroU32, retry_limit: u8) -> Result<Self, Error> {
        if !rings_fit(CRITICAL_PAGES, ROUTINE_PAGES)
            || QUEUE_DEPTH < 2
            || !(64..=crate::record::PAGE_BYTES).contains(&PAGE_BYTES)
            || !PAGE_BYTES.is_multiple_of(2)
        {
            return Err(Error::Size);
        }
        Ok(Self {
            critical: Service::new(timeout_ticks, retry_limit),
            routine: Service::new(timeout_ticks, retry_limit),
            active: None,
            quarantined: None,
        })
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
            Pool::Routine => &self.routine,
        }
    }

    pub fn quarantined(&self) -> Option<Fault> {
        self.quarantined
    }

    /// One batch retains its owner through readback. A new batch may start
    /// only with a safe window. A shared protection/timeout fault quarantines
    /// both rings until external recovery has established physical idle.
    pub fn poll(
        &mut self,
        now_ticks: u64,
        write_window: bool,
        backend: &mut impl JournalFlash,
        scratch: &mut [u8],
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
            Pool::Routine => (&mut self.routine, CRITICAL_PAGES, ROUTINE_PAGES),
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
