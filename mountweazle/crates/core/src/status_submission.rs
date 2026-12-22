// SPDX-License-Identifier: MIT
//! M1 read-only STATUS experiment. Serialize the entire receipt transaction,
//! including readback. Mount, file reads and recovery never submit work.
use crate::{
    persistence::Write,
    record::{self, Store},
};

    const PAYLOAD         : &[u8]    = b"[command]\noperation=status\n";
    const MAGIC           : &[u8; 4] = b"MWS2";
    const ANCHOR          : &[u8; 4] = b"MWRA";

pub type  Context                    = [u8; 16];

    const BOOT            : usize    = 4;
    const ID              : usize    = BOOT + 4;
    const CONFIG          : usize    = ID + 4;
    const LENGTH          : usize    = CONFIG + 4;
    const EPOCH           : usize    = LENGTH + 4;
    const CRC             : usize    = EPOCH + size_of::<Context>();
pub const SUBMISSION_BYTES: usize    = CRC + 4;
    const RECEIPT_BYTES   : usize    = SUBMISSION_BYTES + 4; // predecessor ID
    const FIRST           : u32      = 1;
    const CONFIRM         : &[u8]    = b"RESET STATUS RECEIPTS ";
pub const RESPONSE_BYTES  : usize    = CONFIRM.len() + 2 * size_of::<Context>();

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Request,
    Context,
    Replay,
    Integrity,
    Confirmation,
    Readback,
    Staging(crate::diagnostic_fat::Error),
    Unrecoverable,
}

fn usable(value: Context) -> bool {
    value != [0; 16] && value != [0xff; 16]
}

fn number(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn checksum(header: &[u8]) -> u32 {
    !record::crc32_update(record::crc32_update(u32::MAX, header), PAYLOAD)
}

fn decode(bytes: &[u8]) -> Result<Context, Error> {
    if bytes.len() != SUBMISSION_BYTES || &bytes[..BOOT] != MAGIC {
        return Err(Error::Request);
    }

    if     number(bytes, LENGTH) as usize != PAYLOAD.len()
        || number(bytes, CRC)             != checksum(&bytes[..CRC])
    {
        return Err(Error::Integrity);
    }

    let context = bytes[EPOCH..CRC].try_into().unwrap();

    if !usable(context) {
        return Err(Error::Context);
    }

    Ok(context)
}

struct Entry {
    context : Context,
    id      : u32,
    previous: u32,
}

fn entry(slot: &[u8], index: usize) -> Option<Entry> {
    let receipt = record::inspect(slot, Store::StatusReceipt).ok()??;
    let payload = receipt.payload;

    if let Some(anchor_fields) = payload.strip_prefix(ANCHOR) {
        if payload.len() != RECEIPT_BYTES
            || payload[ANCHOR.len() + 1..EPOCH]
                .iter()
                .chain(&payload[CRC..])
                .any(|byte| *byte != 0)
        {
            return None;
        }

        let anchor_slot =  anchor_fields[0];
        let epoch       = &payload[EPOCH..CRC];
        let context     =  epoch.try_into().ok()?;
        return (receipt.generation == FIRST
            && usize::from(anchor_slot) == index
            && usable(context))
        .then_some(Entry {
            context,
            id      : 0,
            previous: 0,
        });
    }

    if payload.len() != RECEIPT_BYTES {
        return None;
    }

    let context  = decode(&payload[..SUBMISSION_BYTES]).ok()?;
    let id       = number(payload, ID);
    let previous = number(payload, SUBMISSION_BYTES);
    (receipt.generation == id && previous < id).then_some(Entry {
        context,
        id,
        previous,
    })
}

/// A missing page might be the newest. Even first provisioning needs consent.
#[derive(Debug, PartialEq, Eq)]
pub enum History {
    RecoveryRequired,
    Ready {
        context: Context,
        last   : u32,
        replace: usize,
    },
}

/// Require a linked pair of receipts or two matching recovery anchors.
/// A single surviving receipt cannot establish the last accepted request.
pub fn history(slots: [&[u8]; 2]) -> History {
    use History::*;

    if slots[0].len() != slots[1].len() {
        return RecoveryRequired;
    }

    let (Some(first), Some(second)) = (entry(slots[0], 0), entry(slots[1], 1)) else {
        return RecoveryRequired;
    };

    if first.context != second.context || first.id.max(second.id) == u32::MAX {
        return RecoveryRequired;
    }

    let replace = if first.id == 0 && second.id == 0 {
        0
    } else if first.id > second.id && first.previous == second.id {
        1
    } else if second.id > first.id && second.previous == first.id {
        0
    } else {
        return RecoveryRequired;
    };

    Ready {
        context: first.context,
        last   : first.id.max(second.id),
        replace,
    }
}

/// Caller supplies a fresh, device/attempt-specific nonce, revokes the
/// challenge on reset or state change and holds exclusive access throughout.
/// This is operator intent on a trusted host, never authentication.
pub struct Challenge<'a> {
    slots: [&'a [u8]; 2],
    nonce: Context,
}

impl<'a> Challenge<'a> {
    pub fn new(slots: [&'a [u8]; 2], nonce: Context) -> Result<Self, Error> {
        if     !usable(nonce)
            ||  slots[0].len() != slots[1].len()
            ||  history(slots) != History::RecoveryRequired
        {
            return Err(Error::Context);
        }

        Ok(Self { slots, nonce })
    }

    /// Exact ASCII line, no terminator. Display separately from the input file.
    pub fn prompt(&self) -> [u8; RESPONSE_BYTES] {
        let mut line = [0; RESPONSE_BYTES];
        line[..CONFIRM.len()].copy_from_slice(CONFIRM);
        let hex = b"0123456789abcdef";

        for (pair, byte) in line[CONFIRM.len()..]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(self.nonce)
        {
            pair.copy_from_slice(&[hex[usize::from(byte >> 4)], hex[usize::from(byte & 15)]]);
        }

        line
    }

    /// Consume even on failure. The integration must provide a second fresh
    /// value, never derived solely from a UID, boot counter or lost history.
    pub fn confirm<'b>(
        self,
        response: &[u8],
        fresh   : Context,
        image   : &'b mut [u8],
    ) -> Result<Recovery<'b>, Error> {
        if response != self.prompt() {
            return Err(Error::Confirmation);
        }

        if !usable(fresh)
            || fresh == self.nonce
            || image.len() != self.slots[0].len()
            || self
                .slots
                .iter()
                .any(|slot| slot.windows(fresh.len()).any(|window| window == fresh))
        {
            return Err(Error::Context);
        }

        Ok(Recovery {
            plan: anchor(image, 0, fresh)?,
            fresh,
        })
    }
}

fn anchor(image: &mut [u8], index: usize, fresh: Context) -> Result<Write<'_>, Error> {
    let mut payload = [0; RECEIPT_BYTES];
    payload[..ANCHOR.len()].copy_from_slice(ANCHOR);
    payload[ANCHOR.len()] = index as u8;
    payload[EPOCH..CRC].copy_from_slice(&fresh);
    record::prepare(image, Store::StatusReceipt, FIRST, &payload).map_err(|_| Error::Request)?;
    Ok(Write {
        index,
        generation: FIRST,
        image,
    })
}

pub struct Recovery<'a> {
    plan : Write<'a>,
    fresh: Context,
}

impl Recovery<'_> {
    pub fn first(&self) -> &Write<'_> {
        &self.plan
    }

    /// Require committed readback of the first anchor before preparing its peer.
    pub fn second<'b>(self, committed: &[u8], image: &'b mut [u8]) -> Result<Write<'b>, Error> {
        self.plan
            .verify_after_marker(committed)
            .map_err(|_| Error::Readback)?;

        if image.len() != committed.len() {
            return Err(Error::Request);
        }

        anchor(image, 1, self.fresh)
    }
}

/// SUBMIT.BIN v2, LE fields. Bind the header and request together so
/// partially refreshed host writes cannot simply replace the context.
pub fn prepare_receipt(
    request          : &[u8],
    submission       : &[u8],
    boot             : u32,
    active_generation: u32,
    slots            : [&[u8]; 2],
    prepared         : &mut [u8],
) -> Result<usize, Error> {
    if request != PAYLOAD || prepared.len() != slots[0].len() || prepared.len() != slots[1].len() {
        return Err(Error::Request);
    }

    let incoming = decode(submission)?;
    let History::Ready {
        context,
        last,
        replace,
    } = history(slots)
    else {
        return Err(Error::Unrecoverable);
    };

    if     incoming                   != context
        || number(submission, BOOT)   != boot
        || number(submission, CONFIG) != active_generation
    {
        return Err(Error::Context);
    }

    let id = number(submission, ID);

    if id <= last {
        return Err(Error::Replay);
    }

    let mut payload = [0; RECEIPT_BYTES];
    payload[..SUBMISSION_BYTES].copy_from_slice(submission);
    payload[SUBMISSION_BYTES..].copy_from_slice(&last.to_le_bytes());
    record::prepare(prepared, Store::StatusReceipt, id, &payload).map_err(|_| Error::Request)?;
    Ok(replace)
}

/// Call on a newly submitted, durably staged snapshot only. Borrow the FAT
/// while reading both files. Retain the image for independent readback before
/// and after the marker. A prepared receipt alone never acknowledges a request.
pub fn stage_status<'a>(
    volume           : &crate::diagnostic_fat::Volume<'_>,
    boot             : u32,
    active_generation: u32,
    slots            : [&[u8]; 2],
    image            : &'a mut [u8],
) -> Result<crate::persistence::Write<'a>, Error> {
    let mut request          = [0; PAYLOAD.len()];
    let mut submission       = [0; SUBMISSION_BYTES];
    let     request_bytes    = volume
                                   .staged_file(b"COMMAND INI", &mut request)
                                   .map_err(Error::Staging)?;
    let     submission_bytes = volume
                                   .staged_file(b"SUBMIT  BIN", &mut submission)
                                   .map_err(Error::Staging)?;
    let     index            = prepare_receipt(
                                   &request[..request_bytes],
                                   &submission[..submission_bytes],
                                   boot,
                                   active_generation,
                                   slots,
                                   image,
                               )?;
    Ok(crate::persistence::Write {
        index,
        generation: number(&submission, ID),
        image,
    })
}
