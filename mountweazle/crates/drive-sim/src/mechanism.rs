// SPDX-License-Identifier: MIT
//! Observational only. One monitor per logical role for one controller boot.
use crate::controller::{Controller, Fault, Motion, Ticket};
use crate::health::checkpoint::{self, Error, Origin, Pair, Slot, Step, Usage};
use crate::health::{
    Attribute, HealthSnapshot, History, Identity, ObservationTicket, Outcome, Privacy, Reading,
    Timeline,
};

pub(crate) struct Frame {
    pub now_ms: u64,
    pub generation: Option<u64>,
    pub motion: Motion,
    pub fresh: bool,
    pub nominal: bool,
}

/// Inclusive limits in the simulator's millisecond clock domain.
#[derive(Clone, Copy)]
pub struct Thresholds {
    pub max_spin_up_ms: u64,
    pub max_jitter_ms: u64,
    pub min_samples: u32,
    pub min_failures: u32,
}

#[derive(Debug)]
pub struct Report {
    pub history: HealthSnapshot,
    pub home: Outcome,
    pub rotation_post: Outcome,
    pub fault: Option<Fault>,
    pub runtime_ms: u64,
    pub lifetime: Usage,
    pub spin_up: Reading,
    pub speed: Reading,
    pub jitter: Reading,
    pub startup: Outcome,
    pub stability: Outcome,
    pub last_read_ms: Option<u64>,
}

fn assess(observed: Option<u64>, maximum: u64) -> Outcome {
    match observed {
        None => Outcome::Unavailable,
        Some(value) if value > maximum => Outcome::Warning,
        Some(_) => Outcome::Pass,
    }
}

pub enum ReadResult {
    Success,
    Unreadable,
}

/// A confirmed key belongs to one media session. Never infer it from the
/// generation, a timestamp, a filename or a fingerprint.
/// Tickets are local to one controller. Never share a monitor across independent
/// simulator instances, even when their configuration and clocks agree.
pub struct Monitor {
    role: usize,
    saved_generation: u32,
    prior_boots: Usage,
    history: History,
    confirmed_medium: Option<u64>,
    last_ticket: Option<Ticket>,
    pending: Option<(u64, ObservationTicket)>,
    last_read_ms: Option<u64>,
}

impl Monitor {
    pub(crate) fn binding(&self) -> (usize, Identity) {
        (self.role, self.history.identity())
    }

    /// The simulated media session is the controller's current generation.
    pub fn new(role: usize, id: Identity, confirmed_medium: Option<u64>) -> Self {
        Self {
            role,
            saved_generation: 0,
            prior_boots: Usage::default(),
            history: History::new(id),
            confirmed_medium,
            last_ticket: None,
            pending: None,
            last_read_ms: None,
        }
    }

    /// Fresh boot only. The fixture supplies the live identity and optional
    /// confirmed disk. Never transport a ticket or time anchor across boots.
    pub fn recover(
        role: usize,
        id: Identity,
        confirmed_medium: Option<u64>,
        slots: &Pair,
    ) -> Result<(Self, Option<Origin>), Error> {
        let mut monitor = Self::new(role, id, confirmed_medium);
        let Some((history, origin, usage)) = checkpoint::restore(slots, id)? else {
            return Ok((monitor, None));
        };
        monitor.history = history;
        monitor.saved_generation = origin.generation;
        monitor.prior_boots = usage;
        Ok((monitor, Some(origin)))
    }

    /// Explicit idle-boundary save only. No automatic writes on read completion.
    pub fn checkpoint<const UNITS: usize>(
        &mut self,
        controller: &Controller<UNITS>,
        slots: &mut Pair,
        mut after: impl FnMut(Step, &mut Slot) -> bool,
    ) -> Result<u32, Error> {
        if controller.selected_unit().is_some() {
            return Err(Error::Busy);
        }
        let frame = self.frame(controller).ok_or(Error::Stale)?;
        // Always add the entire current boot to the immutable prior baseline.
        let usage = self.prior_boots.including(frame.motion);
        self.saved_generation = checkpoint::save(
            slots,
            &self.history,
            usage,
            self.saved_generation,
            &mut after,
        )?;
        Ok(self.saved_generation)
    }

    /// Consume before rebinding a mechanism or starting a different controller.
    /// Never relabel the previous controller's timers or quarantine.
    pub fn into_history(self) -> History {
        self.history
    }

    /// Return the prior history to the owner. A new boot needs a new monitor.
    pub fn change_session(
        &mut self,
        next: Identity,
        confirmed_medium: Option<u64>,
    ) -> Option<History> {
        let prior = self.history.identity();
        if next.boot != prior.boot || next.mechanism != prior.mechanism {
            return None;
        }
        let prior = self.history.new_session(next)?;
        self.confirmed_medium = confirmed_medium;
        self.clear_session();
        Some(prior)
    }

    pub fn reset_stats(&mut self) -> Option<History> {
        let prior = self.history.reset_stats()?;
        self.clear_session();
        Some(prior)
    }

    fn clear_session(&mut self) {
        self.pending = None;
        self.last_read_ms = None;
        // Keep the last ticket so an in-flight read cannot be counted again.
    }

    fn frame<const UNITS: usize>(&self, controller: &Controller<UNITS>) -> Option<Frame> {
        controller
            .health_frame(self.role)
            .filter(|frame| frame.generation == self.history.identity().media_session)
    }

    /// Call immediately after admitting a read. No polling sample counts as I/O.
    #[must_use]
    pub fn begin<const UNITS: usize>(
        &mut self,
        controller: &Controller<UNITS>,
        ticket: Ticket,
    ) -> bool {
        if self.last_ticket == Some(ticket)
            || controller.active_read(self.role).map(|(active, _)| active) != Some(ticket)
        {
            return false;
        }
        let Some(frame) = self.frame(controller) else {
            return false;
        };
        self.pending = Some((frame.now_ms, self.history.begin_observation()));
        self.last_ticket = Some(ticket);
        true
    }

    /// Observe the fixture result immediately before normal lease completion.
    /// A canceled, expired or superseded lease supplies no medium evidence.
    #[must_use]
    pub fn complete<const UNITS: usize>(
        &mut self,
        controller: &Controller<UNITS>,
        ticket: Ticket,
        result: ReadResult,
    ) -> bool {
        let Some((active, now)) = controller.active_read(self.role) else {
            return false;
        };
        if active != ticket {
            return false;
        }
        let Some((start, observation)) = self.pending.take() else {
            return false;
        };
        if self.last_ticket != Some(ticket) {
            return false;
        }
        // A live lease belongs to this monotonic controller boot.
        let Some(elapsed) = now.checked_sub(start) else {
            return false;
        };
        self.last_read_ms = Some(elapsed);
        self.history.record(
            observation,
            matches!(result, ReadResult::Unreadable),
            self.confirmed_medium,
        )
    }

    /// POST is historical. Only an uninterrupted, unexpired selection supplies
    /// current speed. Stability also needs two periods to establish jitter.
    pub fn report<const UNITS: usize>(
        &self,
        controller: &Controller<UNITS>,
        timeline: &mut Timeline,
        privacy: Privacy,
        limits: Thresholds,
    ) -> Option<Report> {
        let frame = self.frame(controller)?;
        let motion = frame.motion;
        let history = self.history.snapshot(
            timeline,
            frame.now_ms,
            privacy,
            limits.min_samples,
            limits.min_failures,
        )?;
        let stability = if !frame.fresh || motion.period_ms.is_none() {
            Outcome::Unavailable
        } else if !frame.nominal {
            Outcome::Warning
        } else {
            assess(motion.jitter_ms, limits.max_jitter_ms)
        };
        let current = |attribute| {
            if frame.fresh {
                motion.read(attribute)
            } else {
                Reading::Unavailable
            }
        };
        Some(Report {
            history,
            home: motion.home,
            rotation_post: motion.rotation,
            fault: motion.fault,
            runtime_ms: motion.runtime_ms,
            lifetime: self.prior_boots.including(motion),
            spin_up: motion.read(Attribute::SpinUpMs),
            speed: current(Attribute::Rpm),
            jitter: current(Attribute::IndexJitterUs),
            startup: assess(motion.spin_up_ms, limits.max_spin_up_ms),
            stability,
            last_read_ms: self.last_read_ms,
        })
    }
}
