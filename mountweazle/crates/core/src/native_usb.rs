// SPDX-License-Identifier: MIT
//! Experimental full-speed configuration C (engineering/USB_PMA.md).
//! Diagnostic CDC is separate from the BOT interface. Device identification
//! and the stock legacy configuration are owned by the integration layer.
pub const CDC_CONTROL: u8 = 0;
pub const CDC_DATA: u8 = 1;
pub const MASS_STORAGE: u8 = 2;

/// Full-speed configuration with a CDC ACM function and a transparent SCSI
/// function for the diagnostic volume. This fixture does not describe a floppy.
#[rustfmt::skip]
pub const DIAGNOSTIC_CONFIG: [u8; 98] = [
    9, 2, 98, 0, 3, 1, 0, 0x80, 250,   // Bus powered, same ceiling as stock.
    8, 11, CDC_CONTROL, 2, 2, 2, 0, 0,  // Interface association, no AT protocol.
    9, 4, CDC_CONTROL, 0, 1, 2, 2, 0, 0,
    5, 0x24, 0, 0x10, 1,                // CDC 1.10
    5, 0x24, 1, 0, CDC_DATA,            // No call management
    4, 0x24, 2, 2,                      // Line coding/control state, serial state
    5, 0x24, 6, CDC_CONTROL, CDC_DATA,   // Union descriptor
    7, 5, 0x81, 3, 16, 0, 16,
    9, 4, CDC_DATA, 0, 2, 0x0a, 0, 0, 0,
    7, 5, 0x02, 2, 64, 0, 0,
    7, 5, 0x83, 2, 64, 0, 0,
    9, 4, MASS_STORAGE, 0, 2, 8, 6, 0x50, 0,
    7, 5, 0x84, 2, 64, 0, 0,
    7, 5, 0x05, 2, 64, 0, 0,
];

/// Diagnostic-only ACM control state. No baud value is a firmware command.
/// Complete SET_LINE_CODING only after receiving its exact seven-byte payload.
pub struct DiagnosticPort {
    coding: [u8; 7],
    control_lines: u8,
    status_line: [u8; 8],
    recovery_requested: bool,
    used: usize,
    reply: Option<&'static [u8]>,
}

impl Default for DiagnosticPort {
    fn default() -> Self {
        // 115200 8N1, virtual port with no physical UART.
        Self {
            coding: [0, 0xc2, 1, 0, 0, 0, 8],
            control_lines: 0,
            status_line: [0; 8],
            recovery_requested: false,
            used: 0,
            reply: None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PortReply {
    Unhandled,
    Stall,
    Ack,
    LineCoding([u8; 7]),
}
impl DiagnosticPort {
    pub fn control(&mut self, setup: [u8; 8], data: &[u8]) -> PortReply {
        let [kind, request, lo, hi, iface, index_hi, len, len_hi] = setup;
        if kind & 0x7f != 0x21 || iface != CDC_CONTROL {
            return PortReply::Unhandled;
        }
        if index_hi != 0 || len_hi != 0 || hi != 0 {
            return PortReply::Stall;
        }
        match (kind, request, lo, len) {
            (0xa1, 0x21, 0, 7) if data.is_empty() => PortReply::LineCoding(self.coding),
            (0x21, 0x20, 0, 7) => {
                let Ok(coding) = <[u8; 7]>::try_from(data) else {
                    return PortReply::Stall;
                };
                if coding[4] > 2 || coding[5] > 4 || !matches!(coding[6], 5..=8 | 16) {
                    return PortReply::Stall;
                }
                self.coding = coding;
                PortReply::Ack
            }
            (0x21, 0x22, lines, 0) if lines <= 3 && data.is_empty() => {
                self.control_lines = lines;
                PortReply::Ack
            }
            _ => PortReply::Stall,
        }
    }

    /// Prepare a CDC SERIAL_STATE notification (CDC PSTN 1.2 §6.5.4).
    /// This virtual port has no physical modem or UART fault inputs.
    pub const fn serial_state(&self) -> [u8; 10] {
        [0xa1, 0x20, 0, 0, CDC_CONTROL, 0, 2, 0, 0, 0]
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
        packet: &[u8],
        journal: crate::flash_service::State,
    ) -> usize {
        if endpoint != 0x02 || packet.len() > 64 || self.reply.is_some() {
            return 0;
        }
        for (index, &b) in packet.iter().enumerate() {
            if b == b'\n' {
                let command = self.status_line.get(..self.used);
                self.reply = Some(if matches!(command, Some(b"STATUS" | b"STATUS\r")) {
                    journal_status(journal)
                } else if matches!(command, Some(b"RECOVER" | b"RECOVER\r")) {
                    self.recovery_requested = true;
                    b"diagnostics requested for next attach\r\n"
                } else {
                    b"ERROR unknown command\r\n"
                });
                self.used = 0;
                return index + 1;
            }
            if let Some(slot) = self.status_line.get_mut(self.used) {
                *slot = b;
            }
            self.used = (self.used + 1).min(self.status_line.len() + 1);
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
        if endpoint == 0x83 {
            self.reply.take()
        } else {
            None
        }
    }
}
fn journal_status(state: crate::flash_service::State) -> &'static [u8] {
    use crate::flash_service::{Fault, State};
    match state {
        State::Idle => b"journal idle\r\n",
        State::Pending => b"journal pending\r\n",
        State::VolatileOnly(Fault::BusyTimeout) => b"journal volatile: busy timeout\r\n",
        State::VolatileOnly(Fault::Erase) => b"journal volatile: erase error\r\n",
        State::VolatileOnly(Fault::Program) => b"journal volatile: program error\r\n",
        State::VolatileOnly(Fault::Protection) => b"journal volatile: protected\r\n",
        State::VolatileOnly(Fault::Readback) => b"journal volatile: readback error\r\n",
    }
}
