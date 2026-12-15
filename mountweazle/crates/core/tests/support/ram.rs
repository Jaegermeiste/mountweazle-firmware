// SPDX-License-Identifier: MIT
//! Synchronous packet endpoints. A successful IN call includes its completion.
use mountweazle_core::{
    completion::{Slot, Ticket},
    diagnostic_disk::Layout,
    native_usb::{BOT_IN, BOT_OUT, BULK_PACKET},
    scsi::{self, Medium, Operation, Sense},
};
const CAPACITY: usize = 1024;
use mountweazle_core::{
    bot::HostTransfer,
    diagnostic_fat::{SECTORS, Volume},
    diagnostic_store::{self, Bank},
    transport::{Error, Phase, Pipe, Transport},
};

pub const PACKET: usize = BULK_PACKET as usize;

// Serialized host-only NOR checkpoint backend. A torn target is retained for
// cold recovery. Physical durability and latency need an MCU backend.
struct StagingStore {
    controller: Slot<0>,
    banks: [Bank; 2],
    generation: Option<u32>,
    cut: Option<usize>,
}
impl StagingStore {
    fn new() -> Self {
        Self {
            controller: Slot::default(),
            banks: [[[0xff; mountweazle_core::record::PAGE_BYTES]; 3]; 2],
            generation: None,
            cut: None,
        }
    }
    fn save(&mut self, volume: &Volume<'_>) -> bool {
        let mut prepared = [[0xff; mountweazle_core::record::PAGE_BYTES]; 3];
        use mountweazle_core::persistence::{Commit, Progress};
        let Ok(plan) = diagnostic_store::replacement(
            volume,
            self.banks.each_ref(),
            self.generation,
            &mut prepared,
        ) else {
            return false;
        };
        let (i, g) = (plan.index, plan.generation);
        let Ok((mut tx, body)) = Commit::begin(&mut self.controller, plan) else {
            return false;
        };
        const END: usize = size_of::<Bank>();
        const MARKER: usize = END - mountweazle_core::record::MARKER_BYTES;
        let limit = self.cut.take().unwrap_or(END).min(END);
        let dest = &mut self.banks[i];
        dest.fill([0xff; mountweazle_core::record::PAGE_BYTES]);
        for offset in 0..limit.min(MARKER) {
            dest.as_flattened_mut()[offset] = tx.plan().prepared()[offset];
        }
        let result = if limit < MARKER {
            Err(())
        } else {
            Ok(dest.as_flattened())
        };
        let Progress::ProgramMarker(marker) = tx.observe(body, i, Some(result)) else {
            return false;
        };
        dest.as_flattened_mut()[MARKER..limit].fill(0);
        if tx.observe(marker, i, Some(Ok(dest.as_flattened()))) != Progress::Verified {
            return false;
        }
        self.generation = Some(g);
        true
    }
}
pub struct Device<'a> {
    pub transport: Transport,
    medium: [u8; CAPACITY],
    diagnostic: Option<Volume<'a>>,
    store: Option<Box<StagingStore>>,
    staged: Vec<u8>,
    read_buffer: [u8; 512],
    reply: [u8; 36],
    operation: Operation,
    offset: usize,
    sense: [Sense; 3],
    selected: usize,
    serials: Option<[scsi::UnitSerial; 3]>,
    ufi: Option<Medium>,
    max_lun: u8,
    layout: Option<Layout>,
}

impl Default for Device<'_> {
    fn default() -> Self {
        Self {
            transport: Transport::default(),
            medium: [0; CAPACITY],
            diagnostic: None,
            store: None,
            staged: vec![0; CAPACITY],
            read_buffer: [0; 512],
            reply: [0; 36],
            operation: Operation::Ready,
            offset: 0,
            sense: [Sense::default(); 3],
            selected: 0,
            serials: None,
            ufi: None,
            max_lun: 0,
            layout: None,
        }
    }
}

impl Device<'_> {
    fn selected_medium(&self) -> Medium {
        if let Some(medium) = self.ufi {
            return medium;
        }
        match self.selected {
            1 => Medium::Synthetic1440,
            2 => Medium::Synthetic720,
            _ if self.diagnostic.is_some() => Medium::Diagnostic,
            _ => Medium::Scratch,
        }
    }
    /// Deliver one bulk OUT packet. Once in the data phase, even a packet
    /// beginning with a CBW signature is ordinary data.
    pub fn bulk_out(&mut self, packet: &[u8]) -> Result<(), Error> {
        if packet.len() > PACKET {
            return Err(Error::InvalidCount);
        }
        match self.transport.phase() {
            Phase::AwaitCommand => {
                let cmd = self.transport.command(packet, self.max_lun)?;
                self.selected = usize::from(cmd.lun);
                let planned = if let Some(medium) = self.ufi {
                    scsi::prepare_ufi_read(
                        cmd.cdb,
                        self.sense[self.selected],
                        medium,
                        &mut self.reply,
                    )
                } else if let Some(ids) = &self.serials
                    && matches!(cmd.cdb, [0x12, 1, ..])
                {
                    ids[self.selected].inquiry(cmd.cdb, &mut self.reply)
                } else {
                    scsi::prepare(
                        cmd.cdb,
                        self.sense[self.selected],
                        self.selected_medium(),
                        &mut self.reply,
                    )
                };
                let planned = planned.and_then(|op| {
                    if let Operation::Write { start, bytes } = op
                        && self.diagnostic.is_some()
                    {
                        let first = Layout::partition_lba((start / 512) as u32)
                            .map_err(|_| Sense::PROTECTED)?;
                        Layout::partition_lba(((start + bytes - 1) / 512) as u32)
                            .map_err(|_| Sense::PROTECTED)?;
                        return Ok(Operation::Write {
                            start: first as usize * 512,
                            bytes,
                        });
                    }
                    Ok(op)
                });
                self.offset = 0;
                let intent = planned
                    .as_ref()
                    .map_or(HostTransfer::None, Operation::transfer);
                self.transport.plan(intent)?;
                if matches!(self.transport.phase(), Phase::Execute | Phase::Transfer(_)) {
                    match planned {
                        Ok(op) => {
                            if self.ufi.is_some() && !matches!(op, Operation::Sense(_)) {
                                self.sense[self.selected] = Sense::default();
                            }
                            self.operation = op;
                            if self.transport.phase() == Phase::Execute {
                                self.transport.finish(true)?;
                            }
                        }
                        Err(sense) => {
                            self.sense[self.selected] = sense;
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
            if let Some(volume) = &mut self.diagnostic {
                let sectors = self.staged[..bytes].as_chunks::<512>().0;
                for (i, sector) in sectors.iter().enumerate() {
                    if volume
                        .check_write((start / 512 + i) as u32, sector)
                        .is_err()
                    {
                        self.sense[self.selected] = Sense::PROTECTED;
                        self.transport.finish(false)?;
                        return Ok(());
                    }
                }
                for (i, sector) in sectors.iter().enumerate() {
                    volume
                        .write((start / 512 + i) as u32, sector)
                        .expect("preflighted");
                }
                if let Some(store) = &mut self.store
                    && !store.save(volume)
                {
                    // Fail the SCSI command and rebuild from the surviving bank.
                    volume.regenerate();
                    if let Ok(g) = diagnostic_store::restore(volume, store.banks.each_ref()) {
                        store.generation = g;
                    }
                    self.sense[self.selected] = Sense::WRITE_ERROR;
                    self.transport.finish(false)?;
                    return Ok(());
                }
            } else {
                self.medium[start..start + bytes].copy_from_slice(&self.staged[..bytes]);
            }
            self.transport.progress(Pipe::Out, bytes as u32)?;
            self.transport.finish(true)?;
        } else if packet.len() < PACKET {
            // Partial staged bytes were never processed by the scratch LUN.
            self.sense[self.selected] = Sense::ABORTED;
            self.transport.finish(false)?;
        }
        Ok(())
    }

    fn next_data(&mut self) -> Result<&[u8], Error> {
        if self.transport.phase() != Phase::Transfer(Pipe::In) {
            return Err(Error::WrongPhase);
        }
        let data = match self.operation {
            Operation::Reply(n) | Operation::Sense(n) => &self.reply[..n],
            Operation::Read { start, bytes } => {
                let absolute = start + self.offset;
                let medium = self.selected_medium();
                if medium.floppy() {
                    medium
                        .synthetic_sector((absolute / 512) as u32, &mut self.read_buffer)
                        .map_err(|_| Error::InvalidCount)?;
                    let at = absolute % 512;
                    return Ok(&self.read_buffer[at..at + PACKET.min(bytes - self.offset)]);
                }
                if let Some(volume) = &self.diagnostic {
                    self.layout
                        .as_ref()
                        .unwrap()
                        .read(volume, (absolute / 512) as u32, &mut self.read_buffer)
                        .map_err(|_| Error::InvalidCount)?;
                    let at = absolute % 512;
                    return Ok(&self.read_buffer[at..at + PACKET.min(bytes - self.offset)]);
                }
                &self.medium[start..start + bytes]
            }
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
            if self.ufi.is_none() && matches!(self.operation, Operation::Sense(_)) {
                self.sense[self.selected] = Sense::default();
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
pub struct Endpoints<'a> {
    pub device: Device<'a>,
    rx: Slot<BOT_OUT>,
    tx: Slot<BOT_IN>,
    out_packet: Option<([u8; PACKET], usize, Ticket<BOT_OUT>)>,
    in_packet: Option<([u8; PACKET], usize, bool, Ticket<BOT_IN>)>,
}

impl<'a> Endpoints<'a> {
    pub fn ufi(medium: Medium) -> Self {
        assert!(medium.floppy());
        let mut ep = Self::default();
        ep.device.ufi = Some(medium);
        ep
    }
    pub fn diagnostic(
        status: &'static [u8],
        active: &'static [u8],
        workspace: &'a mut mountweazle_core::diagnostic_fat::Workspace,
    ) -> Self {
        let mut ep = Self::default();
        ep.device.diagnostic = Some(Volume::new(status, active, workspace).unwrap());
        ep.device.layout = Some(Layout::new([1; 16], [2; 16], false).unwrap());
        ep.device.store = Some(Box::new(StagingStore::new()));
        ep.device.staged = vec![0; SECTORS as usize * 512];
        ep
    }
    pub fn identify_synthetic_luns(&mut self, uid: [u32; 3]) -> Option<()> {
        use mountweazle_core::{backup_identity::Role::*, scsi::UnitSerial};
        self.device.serials = Some([
            UnitSerial::new(Diagnostics, uid)?,
            UnitSerial::new(DriveA, uid)?,
            UnitSerial::new(DriveB, uid)?,
        ]);
        Some(())
    }
    pub fn enable_synthetic_luns(&mut self) {
        self.device.max_lun = 2;
    }
    pub fn cut_next_checkpoint(&mut self, after_bytes: usize) {
        self.device.store.as_mut().unwrap().cut = Some(after_bytes);
    }

    /// The configured scratch interface is number two and exposes LUN zero.
    pub fn control(&mut self, setup: [u8; 8]) -> mountweazle_core::control::Action {
        use mountweazle_core::control::{Action, dispatch};
        let action = dispatch(
            setup,
            mountweazle_core::native_usb::MASS_STORAGE,
            self.device.max_lun,
        );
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

    pub fn queue_out(&mut self, bytes: &[u8]) -> Result<Ticket<BOT_OUT>, Error> {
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
        let ticket = self.rx.submit().ok_or(Error::WrongPhase)?;
        self.out_packet = Some((packet, bytes.len(), ticket));
        Ok(ticket)
    }

    pub fn service_out(&mut self) -> Result<(), Error> {
        self.finish_out(self.out_packet.as_ref().ok_or(Error::WrongPhase)?.2)
    }

    pub fn finish_out(&mut self, ticket: Ticket<BOT_OUT>) -> Result<(), Error> {
        if !self.rx.complete(ticket, true) {
            return Err(Error::WrongPhase);
        }
        let (packet, n, _) = self.out_packet.take().ok_or(Error::WrongPhase)?;
        self.device.bulk_out(&packet[..n])
    }

    pub fn queue_in(&mut self) -> Result<Ticket<BOT_IN>, Error> {
        if !self.tx.available() || self.in_packet.is_some() {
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
        let ticket = self.tx.submit().ok_or(Error::WrongPhase)?;
        self.in_packet = Some((packet, n, status, ticket));
        Ok(ticket)
    }

    pub fn consume_in(&mut self, bytes: &mut [u8; PACKET]) -> Result<usize, Error> {
        self.finish_in(self.in_packet.as_ref().ok_or(Error::WrongPhase)?.3, bytes)
    }

    pub fn finish_in(
        &mut self,
        ticket: Ticket<BOT_IN>,
        bytes: &mut [u8; PACKET],
    ) -> Result<usize, Error> {
        if !self.tx.complete(ticket, true) {
            return Err(Error::WrongPhase);
        }
        let (packet, n, status, _) = self.in_packet.take().ok_or(Error::WrongPhase)?;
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
        self.begin_reset();
        assert!(self.drain_reset(true));
    }

    pub fn begin_reset(&mut self) {
        self.tx.cancel();
        self.rx.cancel();
    }

    pub fn drain_reset(&mut self, both_idle: bool) -> bool {
        if !self.tx.drain(both_idle) || !self.rx.drain(both_idle) {
            return false;
        }
        self.in_packet = None;
        self.out_packet = None;
        self.device.reset();
        true
    }
}
