// SPDX-License-Identifier: MIT
//! Private synthetic slots for one mechanism. No physical addresses or I/O.
use super::{History, Identity};
use mountweazle_core::record::checksum;

const MAGIC: &[u8; 4] = b"MWHC";
const VERSION: u8 = 1;
const CRC: usize = 66;
const MARKER: usize = CRC + 4;
pub type Slot = [u8; MARKER + 2];
pub type Pair = [Slot; 2];
pub const BLANK: Pair = [[0xff; MARKER + 2]; 2];

/// Injection points after each synthetic operation. A false return models
/// losing the session, including the ambiguous interval after commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Erase,
    Halfword(usize),
    Commit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Busy,
    Incomplete,
    Corrupt,
    Unsupported,
    WrongOwner,
    Conflict,
    Stale,
    Exhausted,
    Interrupted,
    Readback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub generation: u32,
    pub boot: u64,
    pub attach: u64,
    /// The other slot is nonblank without a complete marker. A newer save may have been lost.
    pub unfinished_peer: bool,
}

/// Lifetime use is independent of resettable read statistics.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub starts: u32,
    pub steps: u32,
    pub runtime_ms: u64,
}

impl Usage {
    pub(crate) fn including(self, motion: crate::controller::Motion) -> Self {
        Self {
            starts: self.starts.saturating_add(motion.starts),
            steps: self.steps.saturating_add(motion.steps),
            runtime_ms: self.runtime_ms.saturating_add(motion.runtime_ms),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Totals {
    usage: Usage,
    samples: u32,
    failures: u32,
    multiple: bool,
}

impl Totals {
    fn capture(history: &History, usage: Usage) -> Self {
        Self {
            usage,
            samples: history.samples,
            failures: history.failures,
            multiple: history.multiple,
        }
    }
}

#[derive(PartialEq, Eq)]
struct Record {
    origin: Origin,
    totals: Totals,
}

// Explicit little-endian fields. No raw struct copies or media identifiers.
fn prepare(id: Identity, generation: u32, totals: Totals) -> Slot {
    let mut slot = BLANK[0];
    slot[..4].copy_from_slice(MAGIC);
    slot[4] = VERSION;
    slot[5] = u8::from(totals.multiple);
    slot[6..10].copy_from_slice(&generation.to_le_bytes());
    slot[10..18].copy_from_slice(&id.controller.to_le_bytes());
    slot[18..26].copy_from_slice(&id.mechanism.to_le_bytes());
    slot[26..34].copy_from_slice(&id.boot.to_le_bytes());
    slot[34..42].copy_from_slice(&id.attach.to_le_bytes());
    slot[42..46].copy_from_slice(&totals.samples.to_le_bytes());
    slot[46..50].copy_from_slice(&totals.failures.to_le_bytes());
    slot[50..54].copy_from_slice(&totals.usage.starts.to_le_bytes());
    slot[54..58].copy_from_slice(&totals.usage.steps.to_le_bytes());
    slot[58..CRC].copy_from_slice(&totals.usage.runtime_ms.to_le_bytes());
    let crc = checksum(&slot[..CRC]);
    slot[CRC..MARKER].copy_from_slice(&crc.to_le_bytes());
    slot
}

fn inspect(slot: &Slot, id: Identity) -> Result<Option<Record>, Error> {
    if slot[MARKER..] != [0, 0] {
        return Ok(None);
    }
    // A corrupt committed record might be a newer statistics reset. Do
    // not silently resurrect the other slot's counters in that case.
    if slot[CRC..MARKER] != checksum(&slot[..CRC]).to_le_bytes() {
        return Err(Error::Corrupt);
    }
    if &slot[..4] != MAGIC || slot[4] != VERSION {
        return Err(Error::Unsupported);
    }
    if slot[10..18] != id.controller.to_le_bytes() || slot[18..26] != id.mechanism.to_le_bytes() {
        return Err(Error::WrongOwner);
    }
    let word = |offset| u32::from_le_bytes(core::array::from_fn(|index| slot[offset + index]));
    let wide = |offset| u64::from_le_bytes(core::array::from_fn(|index| slot[offset + index]));
    let origin = Origin {
        generation: word(6),
        boot: wide(26),
        attach: wide(34),
        unfinished_peer: false,
    };
    let totals = Totals {
        usage: Usage {
            starts: word(50),
            steps: word(54),
            runtime_ms: wide(58),
        },
        samples: word(42),
        failures: word(46),
        multiple: slot[5] == 1,
    };
    if origin.generation == 0
        || slot[5] > 1
        || totals.failures > totals.samples
        || (totals.multiple && totals.failures < 2)
    {
        return Err(Error::Corrupt);
    }
    Ok(Some(Record { origin, totals }))
}

fn latest(slots: &Pair, id: Identity) -> Result<Option<(usize, Record)>, Error> {
    let left = inspect(&slots[0], id)?;
    let right = inspect(&slots[1], id)?;
    Ok(match (left, right) {
        (None, None) if slots != &BLANK => return Err(Error::Incomplete),
        (None, None) => None,
        (Some(record), None) => Some((0, record)),
        (None, Some(record)) => Some((1, record)),
        (Some(first), Some(second)) => {
            if first.origin.generation == second.origin.generation && first != second {
                return Err(Error::Conflict);
            }
            if first.origin.generation >= second.origin.generation {
                Some((0, first))
            } else {
                Some((1, second))
            }
        }
    })
}

pub(crate) fn restore(
    slots: &Pair,
    id: Identity,
) -> Result<Option<(History, Origin, Usage)>, Error> {
    let Some((index, mut record)) = latest(slots, id)? else {
        return Ok(None);
    };
    if record.origin.boot == id.boot {
        return Err(Error::Stale);
    }
    let peer = &slots[1 - index];
    record.origin.unfinished_peer = peer[MARKER..] != [0, 0] && peer != &BLANK[0];
    let history = History {
        samples: record.totals.samples,
        failures: record.totals.failures,
        multiple: record.totals.multiple,
        ..History::new(id)
    };
    Ok(Some((history, record.origin, record.totals.usage)))
}

pub(crate) fn save(
    slots: &mut Pair,
    history: &History,
    usage: Usage,
    expected: u32,
    after: &mut dyn FnMut(Step, &mut Slot) -> bool,
) -> Result<u32, Error> {
    let active = latest(slots, history.id)?;
    let generation = active
        .as_ref()
        .map_or(0, |(_, record)| record.origin.generation);
    if generation != expected {
        return Err(Error::Stale);
    }
    let totals = Totals::capture(history, usage);
    if active
        .as_ref()
        .is_some_and(|(_, record)| record.totals == totals)
    {
        return Ok(generation);
    }
    let next = generation.checked_add(1).ok_or(Error::Exhausted)?;
    let target = &mut slots[active.map_or(0, |(index, _)| 1 - index)];
    let mut image = prepare(history.id, next, totals);
    target.fill(0xff);
    if !after(Step::Erase, target) {
        return Err(Error::Interrupted);
    }
    for offset in (0..MARKER).step_by(2) {
        target[offset..offset + 2].copy_from_slice(&image[offset..offset + 2]);
        if !after(Step::Halfword(offset), target) {
            return Err(Error::Interrupted);
        }
    }
    if target != &image {
        return Err(Error::Readback);
    }
    target[MARKER..].fill(0);
    if !after(Step::Commit, target) {
        return Err(Error::Interrupted);
    }
    image[MARKER..].fill(0);
    if target != &image {
        return Err(Error::Readback);
    }
    Ok(next)
}
