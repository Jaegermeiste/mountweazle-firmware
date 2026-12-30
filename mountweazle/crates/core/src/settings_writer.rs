// SPDX-License-Identifier: MIT
//! Exclusive polling owner of a settings save. The caller reserves a scratch
//! page until final readback and keeps journal work off this controller.
use crate::{
    diagnostic_fat::Workspace,
    diagnostic_store::Bank,
    flash_service::{Completion, Flash, Operation},
    persistence::{Error, Write, replacement_bytes},
    record::PAGE_BYTES,
    settings::{Candidate, Limits},
    snapshot,
};
use core::num::NonZeroU32;

/// Explicit maintenance requests only. A mount, file close or bus reset
/// never authorizes a save. The caller pins the selected banks and slots
/// while preparing, then reserves the controller through final readback.
pub enum Change<'a> {
    Editor {
        banks    : [&'a Bank; 2],
        revision : u32,
        profiles : &'a [&'a str],
        workspace: &'a mut Workspace,
        files    : &'a mut [u8],
        assembled: &'a mut [u8],
    },
    Rollback {
        backup    : &'a [u8],
        controller: [u32; 3],
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum ChangeError {
    Editor(snapshot::StagedError),
    Backup(snapshot::Error),
    Save(Error),
}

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

    /// Freeze a complete candidate in the writer's own page. The expected
    /// generation belongs to settings, independent of the editor revision
    /// and the backup's origin generation. Rollback is a new commit.
    pub fn prepare_change(
        &mut self,
        slots   : [&[u8]; 2],
        expected: u32,
        change  : Change<'_>,
        limits  : &Limits,
    ) -> Result<(), ChangeError> {
        if self.reserved() {
            return Err(ChangeError::Save(Error::Busy));
        }

        let candidate = match change {
            Change::Editor {
                banks,
                revision,
                profiles,
                workspace,
                files,
                assembled,
            } => snapshot::from_staging(
                banks, revision, profiles, limits, workspace, files, assembled,
            )
            .map_err(ChangeError::Editor)?,

            Change::Rollback { backup, controller } => {
                snapshot::import_same_controller(backup, controller, limits)
                    .map_err(ChangeError::Backup)?
                    .candidate
            }
        };

        self.prepare(slots, Some(expected), &candidate, limits)
            .map_err(ChangeError::Save)
    }

    /// Explicit portable import. A source generation is provenance only.
    /// This path never grants same-controller rollback or commands an erase.
    /// The caller must approve the source independently before polling.
    pub fn prepare_portable(
        &mut self,
        slots   : [&[u8]; 2],
        expected: Option<u32>,
        backup  : &[u8],
        limits  : &Limits,
    ) -> Result<snapshot::Origin, ChangeError> {
        if self.reserved() {
            return Err(ChangeError::Save(Error::Busy));
        }

        let imported = snapshot::import(backup, limits).map_err(ChangeError::Backup)?;
        self.prepare(slots, expected, &imported.candidate, limits)
            .map_err(ChangeError::Save)?;
        Ok(imported.origin)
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

    /// A separate trusted request must supply the complete candidate. A
    /// matching prefix is evidence of compatibility, never authorization.
    /// Keep the interrupted first slot intact, even after verification.
    pub fn prepare_first_recovery(
        &mut self,
        slots : [&[u8]; 2],
        bytes : &[u8],
        limits: &Limits,
    ) -> Result<(), Error> {
        use crate::record::MARKER_BYTES;
        const FIRST_GENERATION: u32 = 1;

        if self.reserved() {
            return Err(Error::Busy);
        }

        let [source, spare] = slots;

        if source.len() != PAGE_BYTES || spare.len() != PAGE_BYTES {
            return Err(Error::Size);
        }

        if spare.iter().any(|&byte| byte != 0xff) {
            return Err(Error::Damaged);
        }

        crate::settings::validate(bytes, limits)
            .map_err(Error::Candidate)?
            .prepare(self.image, FIRST_GENERATION)
            .map_err(Error::Record)?;

        // Include the entire last programmed halfword. Erased padding
        // inside the record is legal. The prepared marker is still erased,
        // so even a partially programmed marker fails the comparison.
        let last = source
                       .as_chunks::<MARKER_BYTES>()
                       .0
                       .iter()
                       .rposition(|pair| *pair != [0xff; MARKER_BYTES])
                       .ok_or(Error::Empty)?;
        let end  = (last + 1) * MARKER_BYTES;

        if source[..end] != self.image[..end] {
            return Err(Error::Damaged);
        }

        self.pending = Some(Save {
                           slot      : 1,
                           generation: FIRST_GENERATION,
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

            match flash.progress(window) {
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
