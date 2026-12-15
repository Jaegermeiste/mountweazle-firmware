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
        }
    }
    if last.is_none() && slots.iter().any(|p| p.iter().any(|&b| b != 0xff)) {
        return Err(Error::Unrecoverable);
    }
    if id <= last.unwrap_or(0) {
        return Err(Error::Replay);
    }
    record::prepare(prepared, Store::StatusReceipt, id, submission).map_err(|_| Error::Request)?;
    Ok(target)
}
