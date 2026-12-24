// SPDX-License-Identifier: MIT
//! Exclusive polling owner of a settings save. The caller reserves a scratch
//! page until final readback and keeps journal work off this controller.
use crate::{
    flash_service::{Completion, Flash, Operation},
    persistence::{Error, Write, replacement_bytes},
    record::PAGE_BYTES,
    settings::{Candidate, Limits},
};
use core::num::NonZeroU32;

struct Save {
    slot      : usize,
    generation: u32,
    next      : Operation,
    launched  : Option<u64>,
}

pub struct Writer<'a> {
    image  : &'a mut [u8; PAGE_BYTES],
    timeout: NonZeroU32,
    pending: Option<Save>,
    failed : bool,
}

impl<'a> Writer<'a> {
    pub fn new(image: &'a mut [u8; PAGE_BYTES], timeout: NonZeroU32) -> Self {
        Self {
            image,
            timeout,
            pending: None,
            failed : false,
        }
    }

    /// A failed transaction may still have an in-flight marker. Require an
    /// independent idle check and a fresh boot scan before any further use.
    pub fn reserved(&self) -> bool {
        self.failed || self.pending.is_some()
    }

    pub fn prepare(
        &mut self,
        slots    : [&[u8]; 2],
        expected : Option<u32>,
        candidate: &Candidate<'_>,
        limits   : &Limits,
    ) -> Result<(), Error> {
        self.prepare_bytes(slots, expected, candidate.bytes, limits)
    }

    /// Validate mailbox bytes once under the current board limits.
    pub fn prepare_bytes(
        &mut self,
        slots   : [&[u8]; 2],
        expected: Option<u32>,
        bytes   : &[u8],
        limits  : &Limits,
    ) -> Result<(), Error> {
        if self.reserved() {
            return Err(Error::Busy);
        }

        let plan = replacement_bytes(slots, expected, bytes, limits, self.image)?;
        self.pending = Some(Save {
                           slot      : plan.index,
                           generation: plan.generation,
                           next      : Operation::Erase,
                           launched  : None,
                       });
        Ok(())
    }

    /// Settings-relative pages 0 and 1 only. Observe an outstanding operation
    /// even outside a write window. Never issue a second command in one turn.
    pub fn poll(
        &mut self,
        flash : &mut impl Flash,
        now   : u64,
        window: bool,
        limits: &Limits,
    ) -> Result<Option<u32>, Error> {
        if self.failed {
            return Err(Error::Unavailable);
        }

        let Some(save) = &mut self.pending else {
            return Ok(None);
        };

        // Fail closed on every error path, including ambiguous completion.
        self.failed = true;

        if let Some(start) = save.launched {
            if now < start || now - start >= u64::from(self.timeout.get()) {
                return Err(Error::Unavailable);
            }

            match flash.completion() {
                Completion::Busy => {
                    self.failed = false;
                    return Ok(None);
                }

                Completion::Failed(_) => return Err(Error::Unavailable),
                Completion::Done      => {}
            }

            let plan = Write {
                index     : save.slot,
                generation: save.generation,
                image     : self.image,
            };

            save.next = match save.next {
                Operation::Erase => {
                    let erased = flash.page(save.slot);

                    if erased.len() != PAGE_BYTES || erased.iter().any(|byte| *byte != 0xff) {
                        return Err(Error::Readback);
                    }

                    Operation::ProgramBody
                }

                Operation::ProgramBody => {
                    plan.verify_before_marker(flash.page(save.slot))?;
                    Operation::ProgramMarker
                }

                Operation::ProgramMarker => {
                    plan.verified_settings([flash.page(0), flash.page(1)], limits)?;
                    self.pending = None;
                    self.failed  = false;
                    return Ok(Some(plan.generation));
                }
            };

            save.launched = None;
        } else if window {
            flash
                .start(save.slot, save.next, self.image)
                .map_err(|_| Error::Unavailable)?;
            save.launched = Some(now);
        }

        self.failed = false;
        Ok(None)
    }
}
