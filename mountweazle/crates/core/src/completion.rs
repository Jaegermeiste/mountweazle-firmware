// SPDX-License-Identifier: MIT
//! One serialized slot per physical source, retained across USB resets.
//! A ticket is copied at submission, never reconstructed in an interrupt.
//! The platform must stop all users before dropping the owner at shutdown.
use core::num::NonZeroU32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ticket<const SOURCE: u8>(NonZeroU32);

#[derive(Default)]
pub struct Slot<const SOURCE: u8> {
    serial  : u32,
    active  : bool,
    retiring: bool,
}

impl<const SOURCE: u8> Slot<SOURCE> {
    pub fn available(&self) -> bool {
        !self.active && self.serial != u32::MAX
    }

    /// Issue a fresh ticket only for an idle source. Exhaustion is permanent
    /// so a delayed completion can never match a reused serial.
    pub fn submit(&mut self) -> Option<Ticket<SOURCE>> {
        if !self.available() {
            return None;
        }

        self.serial += 1;
        self.active = true;
        Some(Ticket(NonZeroU32::new(self.serial)?))
    }

    /// Validate a foreground batch before consuming either completion.
    pub(crate) fn owns(&self, ticket: Ticket<SOURCE>) -> bool {
        self.active && !self.retiring && self.serial == ticket.0.get()
    }

    /// Only a terminal observation after physical idle may consume the slot.
    pub fn complete(&mut self, ticket: Ticket<SOURCE>, idle: bool) -> bool {
        if !idle || !self.owns(ticket) {
            return false;
        }

        self.active = false;
        true
    }

    /// Serialized reset barrier. Stop submission first. Late notifications
    /// are rejected even while waiting for the backend to stop touching RAM.
    pub fn cancel(&mut self) {
        self.retiring = true;
        self.active   = true;
    }

    /// Release a cancelled slot only after the producer and its callbacks are idle.
    pub fn drain(&mut self, quiescent: bool) -> bool {
        if !self.retiring || !quiescent {
            return false;
        }

        self.retiring = false;
        self.active   = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exhaustion_survives_reset() {
        let mut slot = Slot::<1> {
            serial: u32::MAX - 1,
            ..Default::default()
        };
        let last = slot.submit().unwrap();
        assert!(slot.complete(last, true));
        slot.cancel();
        assert!(slot.drain(true));
        assert!(slot.submit().is_none());
    }
}

#[cfg(test)]
#[test]
fn last_controller_ticket_cannot_authorize_a_marker() {
    use crate::{
        diagnostic_fat::{Volume, Workspace},
        diagnostic_store::{Bank, replacement},
        persistence::{Commit, Controller, Progress},
        record::PAGE_BYTES,
    };
    let mut controller = Controller {
        serial: u32::MAX - 1,
        ..Default::default()
    };
    let mut workspace           = Workspace::empty();
    let     volume              = Volume::new(b"status", b"active", &mut workspace).unwrap();
    let     erased       : Bank = [[0xff; PAGE_BYTES]; 3];
    let mut image               = erased;
    let     plan                = replacement(&volume, [&erased; 2], None, &mut image).unwrap();
    let mut verified_body       = erased;
    verified_body
        .as_flattened_mut()
        .copy_from_slice(plan.prepared());
    let (mut commit, last) = Commit::begin(&mut controller, plan).unwrap();
    assert_eq!(
        commit.observe(last, 0, Some(Ok(verified_body.as_flattened()))),
        Progress::Discarded
    );
    assert!(controller.submit().is_none());
}
