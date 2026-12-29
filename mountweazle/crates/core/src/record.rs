// SPDX-License-Identifier: MIT
//! Synthetic erase-slot format for M1. The driver must program the final
//! halfword only after the body has completed and passed readback. Callers
//! validate recovered payloads against the full domain schema before use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Store {
    Settings,
    Events,
    DiagnosticStaging,
    StatusReceipt,
}

impl Store {
    fn magic(self) -> [u8; 4] {
        match self {
            Self::Settings          => *b"MWCF",
            Self::Events            => *b"MWEV",
            Self::DiagnosticStaging => *b"MWDS",
            Self::StatusReceipt     => *b"MWRC",
        }
    }
}

    const HEADER      : usize =   12;
    const TRAILER     : usize =    6;
pub const PAGE_BYTES  : usize = 2048;
pub const MARKER_BYTES: usize =    2;
pub const MAX_PAYLOAD : usize = PAGE_BYTES - HEADER - TRAILER;
    const VERSION     : u16   = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Size,
    Generation,
    UnsupportedVersion,
    Conflict,
}

/// CRC-32/ISO-HDLC, check value 0xcbf43926 for ASCII 123456789.
pub fn checksum(bytes: &[u8]) -> u32 {
    #[cfg(all(feature = "at32f403a", target_os = "none"))]
    if let Some(value) = accelerated_checksum(bytes) {
        return value;
    }

    software_checksum(bytes)
}

/// Independent reference for paired timing and software-only builds.
pub fn software_checksum(bytes: &[u8]) -> u32 {
    !crc32_update(u32::MAX, bytes)
}

/// Report unavailability explicitly so timing trials never label fallback as hardware.
#[cfg(all(feature = "at32f403a", target_os = "none"))]
pub fn accelerated_checksum(bytes: &[u8]) -> Option<u32> {
    at32_crc::compute(bytes).map(|state| !state)
}

/// Keep incremental records independent of the peripheral. Crash capture
/// can interrupt the foreground owner while a checksum is in progress.
#[cfg(all(feature = "at32f403a", target_os = "none"))]
pub(crate) fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &byte in bytes {
        crc ^= u32::from(byte);

        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & (crc & 1).wrapping_neg());
        }
    }

    crc
}

#[cfg(not(all(feature = "at32f403a", target_os = "none")))]
// Four reflected bits per lookup. The 64-byte table is built at compile time.
const NIBBLES: [u32; 16] = {
    let mut table = [0; 16];
    let mut index = 0;

    while index < table.len() {
        let mut crc = index as u32;
        let mut bit = 0;

        while bit < 4 {
            crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
            bit += 1;
        }

        table[index] = crc;
        index += 1;
    }

    table
};

#[cfg(not(all(feature = "at32f403a", target_os = "none")))]
pub(crate) fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &byte in bytes {
        crc ^= u32::from(byte);
        crc = (crc >> 4) ^ NIBBLES[(crc & 15) as usize];
        crc = (crc >> 4) ^ NIBBLES[(crc & 15) as usize];
    }

    crc
}

fn body_size(slot_size: usize) -> Result<usize, Error> {
    if !(HEADER + TRAILER..=PAGE_BYTES).contains(&slot_size) || !slot_size.is_multiple_of(2) {
        return Err(Error::Size);
    }

    Ok(slot_size - TRAILER)
}

/// Encode a prepared record in RAM and leave the final marker erased. Slot
/// length is the integration layer's fixed slot size, at most one erase page.
pub fn prepare(
    slot      : &mut [u8],
    store     : Store,
    generation: u32,
    payload   : &[u8],
) -> Result<(), Error> {
    prepare_with(slot, store, generation, payload.len(), |dst| {
        dst.copy_from_slice(payload)
    })
}

pub(crate) fn prepare_with(
    slot      : &mut [u8],
    store     : Store,
    generation: u32,
    len       : usize,
    fill      : impl FnOnce(&mut [u8]),
) -> Result<(), Error> {
    let end = body_size(slot.len())?;

    if len        >  end - HEADER {
        return Err(Error::Size);
    }

    if generation == 0 {
        return Err(Error::Generation);
    }

    slot.fill(0xff);
    slot[..4]  .copy_from_slice(&store.magic());
    slot[4..6] .copy_from_slice(&VERSION.to_le_bytes());
    slot[6..8] .copy_from_slice(&(len as u16).to_le_bytes());
    slot[8..12].copy_from_slice(&generation.to_le_bytes());
    fill(&mut slot[HEADER..HEADER + len]);
    let crc = checksum(&slot[..end]);
    slot[end..end + 4].copy_from_slice(&crc.to_le_bytes());
    Ok(())
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Committed<'a> {
    pub generation: u32,
    pub payload   : &'a [u8],
}

/// An erased, torn, wrong-store or corrupt record cannot activate. A fully
/// checksummed but unknown schema explicitly requires compatible recovery.
pub fn inspect(slot: &[u8], store: Store) -> Result<Option<Committed<'_>>, Error> {
    let checksum_offset = body_size(slot.len())?;

    if slot[checksum_offset + 4..] != [0; 2]
        || slot[..4] != store.magic()
        || slot[checksum_offset..checksum_offset + 4]
            != checksum(&slot[..checksum_offset]).to_le_bytes()
    {
        return Ok(None);
    }

    if slot[4..6] != VERSION.to_le_bytes() {
        return Err(Error::UnsupportedVersion);
    }

    let payload_bytes = usize::from(u16::from_le_bytes([slot[6], slot[7]]));
    let generation    = u32::from_le_bytes([slot[8], slot[9], slot[10], slot[11]]);

    if payload_bytes > checksum_offset - HEADER || generation == 0 {
        return Ok(None);
    }

    Ok(Some(Committed {
        generation,
        payload: &slot[HEADER..HEADER + payload_bytes],
    }))
}

/// Caller supplies two independent, identically sized erase domains. Duplicate
/// generation with different contents is ambiguous and requires recovery.
pub fn latest_settings<'a>(
    first_slot : &'a [u8],
    second_slot: &'a [u8],
) -> Result<Option<Committed<'a>>, Error> {
    if first_slot.len() != second_slot.len() {
        return Err(Error::Size);
    }

    match (
        inspect(first_slot, Store::Settings)?,
        inspect(second_slot, Store::Settings)?,
    ) {
        (Some(left), Some(right)) => match left.generation.cmp(&right.generation) {
            core::cmp::Ordering::Equal if left.payload != right.payload => Err(Error::Conflict),
            core::cmp::Ordering::Less                                   => Ok(Some(right)),
            _                                                           => Ok(Some(left)),
        },

        (one, None) | (None, one) => Ok(one),
    }
}
