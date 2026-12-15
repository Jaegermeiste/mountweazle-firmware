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
    /// Report the physical busy flag and latched outcome of the outstanding
    /// operation. An interrupt notification alone cannot establish completion.
    fn completion(&mut self) -> Completion;
    /// Fresh, bounded readback of the selected page while the controller is idle.
    fn page(&self, index: usize) -> &[u8];
    /// Submit at most one operation on an idle controller. An error means
    /// nothing remains in flight. The adapter owns any asynchronous buffer.
    fn start(&mut self, index: usize, op: Operation, prepared: &[u8]) -> Result<(), Fault>;
}

pub struct Service<const N: usize, const P: usize> {
    writer: JournalWriter<N, P>,
    timeout: core::num::NonZeroU32,
    retry_limit: u8,
    remaining: u8,
    running: Option<(Operation, u64)>,
    disabled: Option<Fault>,
}

impl<const N: usize, const P: usize> Service<N, P> {
    /// Deadline in ticks of the caller's monotonic clock. The retry budget
    /// spans the entire batch. Target-specific values require measurements.
    pub fn new(timeout: core::num::NonZeroU32, retry_limit: u8) -> Self {
        Self {
            writer: JournalWriter::default(),
            timeout,
            retry_limit,
            remaining: retry_limit,
            running: None,
            disabled: None,
        }
    }
    pub fn enqueue(&mut self, event: Event) -> bool {
        self.writer.enqueue(event)
    }
    pub fn dropped(&self) -> u32 {
        self.writer.dropped()
    }
    pub fn state(&self) -> State {
        if let Some(f) = self.disabled {
            State::VolatileOnly(f)
        } else if self.writer.pending().is_some() {
            State::Pending
        } else {
            State::Idle
        }
    }
    /// Called with a coherent idle ring snapshot. Disabled services retain
    /// their queued records for volatile diagnostics.
    pub fn begin(&mut self, pages: &[&[u8]], scratch: &mut [u8]) -> Result<(), persistence::Error> {
        if self.disabled.is_some() {
            return Err(persistence::Error::Unavailable);
        }
        self.writer.begin(pages, scratch)?;
        self.remaining = self.retry_limit;
        Ok(())
    }
    pub fn volatile_event(&self, index: usize) -> Option<Event> {
        self.writer.queued(index)
    }
    fn failed(&mut self, f: Fault) {
        self.running = None;
        if matches!(f, Fault::BusyTimeout | Fault::Protection) || self.remaining == 0 {
            self.disabled = Some(f);
        } else {
            self.remaining -= 1;
        }
    }
    /// The adapter must reserve a safe window for the complete operation before
    /// granting write_window. Withdrawing it prevents the next launch.
    /// One poll issues at most one command. A timeout quarantines the backend:
    /// no further reads or writes, even if the device later becomes idle.
    /// Callers must drain/reset the physical controller before replacing it.
    pub fn poll(&mut self, now: u64, write_window: bool, flash: &mut impl Flash) -> State {
        if self.state() != State::Pending {
            return self.state();
        }
        let plan = self.writer.pending().expect("pending journal");
        let slot = plan.index;
        if let Some((op, started)) = self.running {
            let completion = flash.completion();
            // Completion carries no hardware timestamp. Once the observation
            // deadline expires, even an idle controller cannot prove timeliness.
            if now.saturating_sub(started) >= u64::from(self.timeout.get()) {
                self.failed(Fault::BusyTimeout);
                return self.state();
            }
            match completion {
                Completion::Busy => {}
                Completion::Failed(f) => self.failed(f),
                Completion::Done => {
                    self.running = None;
                    let page = flash.page(slot);
                    let valid = match op {
                        Operation::Erase => page.len() == P && page.iter().all(|b| *b == 0xff),
                        Operation::ProgramBody => plan.verify_before_marker(page).is_ok(),
                        Operation::ProgramMarker => self.writer.acknowledge(slot, page).is_ok(),
                    };
                    if !valid {
                        self.failed(Fault::Readback);
                    }
                }
            }
            return self.state();
        }
        let page = flash.page(slot);
        if page.len() != P {
            self.failed(Fault::Readback);
            return self.state();
        }
        if plan.verify_after_marker(page).is_ok() {
            self.writer
                .acknowledge(slot, page)
                .expect("same verified pending image");
        } else if write_window {
            let op = if plan.verify_before_marker(page).is_ok() {
                Operation::ProgramMarker
            } else if page.iter().all(|b| *b == 0xff) {
                Operation::ProgramBody
            } else {
                Operation::Erase
            };
            match flash.start(slot, op, plan.prepared()) {
                Ok(()) => self.running = Some((op, now)),
                Err(f) => self.failed(f),
            }
        }
        self.state()
    }
}
