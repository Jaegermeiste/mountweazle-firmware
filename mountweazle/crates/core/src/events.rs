// SPDX-License-Identifier: MIT
//! Version-one event dictionary and bounded ingress for deferred persistence.
#[derive(Debug, Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
#[repr(u8)]
pub enum Severity {
    Trace,
    Debug,
    Info,
    Warning,
    Error,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subsystem {
    Usb,
    Journal,
}

/// Stable IDs. Never reuse an ID for another event in a stored dictionary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum Kind {
    UsbConfigured = 1,
    BotReset = 2,
    UsbControllerFault = 3,
    JournalUnavailable = 0x101,
}

impl Kind {
    pub const fn subsystem(self) -> Subsystem {
        match self {
            Self::UsbConfigured | Self::BotReset | Self::UsbControllerFault => Subsystem::Usb,
            Self::JournalUnavailable => Subsystem::Journal,
        }
    }
    pub const fn severity(self) -> Severity {
        match self {
            Self::UsbConfigured => Severity::Info,
            Self::BotReset => Severity::Warning,
            Self::UsbControllerFault | Self::JournalUnavailable => Severity::Critical,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: Kind,
    pub boot_id: u32,
    pub sequence: u32,
    pub uptime_us: u64,
}

/// Use one filter per destination (runtime or persistent). A failed journal
/// reports its own failure only to runtime diagnostics to avoid recursion.
pub struct Filter {
    pub default: Severity,
    pub usb: Option<Severity>,
    pub journal: Option<Severity>,
}

impl Filter {
    pub fn accepts(&self, kind: Kind, persistent: bool) -> bool {
        if persistent {
            match kind {
                Kind::UsbConfigured | Kind::UsbControllerFault => return true,
                Kind::JournalUnavailable => return false,
                Kind::BotReset => {}
            }
        }
        let override_level = match kind.subsystem() {
            Subsystem::Usb => self.usb,
            Subsystem::Journal => self.journal,
        };
        kind.severity() >= override_level.unwrap_or(self.default)
    }
}

/// Cooperative single-owner queue. The final free slot is reserved for a
/// critical fault. A full queue preserves pending evidence and counts loss.
/// Callers may peek, commit a batch, then pop only confirmed records.
pub struct Queue<const QUEUE_DEPTH: usize> {
    slots: [Option<Event>; QUEUE_DEPTH],
    head: usize,
    count: usize,
    pub dropped: u32,
}
impl<const QUEUE_DEPTH: usize> Default for Queue<QUEUE_DEPTH> {
    fn default() -> Self {
        Self {
            slots: [None; QUEUE_DEPTH],
            head: 0,
            count: 0,
            dropped: 0,
        }
    }
}
impl<const QUEUE_DEPTH: usize> Queue<QUEUE_DEPTH> {
    pub fn push(&mut self, event: Event) -> bool {
        if self.count == QUEUE_DEPTH
            || (event.kind.severity() < Severity::Critical && self.count == QUEUE_DEPTH - 1)
        {
            self.dropped = self.dropped.saturating_add(1);
            return false;
        }
        self.slots[(self.head + self.count) % QUEUE_DEPTH] = Some(event);
        self.count += 1;
        true
    }
    pub fn peek(&self, offset: usize) -> Option<Event> {
        if offset >= self.count {
            return None;
        }
        self.slots[(self.head + offset) % QUEUE_DEPTH]
    }
    pub fn pop(&mut self) -> Option<Event> {
        let event = self.peek(0)?;
        self.slots[self.head] = None;
        self.head = (self.head + 1) % QUEUE_DEPTH;
        self.count -= 1;
        Some(event)
    }
}

pub const EVENT_BYTES: usize = 18;

/// Wire-v1 batch payload. The slot envelope checks length and content via CRC;
/// each event is 18 little-endian bytes (ID, boot ID, sequence, uptime).
/// This is a snapshot. Keep the peeked prefix in the queue until the driver
/// confirms durable commit. Return the number of complete records encoded.
pub fn encode_batch<const QUEUE_DEPTH: usize>(queue: &Queue<QUEUE_DEPTH>, out: &mut [u8]) -> usize {
    let mut count = 0;
    for (offset, bytes) in out.as_chunks_mut::<EVENT_BYTES>().0.iter_mut().enumerate() {
        let Some(event) = queue.peek(offset) else {
            break;
        };
        bytes[..2].copy_from_slice(&(event.kind as u16).to_le_bytes());
        bytes[2..6].copy_from_slice(&event.boot_id.to_le_bytes());
        bytes[6..10].copy_from_slice(&event.sequence.to_le_bytes());
        bytes[10..EVENT_BYTES].copy_from_slice(&event.uptime_us.to_le_bytes());
        count += 1;
    }
    count
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportError {
    InvalidRecord,
    InvalidBatch,
    UnknownEvent,
    Capacity,
}

/// Export the newest complete rows of ONE committed page. Header carries
/// generation and omitted prefix length. Hex is fixed width, most significant
/// digit first. Never expose a partial row or silently skip an unknown ID.
pub fn page_report<'a>(page: &[u8], output: &'a mut [u8]) -> Result<&'a [u8], ReportError> {
    use crate::record::{Store, inspect};
    let record = inspect(page, Store::Events)
        .map_err(|_| ReportError::InvalidRecord)?
        .ok_or(ReportError::InvalidRecord)?;
    let (events, tail) = record.payload.as_chunks::<EVENT_BYTES>();
    if events.is_empty() || !tail.is_empty() {
        return Err(ReportError::InvalidBatch);
    }
    const IDS: [Kind; 3] = [
        Kind::UsbConfigured,
        Kind::BotReset,
        Kind::UsbControllerFault,
    ];
    for bytes in events {
        let id = u16::from_le_bytes([bytes[0], bytes[1]]);
        if !IDS.iter().any(|&kind| kind as u16 == id) {
            return Err(ReportError::UnknownEvent);
        }
    }
    const HEADER: &[u8] = b"MWLOG1 gen=00000000 omitted=00000000\r\nid,boot,seq,uptime_us\r\n";
    const ROW: usize = EVENT_BYTES * 2 + 3 + 2;
    if output.len() < HEADER.len() + ROW {
        return Err(ReportError::Capacity);
    }
    let omitted = events
        .len()
        .saturating_sub((output.len() - HEADER.len()) / ROW);
    fn hex(out: &mut [u8], little: &[u8]) {
        const DIGITS: &[u8] = b"0123456789ABCDEF";
        for (pair, &byte) in out
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(little.iter().rev())
        {
            *pair = [DIGITS[(byte >> 4) as usize], DIGITS[(byte & 15) as usize]];
        }
    }
    let header = &mut output[..HEADER.len()];
    header.copy_from_slice(HEADER);
    let generation_start = b"MWLOG1 gen=".len();
    let omitted_start = generation_start + 8 + b" omitted=".len();
    hex(
        &mut header[generation_start..generation_start + 8],
        &record.generation.to_le_bytes(),
    );
    hex(
        &mut header[omitted_start..omitted_start + 8],
        &(omitted as u32).to_le_bytes(),
    );
    let mut used = HEADER.len();
    for bytes in &events[omitted..] {
        let row = &mut output[used..used + ROW];
        let mut cursor = 0;
        for field in [&bytes[..2], &bytes[2..6], &bytes[6..10], &bytes[10..]] {
            if cursor != 0 {
                row[cursor] = b',';
                cursor += 1;
            }
            let end = cursor + field.len() * 2;
            hex(&mut row[cursor..end], field);
            cursor = end;
        }
        row[cursor..].copy_from_slice(b"\r\n");
        used += ROW;
    }
    Ok(&output[..used])
}
