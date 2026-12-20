// SPDX-License-Identifier: MIT
//! Read-only STATUS command experiment for the M1 live-file feasibility gate.
//! The adapter calls this only after a new explicit submission is durably
//! staged. Mount, directory reads and recovery do not submit work.
use crate::record::{self, Store};

const PAYLOAD: &[u8] = b"[command]\noperation=status\n";
const LEN: usize = 24;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Request,
    Context,
    Replay,
    Integrity,
    Conflict,
    Staging(crate::diagnostic_fat::Error),
    Unrecoverable,
}

/// Synthetic SUBMIT.BIN v1: magic, current boot ID, monotonic request ID,
/// expected active config generation, request length and request CRC32 (LE).
/// CRC detects accidental corruption. No operation can access a drive.
pub fn prepare_receipt(
    request: &[u8],
    submission: &[u8],
    boot: u32,
    active_generation: u32,
    slots: [&[u8]; 2],
    prepared: &mut [u8],
) -> Result<usize, Error> {
    if request != PAYLOAD
        || submission.len() != LEN
        || &submission[..4] != b"MWSU"
        || prepared.len() != slots[0].len()
        || prepared.len() != slots[1].len()
    {
        return Err(Error::Request);
    }
    let number = |at| u32::from_le_bytes(submission[at..at + 4].try_into().unwrap());
    if number(4) != boot || number(12) != active_generation {
        return Err(Error::Context);
    }
    if number(16) as usize != request.len() || number(20) != record::checksum(request) {
        return Err(Error::Integrity);
    }
    let id = number(8);
    let mut last = None;
    let mut target = 0;
    for (i, slot) in slots.into_iter().enumerate() {
        if let Some(r) =
            record::inspect(slot, Store::StatusReceipt).map_err(|_| Error::Unrecoverable)?
        {
            if r.payload.len() != LEN
                || &r.payload[..4] != b"MWSU"
                || r.payload[16..] != submission[16..]
                || r.payload[8..12] != r.generation.to_le_bytes()
            {
                return Err(Error::Unrecoverable);
            }
            if let Some(previous) = last
                && previous == r.generation
                && slots[0] != slots[1]
            {
                return Err(Error::Conflict);
            }
            if last.is_none_or(|n| r.generation >= n) {
                last = Some(r.generation);
                target = 1 - i;
            }
        } else if slot.iter().any(|&b| b != 0xff) {
            // A damaged newer receipt can hide an already accepted ID.
            // An older valid peer alone cannot authorize another submission.
            return Err(Error::Unrecoverable);
        }
    }
    if id <= last.unwrap_or(0) {
        return Err(Error::Replay);
    }
    record::prepare(prepared, Store::StatusReceipt, id, submission).map_err(|_| Error::Request)?;
    Ok(target)
}

/// Call on a newly submitted, durably staged snapshot only. Borrow the FAT
/// while reading both files. Retain the image for independent readback before
/// and after the marker. A prepared receipt alone never acknowledges a request.
pub fn stage_status<'a>(
    volume: &crate::diagnostic_fat::Volume<'_>,
    boot: u32,
    active_generation: u32,
    slots: [&[u8]; 2],
    image: &'a mut [u8],
) -> Result<crate::persistence::Write<'a>, Error> {
    let mut request = [0; PAYLOAD.len()];
    let mut submission = [0; LEN];
    let n = volume
        .staged_file(b"COMMAND INI", &mut request)
        .map_err(Error::Staging)?;
    let m = volume
        .staged_file(b"SUBMIT  BIN", &mut submission)
        .map_err(Error::Staging)?;
    let index = prepare_receipt(
        &request[..n],
        &submission[..m],
        boot,
        active_generation,
        slots,
        image,
    )?;
    Ok(crate::persistence::Write {
        index,
        generation: u32::from_le_bytes(submission[8..12].try_into().unwrap()),
        image,
    })
}
