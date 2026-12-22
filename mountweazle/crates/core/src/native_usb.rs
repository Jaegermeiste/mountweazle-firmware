// SPDX-License-Identifier: MIT
//! Experimental full-speed configuration C (engineering/USB_PMA.md).
//! Diagnostic CDC is separate from the BOT interface. Device identification
//! and the stock legacy configuration are owned by the integration layer.
use crate::control::{CLASS_INTERFACE_IN, CLASS_INTERFACE_OUT, is_class_interface};

// CDC PSTN 1.2 ACM requests and device notification use separate namespaces.
           const SET_LINE_CODING_REQUEST  : u8      = 0x20;
           const GET_LINE_CODING_REQUEST  : u8      = 0x21;
           const SET_CONTROL_LINE_STATE   : u8      = 0x22;
           const SERIAL_STATE_NOTIFICATION: u8      = 0x20;
           const LINE_CODING_BYTES        : u8      = 7;

pub        type  LineCoding                         = [u8; LINE_CODING_BYTES as usize];

pub        const CDC_CONTROL              : u8      = 0;
pub(crate) const SET_LINE_CODING_SETUP    : [u8; 8] = [
    CLASS_INTERFACE_OUT,
    SET_LINE_CODING_REQUEST,
    0,
    0,
    CDC_CONTROL,
    0,
    LINE_CODING_BYTES,
    0,
];

pub        const CDC_DATA                 : u8      =  1;
pub        const MASS_STORAGE             : u8      =  2;
pub        const SERIAL_STATE_BYTES       : usize   = 10;
pub        const CDC_NOTIFY               : u8      = 0x81;
pub        const CDC_OUT                  : u8      = 0x02;
pub        const CDC_IN                   : u8      = 0x83;
pub        const BOT_IN                   : u8      = 0x84;
pub        const BOT_OUT                  : u8      = 0x05;
pub        const BULK_PACKET              : u8      = 64;

/// Full-speed configuration with a CDC ACM function and a transparent SCSI
/// function for the diagnostic volume. This fixture does not describe a floppy.
#[rustfmt::skip]
pub const DIAGNOSTIC_CONFIG: [u8; 98] = [
    9, 2, 98, 0, 3, 1, 0, 0x80, 250,   // Bus powered, same ceiling as stock.
    8, 11, CDC_CONTROL, 2, 2, 2, 0, 0,  // Interface association, no AT protocol.
    9, 4, CDC_CONTROL,  0, 1,    2, 2,    0, 0,
    5, 0x24, 0, 0x10, 1,                // CDC 1.10
    5, 0x24, 1, 0, CDC_DATA,            // No call management
    4, 0x24, 2, 2,                      // Line coding/control state, serial state
    5, 0x24, 6, CDC_CONTROL, CDC_DATA,   // Union descriptor
    7, 5, CDC_NOTIFY, 3,          16, 0, 16,
    9, 4, CDC_DATA,     0, 2, 0x0a, 0,    0, 0,
    7, 5, CDC_OUT,    2, BULK_PACKET, 0, 0,
    7, 5, CDC_IN,     2, BULK_PACKET, 0, 0,
    9, 4, MASS_STORAGE, 0, 2,    8, 6, 0x50, 0,
    7, 5, BOT_IN,     2, BULK_PACKET, 0, 0,
    7, 5, BOT_OUT,    2, BULK_PACKET, 0, 0,
];

    const COMMAND_BYTES    : usize    = 24;
    const UNKNOWN          : &[u8]    = b"ERROR unknown command\r\n";

/// Diagnostic-only ACM control state. No baud value is a firmware command.
/// Complete SET_LINE_CODING only after receiving its exact seven-byte payload.
pub struct DiagnosticPort {
    coding            : LineCoding,
    control_lines     : u8,
    line              : [u8; COMMAND_BYTES],
    extension_len     : Option<usize>,
    recovery_requested: bool,
    used              : usize,
    reply             : Option<&'static [u8]>,
}

impl Default for DiagnosticPort {
    fn default() -> Self {
        // 115200 8N1, virtual port with no physical UART.
        Self {
            coding            : [0, 0xc2, 1, 0, 0, 0, 8],
            control_lines     : 0,
            line              : [0; COMMAND_BYTES],
            extension_len     : None,
            recovery_requested: false,
            used              : 0,
            reply             : None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PortReply {
    Unhandled,
    Stall,
    Ack,
    LineCoding(LineCoding),
}

impl DiagnosticPort {
    pub fn control(&mut self, setup: [u8; 8], data: &[u8]) -> PortReply {
        let [kind, request, lo, hi, iface, index_hi, len, len_hi] = setup;

        if !is_class_interface(kind) || iface != CDC_CONTROL {
            return PortReply::Unhandled;
        }

        if index_hi != 0 || len_hi != 0 || hi != 0 {
            return PortReply::Stall;
        }

        match (kind, request, lo, len) {
            (CLASS_INTERFACE_IN, GET_LINE_CODING_REQUEST, 0, LINE_CODING_BYTES)
                if data.is_empty() =>
            {
                PortReply::LineCoding(self.coding)
            }

            (CLASS_INTERFACE_OUT, SET_LINE_CODING_REQUEST, 0, LINE_CODING_BYTES) => {
                let Ok(coding) = LineCoding::try_from(data) else {
                    return PortReply::Stall;
                };

                if coding[4] > 2 || coding[5] > 4 || !matches!(coding[6], 5..=8 | 16) {
                    return PortReply::Stall;
                }

                self.coding = coding;
                PortReply::Ack
            }

            (CLASS_INTERFACE_OUT, SET_CONTROL_LINE_STATE, lines, 0)
                if lines <= 3 && data.is_empty() =>
            {
                self.control_lines = lines;
                PortReply::Ack
            }

            _ => PortReply::Stall,
        }
    }

    /// Prepare a CDC SERIAL_STATE notification (CDC PSTN 1.2 §6.5.4).
    /// This virtual port has no physical modem or UART fault inputs.
    pub const fn serial_state(&self) -> [u8; SERIAL_STATE_BYTES] {
        [
            CLASS_INTERFACE_IN,
            SERIAL_STATE_NOTIFICATION,
            0,
            0,
            CDC_CONTROL,
            0,
            2,
            0,
            0,
            0,
        ]
    }

    pub fn dtr(&self) -> bool {
        self.control_lines & 1 != 0
    }
}

impl DiagnosticPort {
    /// Native CDC data OUT. Return the consumed prefix; retain the rest of
    /// the packet in the adapter until its IN slot accepts the pending reply.
    /// Overlong lines are discarded through LF. A USB/personality reset must
    /// discard this port and its endpoint queues together.
    pub fn receive(
        &mut self,
        endpoint: u8,
        packet  : &[u8],
        journal : crate::flash_service::State,
    ) -> usize {
        if endpoint != CDC_OUT || packet.len() > usize::from(BULK_PACKET) || self.reply.is_some() {
            return 0;
        }

        for (index, &byte) in packet.iter().enumerate() {
            if byte == b'\n' {
                let command = self.line.get(..self.used);
                self.extension_len = None;
                self.reply         = Some(if matches!(command, Some(b"STATUS" | b"STATUS\r")) {
                                         journal_status(journal)
                                     } else if matches!(command, Some(b"RECOVER" | b"RECOVER\r")) {
                                         self.recovery_requested = true;
                                         RECOVERY_REPLY
                                     } else {
                                         // The reply blocks further parsing until IN is available.
                                         // Keep this line for the optional live-console adapter.
                                         self.extension_len = command.map(<[u8]>::len);
                                         UNKNOWN
                                     });
                self.used = 0;
                return index + 1;
            }

            if let Some(slot) = self.line.get_mut(self.used) {
                *slot = byte.to_ascii_uppercase();
            }

            self.used = (self.used + 1).min(self.line.len() + 1);
        }

        packet.len()
    }

    /// Consume only when the owner has reached a safe detach boundary.
    /// The command itself neither disconnects USB nor changes stored settings.
    pub fn take_recovery_request(&mut self) -> bool {
        core::mem::take(&mut self.recovery_requested)
    }

    /// Transfer ownership of a reply to an available native CDC IN slot.
    /// Call only when the adapter can retain it through USB completion.
    pub fn take_reply(&mut self, endpoint: u8) -> Option<&'static [u8]> {
        if endpoint == CDC_IN {
            self.reply.take()
        } else {
            None
        }
    }
}

fn journal_status(state: crate::flash_service::State) -> &'static [u8] {
    use crate::flash_service::{Fault, State};

    match state {
        State::Idle                             => b"journal idle\r\n",
        State::Pending                          => b"journal pending\r\n",
        State::VolatileOnly(Fault::BusyTimeout) => b"journal volatile: busy timeout\r\n",
        State::VolatileOnly(Fault::Erase)       => b"journal volatile: erase error\r\n",
        State::VolatileOnly(Fault::Program)     => b"journal volatile: program error\r\n",
        State::VolatileOnly(Fault::Protection)  => b"journal volatile: protected\r\n",
        State::VolatileOnly(Fault::Readback)    => b"journal volatile: readback error\r\n",
    }
}

// At most one packet is retained. Snapshot the journal state at receipt so
// host backpressure cannot change the answer to a previously received line.
struct Remainder {
    data : [u8; BULK_PACKET as usize],
    start: u8,
    end  : u8,
    state: crate::flash_service::State,
}

/// Keep both endpoint counters across bus resets. A BOT class reset does
/// not reset this independent function. Retain a queued reply until ACK.
#[derive(Default)]
pub struct DiagnosticIo {
    port          : DiagnosticPort,
    remainder     : Option<Remainder>,
    rx            : crate::completion::Slot<CDC_OUT>,
    tx            : crate::completion::Slot<CDC_IN>,
    pending       : Option<&'static [u8]>,
    recovery_acked: bool,
    closed        : bool,
    discard_rx    : bool,
}

const RECOVERY_REPLY: &[u8] = b"diagnostics requested for next attach\r\n";

impl DiagnosticIo {
    pub(crate) const fn serial_state(&self) -> [u8; SERIAL_STATE_BYTES] {
        self.port.serial_state()
    }

    /// EP0 serializes setup transactions and stops dispatch before bus reset.
    pub fn control(&mut self, setup: [u8; 8], data: &[u8]) -> PortReply {
        let open  = self.port.dtr();
        let reply = self.port.control(setup, data);

        if open && !self.port.dtr() {
            self.closed             = true;
            self.port.used          = 0;
            self.port.extension_len =  None;
            self.remainder          =  None;
            self.discard_rx         = !self.rx.available();
            // A new terminal must not inherit an unsent reply. An IN bank
            // already handed to USB still owns its ticket through ACK or reset.
            self.port.reply = None;
            self.port.recovery_requested =
                self.recovery_acked || self.pending == Some(RECOVERY_REPLY);
        }

        reply
    }

    pub(crate) fn session_closed(&self) -> bool {
        self.closed
    }

    pub(crate) fn accepts(
        &self,
        rx: Option<crate::completion::Ticket<CDC_OUT>>,
        tx: Option<crate::completion::Ticket<CDC_IN>>,
    ) -> bool {
        rx.is_none_or(|ticket| self.rx.owns(ticket)) && tx.is_none_or(|ticket| self.tx.owns(ticket))
    }

    pub fn arm_out(&mut self) -> Option<crate::completion::Ticket<CDC_OUT>> {
        if self.remainder.is_some() || self.port.reply.is_some() || self.port.recovery_requested {
            return None;
        }

        self.rx.submit()
    }

    /// Retire an OUT bank stopped by the adapter on DTR close. The caller
    /// must serialize with reset and verify NAK, no pending completion and
    /// no queued callback before declaring idle. Otherwise keep the ticket
    /// for the ordinary late-packet discard path. Never synthesize an IN ACK.
    pub fn retire_closed_out(
        &mut self,
        ticket: crate::completion::Ticket<CDC_OUT>,
        idle  : bool,
    ) -> bool {
        if !self.discard_rx || !self.rx.complete(ticket, idle) {
            return false;
        }

        self.discard_rx = false;
        true
    }

    /// Accept one entire completed packet, including any suffix after LF.
    /// A stale ticket never consumes bytes. A malformed count invalidates
    /// the partial line through the next LF, preventing command splicing.
    pub fn received(
        &mut self,
        ticket: crate::completion::Ticket<CDC_OUT>,
        packet: &[u8],
        state : crate::flash_service::State,
    ) -> Option<usize> {
        if !self.rx.complete(ticket, true) {
            return None;
        }

        if core::mem::take(&mut self.discard_rx) {
            return Some(0);
        }

        if packet.len() > usize::from(BULK_PACKET) {
            self.port.used = self.port.line.len() + 1;
            return Some(0);
        }

        let used = self.port.receive(CDC_OUT, packet, state);

        if used < packet.len() {
            let mut data = [0; BULK_PACKET as usize];
            data[..packet.len()].copy_from_slice(packet);
            self.remainder = Some(Remainder {
                                 data,
                                 start: used as u8,
                                 end  : packet.len() as u8,
                                 state,
                             });
        }

        Some(packet.len())
    }

    pub fn send(&mut self) -> Option<(crate::completion::Ticket<CDC_IN>, &'static [u8])> {
        if !self.tx.available() {
            return None;
        }

        let reply = self.port.take_reply(CDC_IN)?;
        self.pending = Some(reply);

        // The parser now has space for exactly one more reply. Never spin
        // or rearm OUT while there is still an unparsed suffix.
        if let Some(rest) = &mut self.remainder {
            let bytes = &rest.data[usize::from(rest.start)..usize::from(rest.end)];
            rest.start += self.port.receive(CDC_OUT, bytes, rest.state) as u8;

            if rest.start == rest.end {
                self.remainder = None;
            }
        }

        Some((self.tx.submit()?, reply))
    }

    /// Foreground adapter for the native personality. Use instead of send
    /// throughout a session. Copy the returned line into the endpoint bank
    /// and keep its ticket through ACK. One IN submission at most per call.
    pub fn send_console<'a>(
        &mut self,
        console: &'a mut crate::console::Console,
    ) -> Option<(crate::completion::Ticket<CDC_IN>, &'a [u8])> {
        if core::mem::take(&mut self.closed) {
            console.stop();
        }

        if !self.tx.available() {
            return None;
        }

        if self.port.reply == Some(UNKNOWN)
            && let Some(length) = self.port.extension_len
        {
            let response = console.command(&self.port.line[..length]);
            // Consume this reply and advance at most one retained line.
            let (ticket, _) = self.send()?;
            return Some((ticket, response));
        }

        if let Some(reply) = self.send() {
            return Some(reply);
        }

        if self.port.recovery_requested {
            return None;
        }

        let line = console.next_line()?;
        Some((self.tx.submit()?, line))
    }

    /// Only a matching IN completion can acknowledge a pending RECOVER reply.
    pub fn sent(&mut self, ticket: crate::completion::Ticket<CDC_IN>) -> bool {
        if !self.tx.complete(ticket, true) {
            return false;
        }

        self.recovery_acked |= self.pending == Some(RECOVERY_REPLY);
        self.pending = None;
        true
    }

    pub(crate) fn take_acked_reset_request(&mut self) -> bool {
        core::mem::take(&mut self.recovery_acked)
    }

    /// Revoke both endpoint tickets before waiting for the USB banks to drain.
    pub fn begin_reset(&mut self) {
        self.rx.cancel();
        self.tx.cancel();
    }

    /// The adapter must confirm both endpoints are idle before releasing their buffers.
    pub fn drain_reset(&mut self, both_idle: bool) -> bool {
        if !self.rx.drain(both_idle) || !self.tx.drain(both_idle) {
            return false;
        }

        self.pending        = None;
        self.remainder      = None;
        self.port           = DiagnosticPort::default();
        self.recovery_acked = false;
        self.closed         = true;
        self.discard_rx     = false;
        true
    }

    pub fn take_recovery_request(&mut self) -> bool {
        self.pending.is_none()
            && self.remainder.is_none()
            && self.port.reply.is_none()
            && self.rx.available()
            && self.port.take_recovery_request()
            && self.take_acked_reset_request()
    }
}

pub const SERIAL_CHARS: usize = 2 * crate::backup_identity::UID_BYTES;

/// Generate once before USB attachment, outside any flash-busy window.
/// A linkable public identifier only. Never read the UID in the EP0 path.
pub fn controller_serial(uid: [u32; 3]) -> Option<[u8; SERIAL_CHARS]> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let     digest = crate::backup_identity::native_id(uid)?;
    let mut serial = [0; SERIAL_CHARS];

    for (pair, byte) in serial.as_chunks_mut::<2>().0.iter_mut().zip(digest) {
        pair[0] = HEX[usize::from(byte >> 4)];
        pair[1] = HEX[usize::from(byte & 0xf)];
    }

    Some(serial)
}

/// Diagnostic-only experiments can omit MSC entirely while retaining both
/// CDC interfaces, including their IAD, endpoints and interface numbers.
pub const CDC_ONLY_CONFIG: [u8; CDC_ONLY_BYTES] = {
    let mut config = [0; CDC_ONLY_BYTES];
    let mut offset = 0;

    while offset < CDC_ONLY_BYTES {
        config[offset] = DIAGNOSTIC_CONFIG[offset];
        offset += 1;
    }

    config[2] = CDC_ONLY_BYTES as u8;
    config[4] = MASS_STORAGE;
    config
};
const CDC_ONLY_BYTES: usize = DIAGNOSTIC_CONFIG.len() - (9 + 2 * 7);
