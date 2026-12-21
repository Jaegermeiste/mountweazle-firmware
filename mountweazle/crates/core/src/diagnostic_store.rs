// SPDX-License-Identifier: MIT
//! Layout-independent durable backing experiment for the bounded diagnostic
//! overlay. One owner serializes preparation and commit to the inactive bank.
//! Never submit, activate settings, or replay commands during restoration.
use crate::{
    diagnostic_fat::{STAGED_SECTORS, Volume},
    record::{self, Store},
};
pub type Page = [u8; record::PAGE_BYTES];
const MARKER: usize = record::PAGE_BYTES - record::MARKER_BYTES;
pub type Bank = [Page; 3];
const PREFIX: usize = 8; // two CRC32 values in the final, marked page
const TAIL: usize = (STAGED_SECTORS - 8) * 512;
const _: () = assert!(PREFIX + TAIL <= record::MAX_PAYLOAD);

fn generation(bank: &Bank) -> Result<Option<u32>, record::Error> {
    let Some(seal) = record::inspect(&bank[2], Store::DiagnosticStaging)? else {
        return Ok(None);
    };
    if seal.payload.len() != PREFIX + TAIL {
        return Ok(None);
    }
    for (i, page) in bank[..2].iter().enumerate() {
        if seal.payload[4 * i..4 * i + 4] != record::checksum(page).to_le_bytes() {
            return Ok(None);
        }
    }
    Ok(Some(seal.generation))
}

pub fn newest(banks: [&Bank; 2]) -> Result<Option<(usize, u32)>, record::Error> {
    Ok(match (generation(banks[0])?, generation(banks[1])?) {
        (Some(first_generation), Some(second_generation))
            if first_generation == second_generation && banks[0] != banks[1] =>
        {
            return Err(record::Error::Conflict);
        }
        (Some(first_generation), Some(second_generation))
            if second_generation > first_generation =>
        {
            Some((1, second_generation))
        }
        (Some(first_generation), _) => Some((0, first_generation)),
        (_, Some(second_generation)) => Some((1, second_generation)),
        _ => None,
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Record(record::Error),
    Stale,
    Unrecoverable,
    IncompatibleDirectory,
    Exhausted,
    Readback,
}
/// Produce a full inactive-bank image with an erased marker. No commit to a
/// physical address is implied. Do not allocate the 6 KiB output on a target stack.
pub fn prepare(
    volume: &Volume<'_>,
    banks: [&Bank; 2],
    expected: Option<u32>,
    image: &mut Bank,
) -> Result<(usize, u32), Error> {
    let current = newest(banks).map_err(Error::Record)?;
    if current.map(|(_, generation)| generation) != expected {
        return Err(Error::Stale);
    }
    if current.is_none()
        && banks
            .iter()
            .any(|bank| bank.iter().flatten().any(|&byte| byte != 0xff))
    {
        return Err(Error::Unrecoverable);
    }
    let next = expected
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(Error::Exhausted)?;
    for (sector_index, sector) in image[..2]
        .iter_mut()
        .flat_map(|page| page.as_chunks_mut::<512>().0)
        .enumerate()
    {
        volume.export_stage(sector_index, sector);
    }
    let (data, seal) = image.split_at_mut(2);
    record::prepare_with(
        &mut seal[0],
        Store::DiagnosticStaging,
        next,
        PREFIX + TAIL,
        |payload| {
            for (i, page) in data.iter().enumerate() {
                payload[4 * i..4 * i + 4].copy_from_slice(&record::checksum(page).to_le_bytes());
            }
            for (i, slot) in payload[PREFIX..]
                .as_chunks_mut::<512>()
                .0
                .iter_mut()
                .enumerate()
            {
                volume.export_stage(i + 8, slot);
            }
        },
    )
    .map_err(Error::Record)?;
    Ok((current.map_or(0, |(i, _)| 1 - i), next))
}
/// Require complete independent readback of all three pages before permitting
/// marker programming; repeat after the marker before acknowledging durability.
pub fn verify(image: &Bank, readback: &Bank, committed: bool) -> Result<(), Error> {
    if image[..2] != readback[..2]
        || image[2][..MARKER] != readback[2][..MARKER]
        || image[2][MARKER..] != [0xff; 2]
        || readback[2][MARKER..] != [if committed { 0 } else { 0xff }; 2]
    {
        return Err(Error::Readback);
    }
    Ok(())
}
pub fn restore(volume: &mut Volume<'_>, banks: [&Bank; 2]) -> Result<Option<u32>, Error> {
    let Some((bank_index, generation)) = newest(banks).map_err(Error::Record)? else {
        return if banks
            .iter()
            .all(|bank| bank.iter().flatten().all(|&byte| byte == 0xff))
        {
            Ok(None)
        } else {
            Err(Error::Unrecoverable)
        };
    };
    let bank = banks[bank_index];
    let seal = record::inspect(&bank[2], Store::DiagnosticStaging)
        .map_err(Error::Record)?
        .ok_or(Error::Unrecoverable)?;
    let root = &bank[0].as_chunks::<512>().0[1];
    if !crate::diagnostic_fat::compatible_saved_root(root) {
        return Err(Error::IncompatibleDirectory);
    }
    let sectors = bank[..2]
        .iter()
        .flat_map(|page| page.as_chunks::<512>().0)
        .chain(seal.payload[PREFIX..].as_chunks::<512>().0);
    for (sector_index, sector) in sectors.enumerate() {
        volume.import_stage(sector_index, sector);
    }
    Ok(Some(generation))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Mount {
    Empty,
    Restored(u32),
    /// The seal is valid but the frozen directory is not. Use that generation
    /// as the expected predecessor of a replacement; never replay staged work.
    RebuiltDirectory(u32),
    /// No valid baseline survives. Reinitialize only the two staging banks
    /// before a future save. Active config and fault journals are separate.
    RebuiltAfterLoss,
}
/// Cold attach boundary. Do not run during an in-progress multi-sector save.
/// A future schema or conflicting committed generation requires review.
pub fn recover_mount(volume: &mut Volume<'_>, banks: [&Bank; 2]) -> Result<Mount, Error> {
    match restore(volume, banks) {
        Ok(Some(generation)) if volume.validate_directory().is_ok() => {
            Ok(Mount::Restored(generation))
        }
        Ok(Some(generation)) => {
            volume.regenerate();
            Ok(Mount::RebuiltDirectory(generation))
        }
        Ok(None) => {
            volume.regenerate();
            Ok(Mount::Empty)
        }
        Err(Error::Unrecoverable) => {
            volume.regenerate();
            Ok(Mount::RebuiltAfterLoss)
        }
        Err(error) => Err(error),
    }
}

/// Share the asynchronous body/marker protocol with settings and receipts.
/// Both data pages and the seal are covered by each independent readback.
pub fn replacement<'a>(
    volume: &Volume<'_>,
    banks: [&Bank; 2],
    expected: Option<u32>,
    image: &'a mut Bank,
) -> Result<crate::persistence::Write<'a>, Error> {
    let (index, generation) = prepare(volume, banks, expected, image)?;
    Ok(crate::persistence::Write {
        index,
        generation,
        image: image.as_flattened(),
    })
}
