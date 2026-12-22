// SPDX-License-Identifier: MIT
//! Layout-independent durable backing experiment for the bounded diagnostic
//! overlay. One owner serializes preparation and commit to the inactive bank.
//! Never submit, activate settings, or replay commands during restoration.
use crate::{
    SECTOR_BYTES,
    diagnostic_fat::{SAVED_ROOT, STAGED_SECTORS, Volume},
    record::{self, Store},
};

pub type  Page                    = [u8; record::PAGE_BYTES];
    const MARKER          : usize = record::PAGE_BYTES - record::MARKER_BYTES;
// Checkpoint v1: two complete pages, then their CRCs and the remaining
// sectors in one sealed record. Changing these boundaries requires migration.
    const DATA_PAGES      : usize = 2;
    const SEAL_PAGE       : usize = DATA_PAGES;

pub type  Bank                    = [Page; DATA_PAGES + 1];

    const SECTORS_PER_PAGE: usize = record::PAGE_BYTES / SECTOR_BYTES;
    const DATA_SECTORS    : usize = DATA_PAGES * SECTORS_PER_PAGE;
    const CRC_BYTES       : usize = size_of::<u32>();
    const PREFIX          : usize = DATA_PAGES * CRC_BYTES;
    const TAIL            : usize = (STAGED_SECTORS - DATA_SECTORS) * SECTOR_BYTES;

const _: () = {
    assert!(record::PAGE_BYTES.is_multiple_of(SECTOR_BYTES));
    assert!(DATA_SECTORS == 8 && SECTOR_BYTES == 512);
    assert!(SAVED_ROOT < SECTORS_PER_PAGE);
    assert!(PREFIX + TAIL <= record::MAX_PAYLOAD);
};

fn generation(bank: &Bank) -> Result<Option<u32>, record::Error> {
    let Some(seal) = record::inspect(&bank[SEAL_PAGE], Store::DiagnosticStaging)? else {
        return Ok(None);
    };

    if seal.payload.len() != PREFIX + TAIL {
        return Ok(None);
    }

    for (page_index, page) in bank[..DATA_PAGES].iter().enumerate() {
        if seal.payload[page_index * CRC_BYTES..(page_index + 1) * CRC_BYTES]
            != record::checksum(page).to_le_bytes()
        {
            return Ok(None);
        }
    }

    Ok(Some(seal.generation))
}

/// Return the bank index and generation. Equal generations are safe only
/// when both committed banks contain exactly the same bytes.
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

        (Some(first_generation), _)  => Some((0, first_generation)),
        (_, Some(second_generation)) => Some((1, second_generation)),
        _                            => None,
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
    volume  : &Volume<'_>,
    banks   : [&Bank; 2],
    expected: Option<u32>,
    image   : &mut Bank,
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

    let next_generation = expected
                              .unwrap_or(0)
                              .checked_add(1)
                              .ok_or(Error::Exhausted)?;

    for (sector_index, sector) in image[..DATA_PAGES]
        .iter_mut()
        .flat_map(|page| page.as_chunks_mut::<SECTOR_BYTES>().0)
        .enumerate()
    {
        volume.export_stage(sector_index, sector);
    }

    let (data, seal) = image.split_at_mut(DATA_PAGES);
    record::prepare_with(
        &mut seal[0],
        Store::DiagnosticStaging,
        next_generation,
        PREFIX + TAIL,
        |payload| {
            for (page_index, page) in data.iter().enumerate() {
                payload[page_index * CRC_BYTES..(page_index + 1) * CRC_BYTES]
                    .copy_from_slice(&record::checksum(page).to_le_bytes());
            }

            for (tail_index, slot) in payload[PREFIX..]
                .as_chunks_mut::<SECTOR_BYTES>()
                .0
                .iter_mut()
                .enumerate()
            {
                volume.export_stage(DATA_SECTORS + tail_index, slot);
            }
        },
    )
    .map_err(Error::Record)?;
    Ok((
        current.map_or(0, |(active_bank, _)| 1 - active_bank),
        next_generation,
    ))
}

/// Require complete independent readback of all three pages before permitting
/// marker programming; repeat after the marker before acknowledging durability.
pub fn verify(image: &Bank, readback: &Bank, committed: bool) -> Result<(), Error> {
    if     image[..DATA_PAGES]           != readback[..DATA_PAGES]
        || image[SEAL_PAGE][..MARKER]    != readback[SEAL_PAGE][..MARKER]
        || image[SEAL_PAGE][MARKER..]    != [0xff; record::MARKER_BYTES]
        || readback[SEAL_PAGE][MARKER..] != [if committed { 0 } else { 0xff }; record::MARKER_BYTES]
    {
        return Err(Error::Readback);
    }

    Ok(())
}

/// Restore staged sectors into a freshly generated volume. Check the saved
/// directory layout before importing any sector.
pub fn restore(volume: &mut Volume<'_>, banks: [&Bank; 2]) -> Result<Option<u32>, Error> {
    let Some((bank_index, generation)) =  newest(banks).map_err(Error::Record)? else {
        return if banks
            .iter()
            .all(|bank| bank.iter().flatten().all(|&byte| byte == 0xff))
        {
            Ok(None)
        } else {
            Err(Error::Unrecoverable)
        };
    };
    let bank                           =  banks[bank_index];
    let seal                           =
        record::inspect(&bank[SEAL_PAGE], Store::DiagnosticStaging)
        .map_err(Error::Record)?
        .ok_or(Error::Unrecoverable)?;
    let root                           = &bank[0].as_chunks::<SECTOR_BYTES>().0[SAVED_ROOT];

    if !crate::diagnostic_fat::compatible_saved_root(root) {
        return Err(Error::IncompatibleDirectory);
    }

    let sectors = bank[..DATA_PAGES]
                      .iter()
                      .flat_map(|page| page.as_chunks::<SECTOR_BYTES>().0)
                      .chain(seal.payload[PREFIX..].as_chunks::<SECTOR_BYTES>().0);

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
    volume  : &Volume<'_>,
    banks   : [&Bank; 2],
    expected: Option<u32>,
    image   : &'a mut Bank,
) -> Result<crate::persistence::Write<'a>, Error> {
    let (index, generation) = prepare(volume, banks, expected, image)?;
    Ok(crate::persistence::Write {
        index,
        generation,
        image: image.as_flattened(),
    })
}
