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
    Diagnostics,
    Settings,
}

// Keep the wire ID, severity and repeat suppression key in one registry.
// Existing IDs are permanent. The key is private to one boot.
macro_rules! dictionary {
    ($($name:ident = $id:literal, $domain:ident, $level:ident;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(u16)]
        pub enum Kind { $($name = $id,)+ }

        impl Kind {
            pub(crate) const fn label(self) -> &'static str {
                match self { $(Self::$name => stringify!($name),)+ }
            }

            pub const fn subsystem(self) -> Subsystem {
                match self { $(Self::$name => Subsystem::$domain,)+ }
            }

            pub const fn severity(self) -> Severity {
                match self { $(Self::$name => Severity::$level,)+ }
            }

            pub(crate) fn mask(self) -> u32 {
                #[repr(u8)]
                enum Index { $($name,)+ Count }
                const _: () = assert!(Index::Count as u32 <= u32::BITS);
                1 << match self { $(Self::$name => Index::$name as u8,)+ }
            }

            fn persistent_id(id: u16) -> bool {
                match id {
                    $($id => Self::$name.can_persist(),)+
                    _ => false,
                }
            }
        }
    };
}

dictionary! {
    UsbConfigured       = 0x001, Usb,         Info;
    BotReset            = 0x002, Usb,         Warning;
    UsbControllerFault  = 0x003, Usb,         Critical;
    CommandAccepted     = 0x004, Usb,         Trace;
    InvalidWrapper      = 0x005, Usb,         Warning;
    TransportFailure    = 0x006, Usb,         Error;
    DrainComplete       = 0x007, Usb,         Debug;
    ScsiCheckCondition  = 0x008, Usb,         Debug;
    TransferAborted     = 0x009, Usb,         Warning;
    JournalUnavailable  = 0x101, Journal,     Critical;
    JournalRetry        = 0x102, Journal,     Warning;
    CrashArchived       = 0x103, Journal,     Info;
    RetainedInvalid     = 0x104, Journal,     Error;
    DiagnosticRestored  = 0x201, Diagnostics, Info;
    DirectoryRebuilt    = 0x202, Diagnostics, Warning;
    StagingLost         = 0x203, Diagnostics, Error;
    StagingWriteFailed  = 0x204, Diagnostics, Error;
    ProtectedWrite      = 0x205, Diagnostics, Warning;
    SettingsValidated   = 0x301, Settings,    Debug;
    SettingsRejected    = 0x302, Settings,    Warning;
    SettingsStoreFailed = 0x303, Settings,    Error;
}

impl Kind {
    const fn can_persist(self) -> bool {
        // No recursive journal entries, per-command writes or diagnostic polling.
        !matches!(self.subsystem(), Subsystem::Journal)
            && !matches!(self.severity(), Severity::Trace | Severity::Debug)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind     : Kind,
    pub boot_id  : u32,
    pub sequence : u32,
    pub uptime_us: u64,
}

/// Use one filter per destination (runtime or persistent). A failed journal
/// reports its own failure only to runtime diagnostics to avoid recursion.
pub struct Filter {
    pub default    : Severity,
    pub usb        : Option<Severity>,
    pub journal    : Option<Severity>,
    pub diagnostics: Option<Severity>,
    pub settings   : Option<Severity>,
}

impl Filter {
    pub const fn new(default: Severity) -> Self {
        Self {
            default,
            usb        : None,
            journal    : None,
            diagnostics: None,
            settings   : None,
        }
    }

    pub fn accepts(&self, kind: Kind, persistent: bool) -> bool {
        if persistent {
            match kind {
                Kind::UsbConfigured | Kind::UsbControllerFault => return true,
                _ if !kind.can_persist()                       => return false,
                _                                              => {}
            }
        }

        let override_level = match kind.subsystem() {
            Subsystem::Usb         => self.usb,
            Subsystem::Journal     => self.journal,
            Subsystem::Diagnostics => self.diagnostics,
            Subsystem::Settings    => self.settings,
        };

        kind.severity() >= override_level.unwrap_or(self.default)
    }
}

/// Cooperative single-owner queue. The final free slot is reserved for a
/// critical fault. A full queue preserves pending evidence and counts loss.
/// Callers may peek, commit a batch, then pop only confirmed records.
pub struct Queue<const QUEUE_DEPTH: usize, Item: Copy = Event> {
        slots  : [Option<Item>; QUEUE_DEPTH],
        head   : usize,
        count  : usize,
    pub dropped: u32,
}

impl<const QUEUE_DEPTH: usize, Item: Copy> Default for Queue<QUEUE_DEPTH, Item> {
    fn default() -> Self {
        Self {
            // Keep the empty slots constant so Thumb LTO can initialize the
            // caller-owned logger without building every slot array on stack.
            slots  : const { [None; QUEUE_DEPTH] },
            head   : 0,
            count  : 0,
            dropped: 0,
        }
    }
}

impl<const QUEUE_DEPTH: usize> Queue<QUEUE_DEPTH> {
    pub fn push(&mut self, event: Event) -> bool {
        self.push_item(event, event.kind)
    }
}

impl<const QUEUE_DEPTH: usize, Item: Copy> Queue<QUEUE_DEPTH, Item> {
    /// Only for disposable stream subscriptions. No slots can be read
    /// beyond count, and each new push overwrites its slot before exposure.
    pub(crate) fn discard_stream(&mut self) {
        self.head    = 0;
        self.count   = 0;
        self.dropped = 0;
    }

    pub(crate) fn push_item(&mut self, item: Item, kind: Kind) -> bool {
        if     self.count == QUEUE_DEPTH
            || (kind.severity() < Severity::Critical && self.count == QUEUE_DEPTH - 1)
        {
            self.dropped = self.dropped.saturating_add(1);
            return false;
        }

        self.slots[(self.head + self.count) % QUEUE_DEPTH] = Some(item);
        self.count += 1;
        true
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn peek(&self, offset: usize) -> Option<Item> {
        if offset >= self.count {
            return None;
        }

        self.slots[(self.head + offset) % QUEUE_DEPTH]
    }

    pub fn pop(&mut self) -> Option<Item> {
        let event = self.peek(0)?;
        self.slots[self.head] = None;
        self.head             = (self.head + 1) % QUEUE_DEPTH;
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
        bytes[..2]            .copy_from_slice(&(event.kind as u16).to_le_bytes());
        bytes[2..6]           .copy_from_slice(&event.boot_id.to_le_bytes());
        bytes[6..10]          .copy_from_slice(&event.sequence.to_le_bytes());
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
    let record         = inspect(page, Store::Events)
                             .map_err(|_| ReportError::InvalidRecord)?
                             .ok_or(ReportError::InvalidRecord)?;
    let (events, tail) = record.payload.as_chunks::<EVENT_BYTES>();

    if events.is_empty() || !tail.is_empty() {
        return Err(ReportError::InvalidBatch);
    }

    for bytes in events {
        let id = u16::from_le_bytes([bytes[0], bytes[1]]);

        if !Kind::persistent_id(id) {
            return Err(ReportError::UnknownEvent);
        }
    }

    const HEADER: &[u8] = b"MWLOG1 gen=00000000 omitted=00000000\r\nid,boot,seq,uptime_us\r\n";
    const ROW   : usize = EVENT_BYTES * 2 + 3 + 2;

    if output.len() < HEADER.len() + ROW {
        return Err(ReportError::Capacity);
    }

    let omitted =  events
                       .len()
                       .saturating_sub((output.len() - HEADER.len()) / ROW);
    let header  = &mut output[..HEADER.len()];
    header.copy_from_slice(HEADER);
    let generation_start = b"MWLOG1 gen=".len();
    let omitted_start    = generation_start + 8 + b" omitted=".len();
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
        let     row    = &mut output[used..used + ROW];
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

pub(crate) fn hex(out: &mut [u8], little: &[u8]) {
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
