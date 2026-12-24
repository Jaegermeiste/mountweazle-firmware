// SPDX-License-Identifier: MIT
//! Layout-independent M1 persistence planning. Callers own disjoint erase
//! domains and serialize reads through commit. No hardware access here.
use crate::{
    events::{EVENT_BYTES, Queue, encode_batch},
    flash_layout::{JOURNAL_LIMIT, MIN_RING},
    record::{self, Store},
    settings::{self, Candidate, Limits},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Record(record::Error),
    Recovery(settings::RecoveryError),
    Candidate(settings::Invalid),
    Size,
    Stale,
    Damaged,
    InvalidCrash,
    FullGeneration,
    Empty,
    Readback,
    Busy,
    Unavailable,
}

/// Prepared image has an erased final halfword. Before programming the marker
/// compare the whole slot independently against the retained immutable image.
pub struct Write<'a> {
    pub        index     : usize,
    pub        generation: u32,
    pub(crate) image     : &'a [u8],
}

impl Write<'_> {
    pub fn prepared(&self) -> &[u8] {
        self.image
    }

    /// Only publish the settings actually read back at a safe boundary.
    /// A late completion can still match its own slot after a newer save.
    /// Borrow the selected copy so callers cannot erase it while in use.
    pub fn verified_settings<'a>(
        &self,
        slots : [&'a [u8]; 2],
        limits: &Limits,
    ) -> Result<Candidate<'a>, Error> {
        let target = *slots.get(self.index).ok_or(Error::Readback)?;
        self.verify_after_marker(target)?;
        let written = record::inspect(target, Store::Settings)
                          .map_err(Error::Record)?
                          .ok_or(Error::Readback)?;

        if written.generation != self.generation {
            return Err(Error::Readback);
        }

        let (generation, active) = settings::recover(slots[0], slots[1], limits)
                                       .map_err(Error::Recovery)?
                                       .ok_or(Error::Readback)?;

        if generation != self.generation {
            return Err(Error::Stale);
        }

        Ok(active)
    }

    /// At a safe activation boundary, verify the current committed pair
    /// before touching the caller's RAM. Reparse the copy so all profile
    /// and instance references remain valid during later flash operations.
    pub fn freeze_settings<'a>(
        &self,
        slots : [&[u8]; 2],
        limits: &Limits,
        output: &'a mut [u8],
    ) -> Result<(u32, Candidate<'a>), Error> {
        let active = self.verified_settings(slots, limits)?;
        let bytes  = output.get_mut(..active.bytes.len()).ok_or(Error::Size)?;
        bytes.copy_from_slice(active.bytes);
        let frozen = settings::validate(bytes, limits).map_err(Error::Candidate)?;
        Ok((self.generation, frozen))
    }

    /// Require a byte-for-byte readback, including the still-erased marker.
    pub fn verify_before_marker(&self, readback: &[u8]) -> Result<(), Error> {
        if readback != self.image {
            return Err(Error::Readback);
        }

        Ok(())
    }

    /// Only the marker may differ from the prepared image after commit.
    pub fn verify_after_marker(&self, readback: &[u8]) -> Result<(), Error> {
        let end = self.image.len() - 2;

        if     readback.len()  != self.image.len()
            || readback[..end] != self.image[..end]
            || readback[end..] != [0; 2]
        {
            return Err(Error::Readback);
        }

        Ok(())
    }
}

/// Replace the inactive slot only when the observed active generation matches
/// the expected one. Empty, previously erased slots can start at generation 1.
/// An unreadable pair requires recovery before initialization.
pub fn replacement<'a>(
    slots    : [&[u8]; 2],
    expected : Option<u32>,
    candidate: &Candidate<'_>,
    limits   : &Limits,
    image    : &'a mut [u8],
) -> Result<Write<'a>, Error> {
    replacement_bytes(slots, expected, candidate.bytes, limits, image)
}

pub(crate) fn replacement_bytes<'a>(
    slots   : [&[u8]; 2],
    expected: Option<u32>,
    bytes   : &[u8],
    limits  : &Limits,
    image   : &'a mut [u8],
) -> Result<Write<'a>, Error> {
    if image.len() != slots[0].len() {
        return Err(Error::Size);
    }

    let candidate = settings::validate(bytes, limits).map_err(Error::Candidate)?;
    let current   = settings::recover(slots[0], slots[1], limits)
                        .map_err(Error::Recovery)?
                        .map(|(generation, _)| generation);

    if expected != current {
        return Err(Error::Stale);
    }

    if current.is_none()
        && slots
            .iter()
            .any(|slot| slot.iter().any(|byte| *byte != 0xff))
    {
        return Err(Error::Damaged);
    }

    let first      = record::inspect(slots[0], Store::Settings).map_err(Error::Record)?;
    let index      =
        usize::from(current.is_some() && first.map(|record| record.generation) == current);
    let generation = current
                         .unwrap_or(0)
                         .checked_add(1)
                         .ok_or(Error::FullGeneration)?;
    candidate
        .prepare(image, generation)
        .map_err(Error::Record)?;
    Ok(Write {
        index,
        generation,
        image,
    })
}

/// One batch per erase page for the rotation experiment. Provision separate
/// rings for faults and routine events. The caller dequeues the returned prefix
/// only after verify_after_marker succeeds. No fixed physical addresses.
pub fn journal_batch<'a, const QUEUE_DEPTH: usize>(
    pages  : &[&[u8]],
    queue  : &Queue<QUEUE_DEPTH>,
    payload: &mut [u8],
    image  : &'a mut [u8],
) -> Result<(Write<'a>, usize), Error> {
    scan(pages.iter().copied(), queue, payload, image)
}

/// Find the next page in generation order. If no record survives, require
/// an erased page rather than overwriting evidence of a torn write.
pub fn destination<'p>(
    pages     : impl ExactSizeIterator<Item = &'p [u8]>,
    page_bytes: usize,
) -> Result<(usize, u32), Error> {
    let page_count = pages.len();

    if     !(MIN_RING..=JOURNAL_LIMIT - MIN_RING).contains(&page_count)
        || !(64..=crate::record::PAGE_BYTES).contains(&page_bytes)
        || !page_bytes.is_multiple_of(2)
    {
        return Err(Error::Size);
    }

    let mut scan = RingScan::new();

    for page in pages {
        scan.observe(page, page_count, page_bytes)?;
    }

    scan.finish(page_count)
}

/// Only generation metadata survives a yield. Never retain a borrowed page.
pub(crate) struct RingScan {
    pub(crate) index            : usize,
               oldest_generation: u32,
               newest_generation: u32,
               ring_origin      : usize,
    // First erased page until a valid record defines the successor.
               next_page        : Option<usize>,
}

impl RingScan {
    pub(crate) fn new() -> Self {
        Self {
            index            : 0,
            oldest_generation: u32::MAX,
            newest_generation: 0,
            ring_origin      : 0,
            next_page        : None,
        }
    }

    pub(crate) fn observe(
        &mut self,
        page      : &[u8],
        page_count: usize,
        page_bytes: usize,
    ) -> Result<(), Error> {
        if page.len() != page_bytes {
            return Err(Error::Size);
        }

        if let Some(record) = record::inspect(page, Store::Events).map_err(Error::Record)? {
            // Every surviving generation must map to one distinct position
            // in the same circular sequence, including after a torn erase.
            let generation_offset =
                (self.index + page_count - record.generation as usize % page_count) % page_count;

            if self.newest_generation != 0 && self.ring_origin != generation_offset {
                return Err(Error::Damaged);
            }

            self.ring_origin       = generation_offset;
            self.oldest_generation = self.oldest_generation.min(record.generation);

            if record.generation > self.newest_generation {
                self.newest_generation = record.generation;
                self.next_page         = Some((self.index + 1) % page_count);
            }
        } else if self.next_page.is_none() && page.iter().all(|&byte| byte == 0xff) {
            self.next_page = Some(self.index);
        }

        self.index += 1;
        Ok(())
    }

    pub(crate) fn finish(self, page_count: usize) -> Result<(usize, u32), Error> {
        if     self.newest_generation                                     != 0
            && (self.newest_generation - self.oldest_generation) as usize >= page_count
        {
            return Err(Error::Damaged);
        }

        let generation = self
                             .newest_generation
                             .checked_add(1)
                             .ok_or(Error::FullGeneration)?;
        Ok((self.next_page.ok_or(Error::Damaged)?, generation))
    }
}

fn scan<'a, 'p, const QUEUE_DEPTH: usize>(
    pages  : impl ExactSizeIterator<Item = &'p [u8]>,
    queue  : &Queue<QUEUE_DEPTH>,
    payload: &mut [u8],
    image  : &'a mut [u8],
) -> Result<(Write<'a>, usize), Error> {
    encode_at(destination(pages, image.len())?, queue, payload, image)
}

fn encode_at<'a, const QUEUE_DEPTH: usize>(
    (next, generation): (usize, u32),
    queue             : &Queue<QUEUE_DEPTH>,
    payload           : &mut [u8],
    image             : &'a mut [u8],
) -> Result<(Write<'a>, usize), Error> {
    let capacity = payload
                       .len()
                       .min(image.len() - (record::PAGE_BYTES - record::MAX_PAYLOAD));
    let count    = encode_batch(queue, &mut payload[..capacity]);

    if count == 0 {
        return Err(Error::Empty);
    }

    record::prepare(
        image,
        Store::Events,
        generation,
        &payload[..EVENT_BYTES * count],
    )
    .map_err(Error::Record)?;
    Ok((
        Write {
            index: next,
            generation,
            image,
        },
        count,
    ))
}

#[derive(Clone, Copy)]
struct Pending {
    index     : usize,
    generation: u32,
    count     : usize,
}

/// Cooperative owner of one event queue, one prepared page and one dedicated
/// journal ring. Service in one execution context; the adapter owns physical
/// page operations and must drain its callbacks before replacing this writer.
/// The queue and in-flight plan are volatile across controller resets.
pub struct JournalWriter<const QUEUE_DEPTH: usize, const PAGE_BYTES: usize> {
    queue  : Queue<QUEUE_DEPTH>,
    image  : [u8; PAGE_BYTES],
    pending: Option<Pending>,
}

impl<const QUEUE_DEPTH: usize, const PAGE_BYTES: usize> Default
    for JournalWriter<QUEUE_DEPTH, PAGE_BYTES>
{
    fn default() -> Self {
        Self {
            queue  : Queue::default(),
            image  : [0; PAGE_BYTES],
            pending: None,
        }
    }
}

impl<const QUEUE_DEPTH: usize, const PAGE_BYTES: usize> JournalWriter<QUEUE_DEPTH, PAGE_BYTES> {
    pub fn enqueue(&mut self, event: crate::events::Event) -> bool {
        self.queue.push(event)
    }

    /// Read volatile diagnostics without retiring any pending evidence.
    pub fn queued(&self, index: usize) -> Option<crate::events::Event> {
        self.queue.peek(index)
    }

    pub(crate) fn has_queued(&self) -> bool {
        !self.queue.is_empty()
    }

    pub fn dropped(&self) -> u32 {
        self.queue.dropped
    }

    /// Freeze the current FIFO prefix. An outstanding write must be reconciled
    /// against its target page before another batch can start.
    pub fn begin(&mut self, pages: &[&[u8]], scratch: &mut [u8]) -> Result<(), Error> {
        self.begin_iter(pages.iter().copied(), scratch)
    }

    pub(crate) fn begin_iter<'p>(
        &mut self,
        pages  : impl ExactSizeIterator<Item = &'p [u8]>,
        scratch: &mut [u8],
    ) -> Result<(), Error> {
        if self.pending.is_some() {
            return Err(Error::Busy);
        }

        self.begin_at(destination(pages, PAGE_BYTES)?, scratch)
    }

    // Called only for an idle writer after every page has been inspected.
    pub(crate) fn begin_at(
        &mut self,
        target : (usize, u32),
        scratch: &mut [u8],
    ) -> Result<(), Error> {
        let (write, count) = encode_at(target, &self.queue, scratch, &mut self.image)?;
        self.pending = Some(Pending {
                           index     : write.index,
                           generation: write.generation,
                           count,
                       });
        Ok(())
    }

    /// One dedicated crash batch. A zero FIFO count preserves all ordinary
    /// events queued during archival. The same readback/marker protocol applies.
    pub(crate) fn begin_crash<'p>(
        &mut self,
        pages : impl ExactSizeIterator<Item = &'p [u8]>,
        report: &crate::retained::Report<'_>,
    ) -> Result<bool, Error> {
        if self.pending.is_some() {
            return Err(Error::Busy);
        }

        let mut found   = false;
        let mut invalid = false;
        let     pages   = pages.inspect(|page| {
                              if let Ok(Some(entry)) = record::inspect(page, Store::Events) {
                                  found   |= report.matches(entry.payload);
                                  invalid |= crate::retained::decode(entry.payload).is_err();
                              }
                          });
        let destination = destination(pages, PAGE_BYTES);

        if invalid {
            return Err(Error::Damaged);
        }

        if found && matches!(destination, Ok(_) | Err(Error::FullGeneration)) {
            return Ok(false);
        }

        let (index, generation) = destination?;
        report
            .prepare(&mut self.image, generation)
            .map_err(Error::Record)?;
        self.pending = Some(Pending {
                           index,
                           generation,
                           count: 0,
                       });
        Ok(true)
    }

    /// Retrieve the same immutable image for programming, verification or a
    /// retry. Following an uncertain completion, read the target first.
    pub fn pending(&self) -> Option<Write<'_>> {
        let pending = self.pending?;
        Some(Write {
            index     : pending.index,
            generation: pending.generation,
            image     : &self.image,
        })
    }

    /// Check the actual slot and its entire committed image before removing
    /// any records. On error the frozen prefix and all newer arrivals survive.
    pub fn acknowledge(&mut self, index: usize, readback: &[u8]) -> Result<usize, Error> {
        let pending = self.pending.ok_or(Error::Stale)?;

        if index != pending.index {
            return Err(Error::Stale);
        }

        Write {
            index     : pending.index,
            generation: pending.generation,
            image     : &self.image,
        }
        .verify_after_marker(readback)?;

        // Only enqueue is exposed between begin and acknowledge, so the
        // complete frozen prefix is still owned by this writer.
        for _ in 0..pending.count {
            self.queue.pop().expect("frozen journal prefix");
        }

        self.pending = None;
        Ok(pending.count.max(1)) // A dedicated crash batch commits one fault.
    }
}

use crate::completion::{Slot, Ticket};

/// One retained controller slot across transactions and USB resets. The
/// platform holds the outer SRAM lease until actual controller drain. No
/// interrupt may retain the borrowed image or manufacture a completion.
pub type Controller = Slot<0>;
pub type Submission = Ticket<0>;

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Waiting,
    ProgramMarker(Submission),
    Verified,
    Discarded,
}

#[must_use]
pub struct Commit<'a> {
    controller: &'a mut Controller,
    plan      : Write<'a>,
    marker    : bool,
    finished  : bool,
}

impl<'a> Commit<'a> {
    /// Call under exclusive storage ownership after validating the inactive
    /// destination. The first ticket covers an erase/body operation.
    pub fn begin(
        controller: &'a mut Controller,
        plan      : Write<'a>,
    ) -> Result<(Self, Submission), Error> {
        let ticket = controller.submit().ok_or(Error::Busy)?;
        Ok((
            Self {
                controller,
                plan,
                marker  : false,
                finished: false,
            },
            ticket,
        ))
    }

    pub fn plan(&self) -> &Write<'a> {
        &self.plan
    }

    /// A timeout or reset revokes both stages. An uncertain marker may
    /// already be durable. Recover by scanning the slots, never by replay.
    pub fn cancel(&mut self) {
        if !self.finished {
            self.controller.cancel();
        }
    }

    /// Release the ticket after cancellation only when the controller is idle.
    pub fn drain_cancelled(&mut self, quiescent: bool) -> bool {
        if self.finished || !self.controller.drain(quiescent) {
            return false;
        }

        self.finished = true;
        true
    }

    /// None means still busy. Err means a terminal controller failure.
    /// Only pass fresh independent readback of the indicated destination.
    pub fn observe(
        &mut self,
        ticket : Submission,
        index  : usize,
        outcome: Option<Result<&[u8], ()>>,
    ) -> Progress {
        if self.finished || !self.controller.complete(ticket, outcome.is_some()) {
            return Progress::Waiting;
        }

        self.finished = true;
        let Some(Ok(bytes)) = outcome else {
            return Progress::Discarded;
        };

        if index != self.plan.index {
            return Progress::Discarded;
        }

        if self.marker {
            return if self.plan.verify_after_marker(bytes).is_ok() {
                Progress::Verified
            } else {
                Progress::Discarded
            };
        }

        if self.plan.verify_before_marker(bytes).is_err() {
            return Progress::Discarded;
        }

        let Some(next) = self.controller.submit() else {
            return Progress::Discarded;
        };
        self.finished = false;
        self.marker   = true;
        Progress::ProgramMarker(next)
    }
}

#[cfg(test)]
#[test]
fn repeated_crash_request_keeps_pending_image() {
    use crate::{
        record::PAGE_BYTES,
        retained::{REPORT_BYTES, Retained},
    };
    let slot = Retained::empty();
    assert!(
        slot.capture(b"CRITICAL Rust assert boot=7 last_uptime_s=42\r\nprobe.rs:1:2 in run\r\n")
    );
    let mut copy   = [0; REPORT_BYTES];
    let     report = slot.recover(&mut copy).unwrap().unwrap();
    let     erased = [0xff; PAGE_BYTES];
    let     pages  = [erased.as_slice(); 2];
    let mut writer = JournalWriter::<2, PAGE_BYTES>::default();
    assert_eq!(writer.begin_crash(pages.into_iter(), &report), Ok(true));
    let mut first = erased;
    first.copy_from_slice(writer.pending().unwrap().prepared());
    assert_eq!(
        writer.begin_crash(pages.into_iter(), &report),
        Err(Error::Busy)
    );
    assert_eq!(writer.pending().unwrap().prepared(), first);
}
