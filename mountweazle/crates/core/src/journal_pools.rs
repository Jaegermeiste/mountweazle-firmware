// SPDX-License-Identifier: MIT
//! Single-controller scheduler for disjoint critical and routine erase rings.
//! Backend index zero is the start of the journal reservation, never MCU flash zero.
use crate::{
    events::{Event, Filter, Severity},
    flash_service::{Completion, Fault, Flash, Operation, Service, State},
    persistence::{Error, MAX_STORE_PAGES},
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

struct Ring<'a, F> {
    backend: &'a mut F,
    first: usize,
    count: usize,
}

impl<F: JournalFlash> Flash for Ring<'_, F> {
    fn page(&self, index: usize) -> &[u8] {
        if index >= self.count {
            return &[];
        }
        self.backend.page(self.first + index)
    }
    fn start(&mut self, index: usize, op: Operation, prepared: &[u8]) -> Result<(), Fault> {
        if index >= self.count {
            return Err(Fault::Protection);
        }
        self.backend.start(self.first + index, op, prepared)
    }
    fn completion(&mut self) -> Completion {
        self.backend.completion()
    }
}

/// C and R are experimental page counts. N and P are queue depth and page size.
/// Only this owner may submit operations on the underlying controller.
pub struct JournalPools<const C: usize, const R: usize, const N: usize, const P: usize> {
    critical: Service<N, P>,
    routine: Service<N, P>,
    active: Option<Pool>,
    quarantined: Option<Fault>,
}

impl<const C: usize, const R: usize, const N: usize, const P: usize> JournalPools<C, R, N, P> {
    pub fn new(timeout: NonZeroU32, retries: u8) -> Result<Self, Error> {
        if C < 2
            || R < 2
            || C.checked_add(R).is_none_or(|n| n > MAX_STORE_PAGES)
            || N < 2
            || !(64..=crate::record::PAGE_BYTES).contains(&P)
            || !P.is_multiple_of(2)
        {
            return Err(Error::Size);
        }
        Ok(Self {
            critical: Service::new(timeout, retries),
            routine: Service::new(timeout, retries),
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

    pub fn service(&self, pool: Pool) -> &Service<N, P> {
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
        now: u64,
        window: bool,
        backend: &mut impl JournalFlash,
        scratch: &mut [u8],
    ) -> Result<Option<(Pool, State)>, Error> {
        if self.quarantined.is_some() {
            return Err(Error::Unavailable);
        }
        if backend.page_count() != C + R {
            return Err(Error::Size);
        }
        let pool = match self.active {
            Some(pool) => pool,
            None if window => {
                let Some(pool) = [Pool::Critical, Pool::Routine].into_iter().find(|&p| {
                    self.service(p).state() == State::Idle
                        && self.service(p).volatile_event(0).is_some()
                }) else {
                    return Ok(None);
                };
                // Keep the idle backend borrowed across one scan. Avoid a
                // stack table of two machine words per page and share the
                // same scan for both pools regardless of their lengths.
                let (service, range) = match pool {
                    Pool::Critical => (&mut self.critical, 0..C),
                    Pool::Routine => (&mut self.routine, C..C + R),
                };
                service.begin_iter(range.map(|i| backend.page(i)), scratch)?;
                self.active = Some(pool);
                pool
            }
            None => return Ok(None),
        };
        let (service, first, count) = match pool {
            Pool::Critical => (&mut self.critical, 0, C),
            Pool::Routine => (&mut self.routine, C, R),
        };
        let state = service.poll(
            now,
            window,
            &mut Ring {
                backend,
                first,
                count,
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
