// SPDX-License-Identifier: MIT
//! One first-fault mailbox, outside the initialized SRAM ranges in the M1
//! experiment. Only the serialized startup owner may recover and retire it.
use crate::record::{self, Store};
use core::sync::atomic::{AtomicU8, AtomicU32, Ordering};

pub        const REPORT_BYTES : usize   = 192;
           const TAG          : [u8; 4] = *b"MWC1";
           const READY        : u32     =  u32::from_le_bytes(TAG);
           const WRITING      : u32     = 1;
           const EMPTY        : u32     = 0;
pub(crate) const PAYLOAD_BYTES: usize   = TAG.len() + REPORT_BYTES;

const _: () = assert!(!PAYLOAD_BYTES.is_multiple_of(crate::events::EVENT_BYTES));

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Incomplete,
    Corrupt,
    InvalidText,
    Incompatible,
}

/// No references, enum discriminants or booleans in uninitialized storage.
/// Every bit pattern must be safe to examine after a reset.
#[repr(C)]
pub struct Retained {
    marker  : AtomicU32,
    bytes   : [AtomicU8; REPORT_BYTES],
    checksum: AtomicU32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Report<'a>(&'a [u8; REPORT_BYTES]);

impl Report<'_> {
    pub fn text(&self) -> &[u8] {
        let end = self
                      .0
                      .iter()
                      .position(|&byte| byte == 0)
                      .unwrap_or(REPORT_BYTES);
        &self.0[..end]
    }

    pub(crate) fn matches(&self, payload: &[u8]) -> bool {
        payload.strip_prefix(&TAG) == Some(self.0.as_slice())
    }

    pub(crate) fn prepare(&self, image: &mut [u8], generation: u32) -> Result<(), record::Error> {
        record::prepare_with(image, Store::Events, generation, PAYLOAD_BYTES, |payload| {
            payload[..TAG.len()].copy_from_slice(&TAG);
            payload[TAG.len()..].copy_from_slice(self.0);
        })
    }
}

fn validate(bytes: &[u8]) -> Result<&[u8], Error> {
    let length =  bytes
                      .iter()
                      .position(|&byte| byte == 0)
                      .unwrap_or(bytes.len());
    let text   = &bytes[..length];

    if !(text.starts_with(b"CRITICAL Rust assert ") || text.starts_with(b"CRITICAL Rust panic "))
        || !text.ends_with(b"\r\n")
        || bytes[length..].iter().any(|&byte| byte != 0)
        || text
            .iter()
            .any(|&byte| !matches!(byte, b' '..=b'~' | b'\r' | b'\n'))
        || text.iter().filter(|&&byte| byte == b'\n').count() != 2
        || text.iter().filter(|&&byte| byte == b'\r').count() != 2
        || text.windows(2).filter(|pair| *pair == b"\r\n").count() != 2
    {
        return Err(Error::InvalidText);
    }

    Ok(text)
}

/// Dispatch by payload shape after the ordinary journal envelope check.
/// A crash occupies one complete critical batch, never a partial V1 row.
pub fn archived(page: &[u8]) -> Result<Option<&[u8]>, Error> {
    let Some(record) = record::inspect(page, Store::Events).map_err(|_| Error::Incompatible)?
    else {
        return Ok(None);
    };
    decode(record.payload)
}

pub(crate) fn decode(payload: &[u8]) -> Result<Option<&[u8]>, Error> {
    if !payload.is_empty() && payload.len().is_multiple_of(crate::events::EVENT_BYTES) {
        return Ok(None);
    }

    if payload.len() != PAYLOAD_BYTES {
        return Err(Error::Incompatible);
    }

    validate(payload.strip_prefix(&TAG).ok_or(Error::Incompatible)?).map(Some)
}

impl Retained {
    pub const fn empty() -> Self {
        Self {
            marker  : AtomicU32::new(EMPTY),
            bytes   : [const { AtomicU8::new(0) }; REPORT_BYTES],
            checksum: AtomicU32::new(0),
        }
    }

    /// Panic context. Copy a bounded, already sanitized log. Never spin on
    /// another writer or replace unarchived evidence.
    pub fn capture(&self, message: &[u8]) -> bool {
        if message.is_empty()
            || message.len() > REPORT_BYTES
            || self
                .marker
                .compare_exchange(EMPTY, WRITING, Ordering::AcqRel, Ordering::Relaxed)
                .is_err()
        {
            return false;
        }

        let mut crc    = record::crc32_update(u32::MAX, &TAG);
        let mut source = message.iter().copied();

        for slot in &self.bytes {
            let byte = source.next().unwrap_or(0);
            slot.store(byte, Ordering::Relaxed);
            crc = record::crc32_update(crc, &[byte]);
        }

        self.checksum.store(!crc, Ordering::Relaxed);
        self.marker.store(READY, Ordering::Release);
        true
    }

    /// Serialized startup only. Borrow the caller's unmounted snapshot
    /// workspace so the full report is never returned by value. Only the
    /// validated view is publishable. Clear scratch on empty or failure.
    pub fn recover<'a>(
        &self,
        bytes: &'a mut [u8; REPORT_BYTES],
    ) -> Result<Option<Report<'a>>, Error> {
        bytes.fill(0);

        match self.marker.load(Ordering::Acquire) {
            EMPTY   => return Ok(None),
            READY   => {}
            WRITING => return Err(Error::Incomplete),
            _       => return Err(Error::Incompatible),
        }

        for (dest, source) in bytes.iter_mut().zip(&self.bytes) {
            *dest = source.load(Ordering::Relaxed);
        }

        let crc = record::crc32_update(u32::MAX, &TAG);

        if self.checksum.load(Ordering::Relaxed) != !record::crc32_update(crc, bytes) {
            bytes.fill(0);
            return Err(Error::Corrupt);
        }

        if let Err(error) = validate(bytes) {
            bytes.fill(0);
            return Err(error);
        }

        Ok(Some(Report(bytes)))
    }

    /// Only for an independently established cold start or discarded corrupt
    /// record while all writers are quiescent. Never infer reset cause here.
    pub fn initialize_cold(&self) {
        // The following capture replaces every byte before publishing.
        self.marker.store(EMPTY, Ordering::Release);
    }

    pub(crate) fn retire(&self) {
        self.marker.store(EMPTY, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEXT: &[u8] = b"CRITICAL Rust panic boot=7 last_uptime_s=42\r\nprobe.rs:1:2\r\n";

    #[test]
    fn torn_or_corrupt_records_are_never_published() {
        let     slot    = Retained::empty();
        let mut scratch = [0; REPORT_BYTES];
        assert!(!slot.capture(&[]));
        assert!(!slot.capture(&[0; REPORT_BYTES + 1]));
        assert!(slot.capture(TEXT));
        assert!(!slot.capture(TEXT));
        assert_eq!(slot.recover(&mut scratch).unwrap().unwrap().text(), TEXT);

        for byte in &slot.bytes {
            byte.fetch_xor(1, Ordering::Relaxed);
            assert_eq!(slot.recover(&mut scratch), Err(Error::Corrupt));
            assert_eq!(scratch,                    [0; REPORT_BYTES]);
            byte.fetch_xor(1, Ordering::Relaxed);
        }

        slot.marker.store(WRITING, Ordering::Relaxed);
        assert_eq!(slot.recover(&mut scratch), Err(Error::Incomplete));
        slot.marker.store(u32::MAX, Ordering::Relaxed);
        assert_eq!(slot.recover(&mut scratch), Err(Error::Incompatible));
        slot.initialize_cold();
        assert_eq!(slot.recover(&mut scratch), Ok(None));
        assert!(slot.capture(b"bogus"));
        assert_eq!(slot.recover(&mut scratch), Err(Error::InvalidText));
    }
}
