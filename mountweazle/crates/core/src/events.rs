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
pub struct Queue<const N: usize> {
    slots: [Option<Event>; N],
    head: usize,
    count: usize,
    pub dropped: u32,
}
impl<const N: usize> Default for Queue<N> {
    fn default() -> Self {
        Self {
            slots: [None; N],
            head: 0,
            count: 0,
            dropped: 0,
        }
    }
}
impl<const N: usize> Queue<N> {
    pub fn push(&mut self, event: Event) -> bool {
        if self.count == N || (event.kind.severity() < Severity::Critical && self.count == N - 1) {
            self.dropped = self.dropped.saturating_add(1);
            return false;
        }
        self.slots[(self.head + self.count) % N] = Some(event);
        self.count += 1;
        true
    }
    pub fn peek(&self, offset: usize) -> Option<Event> {
        if offset >= self.count {
            return None;
        }
        self.slots[(self.head + offset) % N]
    }
    pub fn pop(&mut self) -> Option<Event> {
        let event = self.peek(0)?;
        self.slots[self.head] = None;
        self.head = (self.head + 1) % N;
        self.count -= 1;
        Some(event)
    }
}

pub const EVENT_BYTES: usize = 18;

/// Wire-v1 batch payload. The slot envelope checks length and content via CRC;
/// each event is 18 little-endian bytes (ID, boot ID, sequence, uptime).
/// This is a snapshot. Keep the peeked prefix in the queue until the driver
/// confirms durable commit. Return the number of complete records encoded.
pub fn encode_batch<const N: usize>(queue: &Queue<N>, out: &mut [u8]) -> usize {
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
