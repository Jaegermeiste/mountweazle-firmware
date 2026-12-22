// SPDX-License-Identifier: MIT
//! Serialized full-speed BOT packet adapter. Copy PMA in foreground. No
//! hardware pointers, drive ownership or independent command execution.
//! USB MSC BOT 1.0 §§3, 5.3, 6. Bus reset drops configuration (USB 2.0 §9.1).
use crate::{
    completion::{Slot, Ticket},
    native_usb::{BOT_IN, BOT_OUT, BULK_PACKET},
    transport::{Error, Phase, Pipe, Transport},
};
pub const PACKET            : usize = BULK_PACKET as usize;
pub type  InTicket                  = Ticket<BOT_IN>;
pub type  OutTicket                 = Ticket<BOT_OUT>;

pub type  BulkIo                    = Channel<BOT_IN, BOT_OUT>;

    const ENDPOINT_RECIPIENT: u8    = 0x02;
    const CLEAR_FEATURE     : u8    = 1;

/// A logical control completion only. Never grants ownership of PMA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearTicket<const SOURCE: u8 = BOT_IN> {
    id  : Ticket<SOURCE>,
    pipe: Pipe,
}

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
pub struct Channel<const TX: u8, const RX: u8> {
    link  : Link,
    clear : Slot<TX>,
    rx    : Slot<RX>,
    tx    : Slot<TX>,
    packet: Option<Packet<TX>>,
}

struct Packet<const TX: u8> {
    data: [u8; PACKET],
    len : u8,
    kind: Kind<TX>,
}

#[derive(Clone, Copy)]
enum Kind<const TX: u8> {
    Out,
    Data(Ticket<TX>),
    Status(Ticket<TX>),
}

impl<const TX: u8> Packet<TX> {
    fn bytes(&self) -> &[u8] {
        &self.data[..usize::from(self.len)]
    }
}

impl<const TX: u8, const RX: u8> Channel<TX, RX> {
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

    /// BOT recovery observer, not a general standard-request dispatcher.
    /// Pass a new SETUP only after superseding any previous EP0 operation.
    /// USB 2.0 §9.4.1, BOT §5.3.4. A failed match must not advance BOT.
    pub fn begin_clear(
        &mut self,
        transport: &Transport,
        setup    : [u8; 8],
    ) -> Result<ClearTicket<TX>, Error> {
        let pipe = match setup {
            [ENDPOINT_RECIPIENT, CLEAR_FEATURE, 0, 0, address, 0, 0, 0] if address == TX => {
                Pipe::In
            }

            [ENDPOINT_RECIPIENT, CLEAR_FEATURE, 0, 0, address, 0, 0, 0] if address == RX => {
                Pipe::Out
            }

            _ => return Err(Error::WrongPhase),
        };

        if !self.ready() || transport.expected_clear() != Some(pipe) {
            return Err(Error::WrongPhase);
        }

        let id = self.clear.submit().ok_or(Error::WrongPhase)?;
        Ok(ClearTicket { id, pipe })
    }

    /// Call when a new SETUP aborts control status. No hardware resources are
    /// held by this logical observer. Old status interrupts retain their ID.
    pub fn cancel_clear(&mut self) {
        self.clear.cancel();
        self.clear.drain(true);
    }

    /// Serialized with reset. Confirm the addressed bank stopped at DATA0
    /// and the matching EP0 status ACK before advancing the recovery order.
    pub fn finish_clear(
        &mut self,
        transport       : &mut Transport,
        ticket          : ClearTicket<TX>,
        stopped_at_data0: bool,
        status_acked    : bool,
    ) -> Result<(), Error> {
        if !self.ready()
            || transport.expected_clear() != Some(ticket.pipe)
            || !self
                .clear
                .complete(ticket.id, stopped_at_data0 && status_acked)
        {
            return Err(Error::WrongPhase);
        }

        transport.clear_halt(ticket.pipe)
    }

    /// Only the foreground owner may rearm a stopped OUT bank. Recheck
    /// in the same critical section as the endpoint register update.
    pub fn may_arm_out(&self, transport: &Transport) -> bool {
        self.ready()
            && self.rx.available()
            && (transport.phase() == Phase::AwaitCommand
                || transport
                    .remaining(Pipe::Out)
                    .is_some_and(|remaining_bytes| remaining_bytes > 0))
    }

    /// Stage one received packet. Command processing and OUT residue
    /// accounting remain with the handler after take_out.
    pub fn queue_out(&mut self, transport: &Transport, bytes: &[u8]) -> Result<Ticket<RX>, Error> {
        if bytes.len() > PACKET {
            return Err(Error::InvalidCount);
        }

        if !self.may_arm_out(transport) {
            return Err(Error::WrongPhase);
        }

        if transport
            .remaining(Pipe::Out)
            .is_some_and(|remaining_bytes| bytes.len() > remaining_bytes as usize)
        {
            return Err(Error::InvalidCount);
        }

        let     ticket = self.rx.submit().ok_or(Error::WrongPhase)?;
        let mut packet = Packet {
            data: [0; PACKET],
            len : bytes.len() as u8,
            kind: Kind::Out,
        };
        packet.data[..bytes.len()].copy_from_slice(bytes);
        self.packet = Some(packet);
        Ok(ticket)
    }

    /// Only after OUT is physically idle. Return a bounded copy.
    pub fn take_out(
        &mut self,
        ticket: Ticket<RX>,
        idle  : bool,
    ) -> Result<([u8; PACKET], usize), Error> {
        if !self.rx.complete(ticket, idle) {
            return Err(Error::WrongPhase);
        }

        let packet = self.packet.take().ok_or(Error::WrongPhase)?;
        Ok((packet.data, usize::from(packet.len)))
    }

    /// Supply one full packet or the exact remaining data. For a CSW,
    /// pass an empty slice. The adapter generates the status from transport.
    pub fn queue_in(
        &mut self,
        transport: &mut Transport,
        bytes    : &[u8],
    ) -> Result<Ticket<TX>, Error> {
        if !self.ready() || !self.tx.available() {
            return Err(Error::WrongPhase);
        }

        let     status = transport.phase() == Phase::StatusReady;
        let mut data   = [0; PACKET];

        let len = if status {
            if !bytes.is_empty() {
                return Err(Error::InvalidCount);
            }

            let csw = transport.take_status()?;
            data[..csw.len()].copy_from_slice(&csw);
            csw.len()
        } else {
            let remaining = transport.remaining(Pipe::In).ok_or(Error::WrongPhase)?;

            if remaining == 0 || bytes.len() != PACKET.min(remaining as usize) {
                return Err(Error::InvalidCount);
            }

            data[..bytes.len()].copy_from_slice(bytes);
            bytes.len()
        };

        let ticket = self.tx.submit().ok_or(Error::WrongPhase)?;
        self.packet = Some(Packet {
                          data,
                          len : len as u8,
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
    pub fn transmit(&self, ticket: Ticket<TX>) -> Option<&[u8]> {
        if !matches!(self.link, Link::Configured) {
            return None;
        }

        let packet = self.packet.as_ref()?;

        match packet.kind {
            Kind::Data(id) | Kind::Status(id) if id == ticket => Some(packet.bytes()),
            _                                                 => None,
        }
    }

    /// Confirm actual ACK. Return data byte count, or None for CSW.
    pub fn sent(
        &mut self,
        transport: &mut Transport,
        ticket   : Ticket<TX>,
        acked    : bool,
    ) -> Result<Option<usize>, Error> {
        if !self.tx.complete(ticket, acked) {
            return Err(Error::WrongPhase);
        }

        let packet = self.packet.take().ok_or(Error::WrongPhase)?;

        match packet.kind {
            Kind::Status(_) => {
                transport.status_sent()?;
                Ok(None)
            }

            Kind::Data(_) => {
                transport.progress(Pipe::In, u32::from(packet.len))?;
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

        self.cancel_clear();
        self.link = Link::Draining(reason);
        self.rx.cancel();
        self.tx.cancel();
    }

    /// Stop new submissions and cancel the command before signaling idle.
    /// Delay the control ACK until both pipes and storage have drained.
    pub fn drain(
        &mut self,
        transport   : &mut Transport,
        rx_idle     : bool,
        tx_idle     : bool,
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
                transport.bulk_reset();
                self.link = Link::Configured;
            }

            Reset::Bus => {
                *transport = Transport::default();
                self.link  = Link::Unconfigured;
            }
        }

        Some(reason)
    }
}
