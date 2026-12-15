// SPDX-License-Identifier: MIT
//! Serialized full-speed BOT packet adapter. Copy PMA in foreground. No
//! hardware pointers, drive ownership or independent command execution.
//! USB MSC BOT 1.0 §§3, 5.3, 6. Bus reset drops configuration (USB 2.0 §9.1).
use crate::{
    completion::{Slot, Ticket},
    native_usb::{BOT_IN, BOT_OUT, BULK_PACKET},
    transport::{Error, Phase, Pipe, Transport},
};
pub const PACKET: usize = BULK_PACKET as usize;
pub type InTicket = Ticket<BOT_IN>;
pub type OutTicket = Ticket<BOT_OUT>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reset {
    Class,
    Bus,
}

#[derive(Default)]
enum Link {
    #[default]
    Unconfigured,
    Configured,
    Draining(Reset),
}

/// Single shared packet because the serialized BOT interface never sends
/// and receives simultaneously. Keep this object alive through resets.
#[derive(Default)]
pub struct BulkIo {
    link: Link,
    rx: Slot<BOT_OUT>,
    tx: Slot<BOT_IN>,
    packet: Option<Packet>,
}
struct Packet {
    data: [u8; PACKET],
    len: u8,
    kind: Kind,
}
#[derive(Clone, Copy)]
enum Kind {
    Out,
    Data(InTicket),
    Status(InTicket),
}

impl Packet {
    fn bytes(&self) -> &[u8] {
        &self.data[..usize::from(self.len)]
    }
}
impl BulkIo {
    /// After SET_CONFIGURATION and endpoint initialization only.
    pub fn configure(&mut self) -> bool {
        if !matches!(self.link, Link::Unconfigured) {
            return false;
        }
        self.link = Link::Configured;
        true
    }
    fn ready(&self) -> bool {
        matches!(self.link, Link::Configured) && self.packet.is_none()
    }
    /// Stage one received packet. Command processing and OUT residue
    /// accounting remain with the handler after take_out.
    pub fn queue_out(&mut self, t: &Transport, bytes: &[u8]) -> Result<OutTicket, Error> {
        if bytes.len() > PACKET {
            return Err(Error::InvalidCount);
        }
        if !self.ready() || !matches!(t.phase(), Phase::AwaitCommand | Phase::Transfer(Pipe::Out)) {
            return Err(Error::WrongPhase);
        }
        let ticket = self.rx.submit().ok_or(Error::WrongPhase)?;
        let mut packet = Packet {
            data: [0; PACKET],
            len: bytes.len() as u8,
            kind: Kind::Out,
        };
        packet.data[..bytes.len()].copy_from_slice(bytes);
        self.packet = Some(packet);
        Ok(ticket)
    }

    /// Only after OUT is physically idle. Return a bounded copy.
    pub fn take_out(
        &mut self,
        ticket: OutTicket,
        idle: bool,
    ) -> Result<([u8; PACKET], usize), Error> {
        if !self.rx.complete(ticket, idle) {
            return Err(Error::WrongPhase);
        }
        let packet = self.packet.take().ok_or(Error::WrongPhase)?;
        Ok((packet.data, usize::from(packet.len)))
    }

    /// Supply one full packet or the exact remaining data. For a CSW,
    /// pass an empty slice. The adapter generates the status from transport.
    pub fn queue_in(&mut self, t: &mut Transport, bytes: &[u8]) -> Result<InTicket, Error> {
        if !self.ready() || !self.tx.available() {
            return Err(Error::WrongPhase);
        }
        let status = t.phase() == Phase::StatusReady;
        let mut data = [0; PACKET];
        let len = if status {
            if !bytes.is_empty() {
                return Err(Error::InvalidCount);
            }
            let csw = t.take_status()?;
            data[..csw.len()].copy_from_slice(&csw);
            csw.len()
        } else {
            let remaining = t.remaining_in().ok_or(Error::WrongPhase)?;
            if remaining == 0 || bytes.len() != PACKET.min(remaining as usize) {
                return Err(Error::InvalidCount);
            }
            data[..bytes.len()].copy_from_slice(bytes);
            bytes.len()
        };
        let ticket = self.tx.submit().ok_or(Error::WrongPhase)?;
        self.packet = Some(Packet {
            data,
            len: len as u8,
            kind: if status {
                Kind::Status(ticket)
            } else {
                Kind::Data(ticket)
            },
        });
        Ok(ticket)
    }

    /// Copy to PMA without advancing residue or status. Never re-tag a late
    /// interrupt with the ID of the current packet.
    pub fn transmit(&self, ticket: InTicket) -> Option<&[u8]> {
        if !matches!(self.link, Link::Configured) {
            return None;
        }
        let p = self.packet.as_ref()?;
        match p.kind {
            Kind::Data(id) | Kind::Status(id) if id == ticket => Some(p.bytes()),
            _ => None,
        }
    }
    /// Confirm actual ACK. Return data byte count, or None for CSW.
    pub fn sent(
        &mut self,
        t: &mut Transport,
        ticket: InTicket,
        acked: bool,
    ) -> Result<Option<usize>, Error> {
        if !self.tx.complete(ticket, acked) {
            return Err(Error::WrongPhase);
        }
        let packet = self.packet.take().ok_or(Error::WrongPhase)?;
        match packet.kind {
            Kind::Status(_) => {
                t.status_sent()?;
                Ok(None)
            }
            Kind::Data(_) => {
                t.progress(Pipe::In, u32::from(packet.len))?;
                Ok(Some(usize::from(packet.len)))
            }
            Kind::Out => Err(Error::WrongPhase),
        }
    }
    /// A bus reset supersedes an outstanding class request.
    pub fn begin_reset(&mut self, reason: Reset) {
        if reason == Reset::Class && !matches!(self.link, Link::Configured) {
            return;
        }
        self.link = Link::Draining(reason);
        self.rx.cancel();
        self.tx.cancel();
    }
    /// Stop new submissions and cancel the command before signaling idle.
    /// Delay the control ACK until both pipes and storage have drained.
    pub fn drain(
        &mut self,
        t: &mut Transport,
        rx_idle: bool,
        tx_idle: bool,
        storage_idle: bool,
    ) -> Option<Reset> {
        let Link::Draining(reason) = self.link else {
            return None;
        };
        if !(rx_idle && tx_idle && storage_idle) {
            return None;
        }
        self.rx.drain(true);
        self.tx.drain(true);
        self.packet = None;
        match reason {
            Reset::Class => {
                t.bulk_reset();
                self.link = Link::Configured;
            }
            Reset::Bus => {
                *t = Transport::default();
                self.link = Link::Unconfigured;
            }
        }
        Some(reason)
    }
}
