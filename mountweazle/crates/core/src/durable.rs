// SPDX-License-Identifier: MIT
//! Exclusive settings and journal access to a checked store. No MMIO.
//! Keep this owner alive across USB resets, including a partially written body.
use crate::{
    flash_layout::{Plan, Region, STORE_BASE},
    flash_service::{Completion, Fault, Flash, Operation},
    journal_pools::JournalFlash,
    record::{MARKER_BYTES, PAGE_BYTES},
};

const MARKER: usize = PAGE_BYTES - MARKER_BYTES;
const _: () = assert!(MARKER_BYTES == 2 && MARKER.is_multiple_of(2));

/// Index zero is STORE_BASE. Each primitive must return only after the medium
/// is idle, including on error. On silicon this requires a separately qualified
/// SRAM busy window. No borrowed flash data may survive a mutable operation.
pub trait Medium {
    /// Require this owner to establish erase provenance before programming.
    fn requires_erase(&self) -> bool;

    fn read(&self, page: usize) -> &[u8; PAGE_BYTES];
    fn erase(&mut self, page: usize) -> Result<(), Fault>;
    fn program(&mut self, page: usize, offset: usize, value: u16) -> Result<(), Fault>;
}

// A pending record has an erased marker and belongs to this page class.
fn prepared_for(journal: bool, image: &[u8]) -> bool {
    let magic = if journal { b"MWEV" } else { b"MWCF" };
    image.len() == PAGE_BYTES && image.starts_with(magic) && image[MARKER..] == [0xff; 2]
}

struct Pending {
    journal: bool,
    page   : usize,
    offset : usize,
}

pub struct Controller<'a, Backend> {
    layout  : Plan,
    medium  : Backend,
    transfer: &'a mut [u8; PAGE_BYTES],
    pending : Option<Pending>,
}

pub struct View<'a, 'buffer, Backend, const JOURNAL: bool> {
    owner: &'a mut Controller<'buffer, Backend>,
}

impl<'buffer, Backend> Controller<'buffer, Backend> {
    pub fn new(layout: Plan, medium: Backend, transfer: &'buffer mut [u8; PAGE_BYTES]) -> Self {
        Self {
            layout,
            medium,
            transfer,
            pending: None,
        }
    }

    pub fn settings(&mut self) -> View<'_, 'buffer, Backend, false> {
        View { owner: self }
    }

    pub fn journal(&mut self) -> View<'_, 'buffer, Backend, true> {
        View { owner: self }
    }

    fn physical(&self, journal: bool, index: usize) -> Option<usize> {
        let layout = &self.layout;

        let (region, slot) = if !journal {
            (Region::Settings, index)
        } else if index < layout.critical {
            (Region::Critical, index)
        } else {
            (Region::Routine, index - layout.critical)
        };

        Some((layout.page(region, slot)? - STORE_BASE) / PAGE_BYTES)
    }
}

impl<Backend: Medium, const JOURNAL: bool> Flash for View<'_, '_, Backend, JOURNAL> {
    fn requires_erase(&self) -> bool {
        self.owner.medium.requires_erase()
    }

    fn page(&self, index: usize) -> &[u8] {
        match (
            self.owner.pending.as_ref(),
            self.owner.physical(JOURNAL, index),
        ) {
            (None, Some(page)) => self.owner.medium.read(page),
            _                  => &[],
        }
    }

    fn start(&mut self, index: usize, operation: Operation, image: &[u8]) -> Result<(), Fault> {
        let page  =  self
                         .owner
                         .physical(JOURNAL, index)
                         .ok_or(Fault::Protection)?;
        let owner = &mut self.owner;

        if owner.pending.is_some() || !prepared_for(JOURNAL, image) {
            return Err(Fault::Protection);
        }

        let mut offset = MARKER;

        match operation {
            Operation::Erase => owner.medium.erase(page)?,

            Operation::ProgramBody => {
                if owner.medium.read(page).iter().any(|byte| *byte != 0xff) {
                    return Err(Fault::Program);
                }

                owner.transfer.copy_from_slice(image);
                offset = 0;
            }

            Operation::ProgramMarker => {
                // Recheck the entire body and erased marker at the commit boundary.
                if owner.medium.read(page) != image {
                    return Err(Fault::Readback);
                }

                owner.medium.program(page, MARKER, 0)?;
            }
        }

        owner.pending = Some(Pending {
                            journal: JOURNAL,
                            page,
                            offset,
                        });
        Ok(())
    }

    fn completion(&mut self) -> Completion {
        self.progress(false)
    }

    fn progress(&mut self, window: bool) -> Completion {
        let owner         = &mut self.owner;
        let Some(pending) = &mut owner.pending else {
            return Completion::Failed(Fault::Protection);
        };

        if pending.journal != JOURNAL {
            return Completion::Failed(Fault::Protection);
        }

        if pending.offset  <  MARKER {
            if !window {
                return Completion::Busy;
            }

            let offset = pending.offset;
            let value  = u16::from_le_bytes([owner.transfer[offset], owner.transfer[offset + 1]]);

            if value != u16::MAX
                && let Err(fault) = owner.medium.program(pending.page, offset, value)
            {
                owner.pending = None;
                return Completion::Failed(fault);
            }

            pending.offset += 2;

            if pending.offset < MARKER {
                return Completion::Busy;
            }
        }

        owner.pending = None;
        Completion::Done
    }
}

impl<Backend: Medium> JournalFlash for View<'_, '_, Backend, true> {
    fn yield_after_page(&self) -> bool {
        true
    }

    fn accepts_partition(&self, critical: usize, routine: usize) -> bool {
        critical == self.owner.layout.critical && routine == self.owner.layout.routine
    }

    fn page_count(&self) -> usize {
        self.owner.layout.critical + self.owner.layout.routine
    }
}
