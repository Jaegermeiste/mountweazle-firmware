// SPDX-License-Identifier: MIT
//! One serialized slot per physical source, retained across USB resets.
//! A ticket is copied at submission, never reconstructed in an interrupt.
//! The platform must stop all users before dropping the owner at shutdown.
use core::num::NonZeroU32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ticket<const SOURCE: u8>(NonZeroU32);

#[derive(Default)]
pub struct Slot<const SOURCE: u8> {
    serial: u32,
    active: bool,
    retiring: bool,
}

impl<const SOURCE: u8> Slot<SOURCE> {
    pub fn available(&self) -> bool {
        !self.active && self.serial != u32::MAX
    }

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
        self.active = true;
    }

    pub fn drain(&mut self, quiescent: bool) -> bool {
        if !self.retiring || !quiescent {
            return false;
        }
        self.retiring = false;
        self.active = false;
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
