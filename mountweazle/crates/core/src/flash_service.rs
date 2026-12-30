// SPDX-License-Identifier: MIT
//! Cooperative M1 journal service. Time and flash operations are injected;
//! a device adapter must ensure its poll and start methods return promptly.
use crate::{
    events::Event,
    persistence::{self, JournalWriter},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Erase,
    ProgramBody,
    ProgramMarker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    BusyTimeout,
    Erase,
    Program,
    Protection,
    Readback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Pending,
    VolatileOnly(Fault),
}

/// Done and Failed are terminal outcomes observed after physical busy clears.
/// Adapters must report Busy while an earlier operation can still mutate a page.
pub enum Completion {
    Busy,
    Done,
    Failed(Fault),
}

pub trait Flash {
    /// Some adapters bind writes to a verified erase in this transaction.
    /// A blank or matching uncommitted page alone cannot prove that erase.
    fn requires_erase(&self) -> bool {
        false
    }

    /// Report the physical busy flag and latched outcome of the outstanding
    /// operation. An interrupt notification alone cannot establish completion.
    fn completion(&mut self) -> Completion;

    /// Observe completion, optionally advancing one bounded programming step.
    /// A closed window or expired deadline permits observation only.
    fn progress(&mut self, _window: bool) -> Completion {
        self.completion()
    }

    /// Fresh, bounded readback of the selected page while the controller is idle.
    fn page(&self, index: usize) -> &[u8];
    /// Submit at most one operation on an idle controller. An error means
    /// nothing remains in flight. The adapter owns any asynchronous buffer.
    fn start(&mut self, index: usize, operation: Operation, prepared: &[u8]) -> Result<(), Fault>;
}

/// Per-boot observed counts, saturating. An accepted erase launch counts even
/// if readback or the operation later fails. A committed batch counts only
/// after a successful complete-marker readback.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Workload {
    pub erase_starts    : u32,
    pub batches         : u32,
    pub committed_events: u32,
    pub smallest_batch  : Option<u16>,
    pub largest_batch   : u16,
}

pub struct Service<const QUEUE_DEPTH: usize, const PAGE_BYTES: usize> {
    writer       : JournalWriter<QUEUE_DEPTH, PAGE_BYTES>,
    timeout_ticks: core::num::NonZeroU32,
    retry_limit  : u8,
    remaining    : u8,
    running      : Option<(Operation, u64)>,
    disabled     : Option<Fault>,
    workload     : Workload,
}

impl<const QUEUE_DEPTH: usize, const PAGE_BYTES: usize> Service<QUEUE_DEPTH, PAGE_BYTES> {
    /// Deadline in ticks of the caller's monotonic clock. The retry budget
    /// spans the entire batch. Target-specific values require measurements.
    pub fn new(timeout_ticks: core::num::NonZeroU32, retry_limit: u8) -> Self {
        Self {
            writer: JournalWriter::default(),
            timeout_ticks,
            retry_limit,
            remaining: retry_limit,
            running  : None,
            disabled : None,
            workload : Workload::default(),
        }
    }

    pub fn enqueue(&mut self, event: Event) -> bool {
        self.writer.enqueue(event)
    }

    pub(crate) fn retries_left(&self) -> u8 {
        self.remaining
    }

    pub fn dropped(&self) -> u32 {
        self.writer.dropped()
    }

    pub fn state(&self) -> State {
        if let Some(fault) = self.disabled {
            State::VolatileOnly(fault)
        } else if self.writer.pending().is_some() {
            State::Pending
        } else {
            State::Idle
        }
    }

    /// Called with a coherent idle ring snapshot. Disabled services retain
    /// their queued records for volatile diagnostics.
    pub fn begin(&mut self, pages: &[&[u8]], scratch: &mut [u8]) -> Result<(), persistence::Error> {
        self.begin_iter(pages.iter().copied(), scratch)
    }

    pub(crate) fn begin_iter<'p>(
        &mut self,
        pages  : impl ExactSizeIterator<Item = &'p [u8]>,
        scratch: &mut [u8],
    ) -> Result<(), persistence::Error> {
        if self.disabled.is_some() {
            return Err(persistence::Error::Unavailable);
        }

        self.writer.begin_iter(pages, scratch)?;
        self.remaining = self.retry_limit;
        Ok(())
    }

    pub(crate) fn begin_at(
        &mut self,
        target : (usize, u32),
        scratch: &mut [u8],
    ) -> Result<(), persistence::Error> {
        self.writer.begin_at(target, scratch)?;
        self.remaining = self.retry_limit;
        Ok(())
    }

    pub(crate) fn begin_crash<'p>(
        &mut self,
        pages : impl ExactSizeIterator<Item = &'p [u8]>,
        report: &crate::retained::Report<'_>,
    ) -> Result<bool, persistence::Error> {
        if self.disabled.is_some() {
            return Err(persistence::Error::Unavailable);
        }

        let pending = self.writer.begin_crash(pages, report)?;
        self.remaining = self.retry_limit;
        Ok(pending)
    }

    // Scheduling only needs occupancy. Avoid copying an event on each poll.
    pub(crate) fn has_queued(&self) -> bool {
        self.writer.has_queued()
    }

    pub fn volatile_event(&self, index: usize) -> Option<Event> {
        self.writer.queued(index)
    }

    pub fn workload(&self) -> Workload {
        self.workload
    }

    fn acknowledge(&mut self, slot: usize, page: &[u8]) -> bool {
        let Ok(event_count) = self.writer.acknowledge(slot, page) else {
            return false;
        };
        // The largest page holds fewer than 114 eighteen-byte events.
        let size = event_count as u16;
        self.workload.batches          = self.workload.batches.saturating_add(1);
        self.workload.committed_events = self
                                             .workload
                                             .committed_events
                                             .saturating_add(u32::from(size));
        self.workload.smallest_batch   = Some(
                                             self.workload
                                                 .smallest_batch
                                                 .map_or(size, |previous| previous.min(size)),
                                         );
        self.workload.largest_batch    = self.workload.largest_batch.max(size);
        true
    }

    fn failed(&mut self, fault: Fault) {
        self.running = None;

        if matches!(fault, Fault::BusyTimeout | Fault::Protection) || self.remaining == 0 {
            self.disabled = Some(fault);
        } else {
            self.remaining -= 1;
        }
    }

    /// The adapter must reserve a safe window for the complete operation before
    /// granting write_window. Withdrawing it prevents the next launch.
    /// One poll issues at most one command. A timeout quarantines the backend:
    /// no further reads or writes, even if the device later becomes idle.
    /// Callers must drain/reset the physical controller before replacing it.
    pub fn poll(&mut self, now_ticks: u64, write_window: bool, flash: &mut impl Flash) -> State {
        if self.state() != State::Pending {
            return self.state();
        }

        let plan = self.writer.pending().expect("pending journal");
        let slot = plan.index;

        if let Some((operation, start_ticks)) = self.running {
            let expired    = now_ticks < start_ticks
                || now_ticks.saturating_sub(start_ticks) >= u64::from(self.timeout_ticks.get());
            let completion = flash.progress(write_window && !expired);

            // Completion carries no hardware timestamp. Once the observation
            // deadline expires, even an idle controller cannot prove timeliness.
            if expired {
                self.failed(Fault::BusyTimeout);
                return self.state();
            }

            match completion {
                Completion::Busy          => {}
                Completion::Failed(fault) => self.failed(fault),

                Completion::Done => {
                    self.running = None;
                    let page = flash.page(slot);

                    let valid = match operation {
                        Operation::Erase => {
                            page.len() == PAGE_BYTES && page.iter().all(|byte| *byte == 0xff)
                        }

                        Operation::ProgramBody   => plan.verify_before_marker(page).is_ok(),
                        Operation::ProgramMarker => self.acknowledge(slot, page),
                    };

                    if !valid {
                        self.failed(Fault::Readback);
                    }
                }
            }

            return self.state();
        }

        let page = flash.page(slot);

        if page.len() != PAGE_BYTES {
            self.failed(Fault::Readback);
            return self.state();
        }

        if plan.verify_after_marker(page).is_ok() {
            if !self.acknowledge(slot, page) {
                self.failed(Fault::Readback);
            }
        } else if write_window {
            let operation = if flash.requires_erase() {
                Operation::Erase
            } else if plan.verify_before_marker(page).is_ok() {
                Operation::ProgramMarker
            } else if page.iter().all(|byte| *byte == 0xff) {
                Operation::ProgramBody
            } else {
                Operation::Erase
            };

            match flash.start(slot, operation, plan.prepared()) {
                Ok(()) => {
                    if operation == Operation::Erase {
                        self.workload.erase_starts = self.workload.erase_starts.saturating_add(1);
                    }

                    self.running = Some((operation, now_ticks));
                }

                Err(fault) => self.failed(fault),
            }
        }

        self.state()
    }
}
