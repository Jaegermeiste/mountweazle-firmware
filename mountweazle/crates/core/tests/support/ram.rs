// SPDX-License-Identifier: MIT
//! Synchronous packet endpoints. A successful IN call includes its completion.
use super::scratch::{self, CAPACITY, Operation, Sense};
use mountweazle_core::{
    bot::HostTransfer,
    transport::{Error, Phase, Pipe, Transport},
};

pub const PACKET: usize = 64;

pub struct Device {
    pub transport: Transport,
    medium: [u8; CAPACITY],
    staged: [u8; CAPACITY],
    reply: [u8; 36],
    operation: Operation,
    offset: usize,
    sense: Sense,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            transport: Transport::default(),
            medium: [0; CAPACITY],
            staged: [0; CAPACITY],
            reply: [0; 36],
            operation: Operation::Ready,
            offset: 0,
            sense: Sense::default(),
        }
    }
}

impl Device {
    /// Deliver one bulk OUT packet. Once in the data phase, even a packet
    /// beginning with a CBW signature is ordinary data.
    pub fn bulk_out(&mut self, packet: &[u8]) -> Result<(), Error> {
        if packet.len() > PACKET {
            return Err(Error::InvalidCount);
        }
        match self.transport.phase() {
            Phase::AwaitCommand => {
                let cmd = self.transport.command(packet, 0)?;
                let planned = scratch::prepare(cmd.cdb, self.sense, &mut self.reply);
                self.offset = 0;
                let intent = planned
                    .as_ref()
                    .map_or(HostTransfer::None, Operation::transfer);
                self.transport.plan(intent)?;
                if matches!(self.transport.phase(), Phase::Execute | Phase::Transfer(_)) {
                    match planned {
                        Ok(op) => {
                            self.operation = op;
                            if self.transport.phase() == Phase::Execute {
                                self.transport.finish(true)?;
                            }
                        }
                        Err(sense) => {
                            self.sense = sense;
                            self.transport.finish(false)?;
                        }
                    }
                }
                Ok(())
            }
            Phase::Transfer(Pipe::Out) => self.write_packet(packet),
            _ => Err(Error::WrongPhase),
        }
    }

    fn write_packet(&mut self, packet: &[u8]) -> Result<(), Error> {
        let Operation::Write { start, bytes } = self.operation else {
            return Err(Error::WrongPhase);
        };
        let remaining = bytes - self.offset;
        if packet.len() > remaining {
            return Err(Error::InvalidCount);
        }
        let take = packet.len();
        self.staged[self.offset..self.offset + take].copy_from_slice(&packet[..take]);
        self.offset += take;
        if self.offset == bytes {
            self.medium[start..start + bytes].copy_from_slice(&self.staged[..bytes]);
            self.transport.progress(Pipe::Out, bytes as u32)?;
            self.transport.finish(true)?;
        } else if packet.len() < PACKET {
            // Partial staged bytes were never processed by the scratch LUN.
            self.sense = Sense::ABORTED;
            self.transport.finish(false)?;
        }
        Ok(())
    }

    fn next_data(&self) -> Result<&[u8], Error> {
        if self.transport.phase() != Phase::Transfer(Pipe::In) {
            return Err(Error::WrongPhase);
        }
        let data = match self.operation {
            Operation::Reply(n) | Operation::Sense(n) => &self.reply[..n],
            Operation::Read { start, bytes } => &self.medium[start..start + bytes],
            _ => return Err(Error::WrongPhase),
        };
        Ok(&data[self.offset..data.len().min(self.offset + PACKET)])
    }

    fn complete_in(&mut self, size: usize) -> Result<(), Error> {
        self.transport.progress(Pipe::In, size as u32)?;
        self.offset += size;
        let total = match self.operation {
            Operation::Reply(n) | Operation::Sense(n) | Operation::Read { bytes: n, .. } => n,
            _ => return Err(Error::WrongPhase),
        };
        if self.offset == total {
            if matches!(self.operation, Operation::Sense(_)) {
                self.sense = Sense::default();
            }
            self.transport.finish(true)?;
        }
        Ok(())
    }

    /// Class reset cancels the staged command. Committed scratch data survives.
    pub fn reset(&mut self) {
        self.operation = Operation::Ready;
        self.offset = 0;
        self.staged.fill(0);
        self.transport.bulk_reset();
    }
}

/// One bounded RAM packet slot in each direction. Only the host's ACK of
/// a queued CSW may advance the transport to the next command.
#[derive(Default)]
pub struct Endpoints {
    pub device: Device,
    out_packet: Option<([u8; PACKET], usize)>,
    in_packet: Option<([u8; PACKET], usize, bool)>,
}

impl Endpoints {
    /// The configured scratch interface is number two and exposes LUN zero.
    pub fn control(&mut self, setup: [u8; 8]) -> mountweazle_core::control::Action {
        use mountweazle_core::control::{Action, dispatch};
        let action = dispatch(setup, mountweazle_core::native_usb::MASS_STORAGE, 0);
        if action == Action::Reset {
            self.reset();
        }
        action
    }

    pub fn bulk_out(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.queue_out(bytes)?;
        self.service_out()
    }

    pub fn bulk_in(&mut self, bytes: &mut [u8; PACKET]) -> Result<usize, Error> {
        self.queue_in()?;
        self.consume_in(bytes)
    }

    pub fn queue_out(&mut self, bytes: &[u8]) -> Result<(), Error> {
        if bytes.len() > PACKET {
            return Err(Error::InvalidCount);
        }
        if self.out_packet.is_some()
            || !matches!(
                self.device.transport.phase(),
                Phase::AwaitCommand | Phase::Transfer(Pipe::Out)
            )
        {
            return Err(Error::WrongPhase);
        }
        let mut packet = [0; PACKET];
        packet[..bytes.len()].copy_from_slice(bytes);
        self.out_packet = Some((packet, bytes.len()));
        Ok(())
    }

    pub fn service_out(&mut self) -> Result<(), Error> {
        let (packet, n) = self.out_packet.take().ok_or(Error::WrongPhase)?;
        self.device.bulk_out(&packet[..n])
    }

    pub fn queue_in(&mut self) -> Result<(), Error> {
        if self.in_packet.is_some() {
            return Err(Error::WrongPhase);
        }
        let mut packet = [0; PACKET];
        let status = self.device.transport.phase() == Phase::StatusReady;
        // For data, leave progress pending until the host consumes the packet.
        let n = if status {
            packet[..13].copy_from_slice(&self.device.transport.take_status()?);
            13
        } else {
            let data = self.device.next_data()?;
            packet[..data.len()].copy_from_slice(data);
            data.len()
        };
        self.in_packet = Some((packet, n, status));
        Ok(())
    }

    pub fn consume_in(&mut self, bytes: &mut [u8; PACKET]) -> Result<usize, Error> {
        let (packet, n, status) = self.in_packet.take().ok_or(Error::WrongPhase)?;
        if status {
            self.device.transport.status_sent()?;
        } else {
            self.device.complete_in(n)?;
        }
        bytes[..n].copy_from_slice(&packet[..n]);
        Ok(n)
    }

    /// Cancel both slots before applying BOT reset to the command handler.
    pub fn reset(&mut self) {
        self.in_packet = None;
        self.out_packet = None;
        self.device.reset();
    }
}
