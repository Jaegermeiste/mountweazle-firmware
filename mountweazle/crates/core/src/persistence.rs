// SPDX-License-Identifier: MIT
//! Layout-independent M1 persistence planning. Callers own disjoint erase
//! domains and serialize reads through commit. No hardware access here.
use crate::{
    events::{EVENT_BYTES, Queue, encode_batch},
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
    FullGeneration,
    Empty,
    Readback,
    Busy,
    Unavailable,
}
/// Prepared image has an erased final halfword. Before programming the marker
/// compare the whole slot independently against the retained immutable image.
pub struct Write<'a> {
    pub index: usize,
    pub generation: u32,
    pub(crate) image: &'a [u8],
}
impl Write<'_> {
    pub fn prepared(&self) -> &[u8] {
        self.image
    }
    pub fn verify_before_marker(&self, readback: &[u8]) -> Result<(), Error> {
        if readback != self.image {
            return Err(Error::Readback);
        }
        Ok(())
    }
    pub fn verify_after_marker(&self, readback: &[u8]) -> Result<(), Error> {
        let end = self.image.len() - 2;
        if readback.len() != self.image.len()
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
    slots: [&[u8]; 2],
    expected: Option<u32>,
    candidate: &Candidate<'_>,
    limits: &Limits,
    image: &'a mut [u8],
) -> Result<Write<'a>, Error> {
    if image.len() != slots[0].len() {
        return Err(Error::Size);
    }
    settings::validate(candidate.bytes, limits).map_err(Error::Candidate)?;
    let current = settings::recover(slots[0], slots[1], limits)
        .map_err(Error::Recovery)?
        .map(|(generation, _)| generation);
    if expected != current {
        return Err(Error::Stale);
    }
    if current.is_none() && slots.iter().any(|s| s.iter().any(|b| *b != 0xff)) {
        return Err(Error::Damaged);
    }
    let first = record::inspect(slots[0], Store::Settings).map_err(Error::Record)?;
    let index = usize::from(current.is_some() && first.map(|r| r.generation) == current);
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

/// Upper bound from the approved CCT7 layout. A real backend must expose
/// only the dedicated ring, excluding settings and other reserved stores.
pub(crate) const MAX_STORE_PAGES: usize = {
    const CCT7_KIB: usize = 256;
    const BOOT_KIB: usize = 16;
    const STOCK_APP_KIB: usize = 48;
    const GUARD_PAGES: usize = 1;
    (CCT7_KIB - BOOT_KIB - STOCK_APP_KIB) * 1024 / record::PAGE_BYTES - GUARD_PAGES
};

/// One batch per erase page for the rotation experiment. Provision separate
/// rings for faults and routine events. The caller dequeues the returned prefix
/// only after verify_after_marker succeeds. No fixed physical addresses.
pub fn journal_batch<'a, const N: usize>(
    pages: &[&[u8]],
    queue: &Queue<N>,
    payload: &mut [u8],
    image: &'a mut [u8],
) -> Result<(Write<'a>, usize), Error> {
    scan(pages.iter().copied(), queue, payload, image)
}

fn scan<'a, 'p, const N: usize>(
    pages: impl ExactSizeIterator<Item = &'p [u8]>,
    queue: &Queue<N>,
    payload: &mut [u8],
    image: &'a mut [u8],
) -> Result<(Write<'a>, usize), Error> {
    let count_pages = pages.len();
    if !(2..=MAX_STORE_PAGES).contains(&count_pages)
        || !(64..=crate::record::PAGE_BYTES).contains(&image.len())
        || !image.len().is_multiple_of(2)
    {
        return Err(Error::Size);
    }
    let mut oldest = u32::MAX;
    let mut origin = None;
    let mut newest = 0;
    let mut next = 0;
    let mut erased = None;
    for (index, page) in pages.enumerate() {
        if page.len() != image.len() {
            return Err(Error::Size);
        }
        if let Some(record) = record::inspect(page, Store::Events).map_err(Error::Record)? {
            // Every surviving generation must map to one distinct position
            // in the same circular sequence, including after a torn erase.
            let phase =
                (index + count_pages - record.generation as usize % count_pages) % count_pages;
            if origin.is_some_and(|first| first != phase) {
                return Err(Error::Damaged);
            }
            origin = Some(phase);
            oldest = oldest.min(record.generation);
            if record.generation > newest {
                newest = record.generation;
                next = (index + 1) % count_pages;
            }
        } else if newest == 0 && erased.is_none() && page.iter().all(|&b| b == 0xff) {
            erased = Some(index);
        }
    }
    if newest != 0 && (newest - oldest) as usize >= count_pages {
        return Err(Error::Damaged);
    }
    if newest == 0 {
        next = erased.ok_or(Error::Damaged)?;
    }
    let generation = newest.checked_add(1).ok_or(Error::FullGeneration)?;
    let capacity = payload
        .len()
        .min(image.len() - (record::PAGE_BYTES - record::MAX_PAYLOAD));
    let count = encode_batch(queue, &mut payload[..capacity]);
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
    index: usize,
    generation: u32,
    count: usize,
}

/// Cooperative owner of one event queue, one prepared page and one dedicated
/// journal ring. Service in one execution context; the adapter owns physical
/// page operations and must drain its callbacks before replacing this writer.
/// The queue and in-flight plan are volatile across controller resets.
pub struct JournalWriter<const N: usize, const PAGE: usize> {
    queue: Queue<N>,
    image: [u8; PAGE],
    pending: Option<Pending>,
}

impl<const N: usize, const PAGE: usize> Default for JournalWriter<N, PAGE> {
    fn default() -> Self {
        Self {
            queue: Queue::default(),
            image: [0; PAGE],
            pending: None,
        }
    }
}

impl<const N: usize, const PAGE: usize> JournalWriter<N, PAGE> {
    pub fn enqueue(&mut self, event: crate::events::Event) -> bool {
        self.queue.push(event)
    }

    /// Read volatile diagnostics without retiring any pending evidence.
    pub fn queued(&self, index: usize) -> Option<crate::events::Event> {
        self.queue.peek(index)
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
        pages: impl ExactSizeIterator<Item = &'p [u8]>,
        scratch: &mut [u8],
    ) -> Result<(), Error> {
        if self.pending.is_some() {
            return Err(Error::Busy);
        }
        let (write, count) = scan(pages, &self.queue, scratch, &mut self.image)?;
        self.pending = Some(Pending {
            index: write.index,
            generation: write.generation,
            count,
        });
        Ok(())
    }

    /// Retrieve the same immutable image for programming, verification or a
    /// retry. Following an uncertain completion, read the target first.
    pub fn pending(&self) -> Option<Write<'_>> {
        let p = self.pending?;
        Some(Write {
            index: p.index,
            generation: p.generation,
            image: &self.image,
        })
    }

    /// Check the actual slot and its entire committed image before removing
    /// any records. On error the frozen prefix and all newer arrivals survive.
    pub fn acknowledge(&mut self, index: usize, readback: &[u8]) -> Result<usize, Error> {
        let p = self.pending.ok_or(Error::Stale)?;
        if index != p.index {
            return Err(Error::Stale);
        }
        Write {
            index: p.index,
            generation: p.generation,
            image: &self.image,
        }
        .verify_after_marker(readback)?;
        // Only enqueue is exposed between begin and acknowledge, so the
        // complete frozen prefix is still owned by this writer.
        for _ in 0..p.count {
            self.queue.pop().expect("frozen journal prefix");
        }
        self.pending = None;
        Ok(p.count)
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
    plan: Write<'a>,
    marker: bool,
    finished: bool,
}

impl<'a> Commit<'a> {
    /// Call under exclusive storage ownership after validating the inactive
    /// destination. The first ticket covers an erase/body operation.
    pub fn begin(
        controller: &'a mut Controller,
        plan: Write<'a>,
    ) -> Result<(Self, Submission), Error> {
        let ticket = controller.submit().ok_or(Error::Busy)?;
        Ok((
            Self {
                controller,
                plan,
                marker: false,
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
        ticket: Submission,
        index: usize,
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
        self.marker = true;
        Progress::ProgramMarker(next)
    }
}
