// SPDX-License-Identifier: MIT
//! Host-only NOR model shared by journal tests and the diagnostic disk generator.
use mountweazle_core::{
    events::{Event, Filter, Kind, Severity},
    flash_service::{Completion, Fault, Flash, Operation},
    journal_pools::{JournalFlash, JournalPools},
    record::{MARKER_BYTES, PAGE_BYTES},
};
use std::{cell::Cell, num::NonZeroU32};

           const BODY_BYTES    : usize  = PAGE_BYTES - MARKER_BYTES;
pub(super) const CRITICAL_PAGES: usize  = 2;
pub(super) const ROUTINE_PAGES : usize  = 4;
           const QUEUE_DEPTH   : usize  = 8;
           const TIMEOUT_TICKS : u32    = 3;
           const RETRY_LIMIT   : u8     = 1;
           type  Pools                  =
    JournalPools<CRITICAL_PAGES, ROUTINE_PAGES, QUEUE_DEPTH, PAGE_BYTES>;
pub(super) const FILTER        : Filter = Filter {
    default    : Severity::Warning,
    usb        : None,
    journal    : None,
    diagnostics: None,
    settings   : None,
};

pub(super) struct Nor {
    pub(super) incremental: bool,
    pub(super) pages      : Vec<[u8; PAGE_BYTES]>,
    pub(super) pending    : Option<(usize, Operation, [u8; PAGE_BYTES])>,
    pub(super) starts     : Vec<(usize, Operation)>,
    pub(super) reads      : Cell<usize>,
    pub(super) stuck      : bool,
}

impl Default for Nor {
    fn default() -> Self {
        Self {
            incremental: false,
            pages      : vec![[0xff; PAGE_BYTES]; CRITICAL_PAGES + ROUTINE_PAGES],
            pending    : None,
            starts     : vec![],
            reads      : Cell::new(0),
            stuck      : false,
        }
    }
}

impl JournalFlash for Nor {
    fn yield_after_page(&self) -> bool {
        self.incremental
    }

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
                for (slot, byte) in self.pages[page_index][..BODY_BYTES].iter_mut().zip(data) {
                    *slot &= byte;
                }
            }

            Operation::ProgramMarker => self.pages[page_index][BODY_BYTES..].fill(0),
        }

        Completion::Done
    }
}

pub(super) fn event(kind: Kind, sequence: u32) -> Event {
    Event {
        kind,
        sequence,
        boot_id  : 1,
        uptime_us: sequence.into(),
    }
}

pub(super) fn pools() -> Pools {
    Pools::new(NonZeroU32::new(TIMEOUT_TICKS).unwrap(), RETRY_LIMIT).unwrap()
}
