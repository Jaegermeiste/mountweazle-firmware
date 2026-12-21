// SPDX-License-Identifier: MIT
//! Serialized, host-only timer delivery for one controller lifetime.
//! The single motion engine has at most one actionable wake. Never queue
//! cancellation, fault observations, write permission or sensor snapshots.

use crate::controller::{Controller, Denied, MotionWake, Signals};
use crate::health::Checks;
use core::cmp::Ordering;

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Enqueue {
    Queued,
    Coalesced,
    ReplacedOlder,
    IgnoredOlder,
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Dispatch {
    Empty,
    Stale,
    Early,
    /// One foreground turn ran. Inspect the controller for its outcome.
    Ran,
}

#[derive(Default)]
pub struct MotionQueue {
    pending: Option<MotionWake>,
}

impl MotionQueue {
    /// Keep the newest request even when its deadline is earlier. The
    /// caller can account for every collision without an unbounded log.
    pub fn enqueue(&mut self, wake: MotionWake) -> Enqueue {
        let Some(pending) = self.pending else {
            self.pending = Some(wake);
            return Enqueue::Queued;
        };
        match wake.schedule_key().cmp(&pending.schedule_key()) {
            Ordering::Less => Enqueue::IgnoredOlder,
            Ordering::Equal => Enqueue::Coalesced,
            Ordering::Greater => {
                self.pending = Some(wake);
                Enqueue::ReplacedOlder
            }
        }
    }

    /// Service at most one turn. Retain early wakes and discard obsolete
    /// ones before sampling. A failed turn must never replay automatically.
    pub fn dispatch<const UNITS: usize>(
        &mut self,
        controller: &mut Controller<UNITS>,
        now_ms: u64,
        observe: impl FnOnce() -> (Checks, [Signals; UNITS]),
    ) -> Result<Dispatch, Denied> {
        let Some(wake) = self.pending.take() else {
            return Ok(Dispatch::Empty);
        };
        if controller.motion_callback(wake, now_ms, observe)? {
            return Ok(Dispatch::Ran);
        }
        if controller.motion_wake() == Some(wake) {
            self.pending = Some(wake);
            return Ok(Dispatch::Early);
        }
        Ok(Dispatch::Stale)
    }
}

/// How one ordinary foreground turn found its timer. Independent safety
/// checks still run even when no motion has been requested.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Poll {
    Regular,
    Due,
    Recovered,
}

impl MotionQueue {
    /// Periodic foreground fallback, including when no interrupt arrived.
    /// Reconcile from the controller after one turn, even after a stall.
    pub fn poll<const UNITS: usize>(
        &mut self,
        controller: &mut Controller<UNITS>,
        now_ms: u64,
        checks: Checks,
        signals: [Signals; UNITS],
    ) -> Result<Poll, Denied> {
        let queued = self.pending.take();
        let result = match controller.motion_wake() {
            Some(wake) if now_ms >= wake.due_ms() => {
                if queued == Some(wake) {
                    Poll::Due
                } else {
                    Poll::Recovered
                }
            }
            _ => Poll::Regular,
        };
        controller.tick(now_ms, checks, signals)?;
        self.pending = controller.motion_wake();
        Ok(result)
    }
}
