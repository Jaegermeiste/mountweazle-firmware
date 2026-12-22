// SPDX-License-Identifier: MIT
//! Synchronous packet endpoints. A successful IN call includes its completion.
use mountweazle_core::{
    completion::{Slot, Ticket},
    composite::{Composite, Drained, Idle, Reply},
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
    banks     : [Bank; 2],
    generation: Option<u32>,
    cut       : Option<usize>,
}

impl StagingStore {
    fn new() -> Self {
        Self {
            controller: Slot::default(),
            banks     : [[[0xff; mountweazle_core::record::PAGE_BYTES]; 3]; 2],
            generation: None,
            cut       : None,
        }
    }

    fn save(&mut self, volume: &Volume<'_>) -> bool {
        let mut prepared = [[0xff; mountweazle_core::record::PAGE_BYTES]; 3];
        use mountweazle_core::persistence::{Commit, Progress};
        let Ok(plan)                 = diagnostic_store::replacement(
            volume,
            self.banks.each_ref(),
            self.generation,
            &mut prepared,
        ) else {
            return false;
        };
        let (bank_index, generation) = (plan.index, plan.generation);
        let Ok((mut tx, body))       = Commit::begin(&mut self.controller, plan) else {
            return false;
        };
        const END   : usize = size_of::<Bank>();
        const MARKER: usize = END - mountweazle_core::record::MARKER_BYTES;
        let limit =  self.cut.take().unwrap_or(END).min(END);
        let dest  = &mut self.banks[bank_index];
        dest.fill([0xff; mountweazle_core::record::PAGE_BYTES]);

        for offset in 0..limit.min(MARKER) {
            dest.as_flattened_mut()[offset] = tx.plan().prepared()[offset];
        }

        let result = if limit < MARKER {
            Err(())
        } else {
            Ok(dest.as_flattened())
        };

        let Progress::ProgramMarker(marker) = tx.observe(body, bank_index, Some(result)) else {
            return false;
        };
        dest.as_flattened_mut()[MARKER..limit].fill(0);

        if tx.observe(marker, bank_index, Some(Ok(dest.as_flattened()))) != Progress::Verified {
            return false;
        }

        self.generation = Some(generation);
        true
    }
}
use mountweazle_core::{journal_pools::JournalPools, record::PAGE_BYTES, telemetry::ControllerLog};
use std::num::NonZeroU32;

// Host profile matches the two reserved and four routine pages in the M1 probe.
type Log = ControllerLog<2, 4, 8, PAGE_BYTES>;

pub struct Device<'a> {
    pub transport   : Transport,
    pub log         : Log,
        medium      : [u8; CAPACITY],
        diagnostic  : Option<Volume<'a>>,
        store       : Option<Box<StagingStore>>,
        staged      : Vec<u8>,
        read_buffer : [u8; 512],
        reply       : [u8; scsi::REPLY_BYTES],
        operation   : Operation,
        offset      : usize,
        sense       : [Sense; 3],
        wire_to_slot: [usize; 3],
        selected    : usize,
        serials     : Option<[scsi::UnitSerial; 3]>,
        ufi         : Option<Medium>,
        layout      : Option<Layout>,
}

impl Default for Device<'_> {
    fn default() -> Self {
        Self {
            transport   : Transport::default(),
            log         : Log::new(
                1,
                JournalPools::new(NonZeroU32::new(3).unwrap(), 1).unwrap(),
            ),
            medium      : [0; CAPACITY],
            diagnostic  : None,
            store       : None,
            staged      : vec![0; CAPACITY],
            read_buffer : [0; 512],
            reply       : [0; mountweazle_core::scsi::REPLY_BYTES],
            operation   : Operation::Ready,
            offset      : 0,
            sense       : [Sense::default(); 3],
            wire_to_slot: [0, 1, 2],
            selected    : 0,
            serials     : None,
            ufi         : None,
            layout      : None,
        }
    }
}

impl Device<'_> {
    fn selected_medium(&self) -> Medium {
        if let Some(medium) = self.ufi {
            return medium;
        }

        match self.selected {
            1                              => Medium::Synthetic1440,
            2                              => Medium::Synthetic720,
            _ if self.diagnostic.is_some() => Medium::Diagnostic,
            _                              => Medium::Scratch,
        }
    }

    /// Deliver one bulk OUT packet. Once in the data phase, even a packet
    /// beginning with a CBW signature is ordinary data.
    fn bulk_out(&mut self, owner: &Composite, packet: &[u8]) -> Result<(), Error> {
        if packet.len() > PACKET {
            return Err(Error::InvalidCount);
        }

        match self.transport.phase() {
            Phase::AwaitCommand => {
                let cmd = self.log.command(owner, &mut self.transport, packet)?;
                self.selected = self.wire_to_slot[usize::from(cmd.lun)];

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
                        scsi::floppy_capacity_cdb(&cmd, self.selected_medium()),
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
                            self.log.check_condition(sense);
                            self.sense[self.selected] = sense;
                            self.transport.finish(false)?;
                        }
                    }
                }

                Ok(())
            }

            Phase::Transfer(Pipe::Out) => self.write_packet(packet),
            _                          => Err(Error::WrongPhase),
        }
    }

    fn write_packet(&mut self, packet: &[u8]) -> Result<(), Error> {
        let Operation::Write { start, bytes } = self.operation else {
            return Err(Error::WrongPhase);
        };
        let remaining                         = bytes - self.offset;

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
                        self.log.check_condition(Sense::PROTECTED);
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

                    match diagnostic_store::restore(volume, store.banks.each_ref()) {
                        Ok(generation) => store.generation = generation,
                        Err(_) => self.log.emit(mountweazle_core::events::Kind::StagingLost),
                    }

                    self.log.check_condition(Sense::WRITE_ERROR);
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
            self.log.check_condition(Sense::ABORTED);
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
            Operation::Reply(byte_count) | Operation::Sense(byte_count) => {
                &self.reply[..byte_count]
            }

            Operation::Read { start, bytes } => {
                let absolute = start + self.offset;
                let medium   = self.selected_medium();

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
        self.offset += size;

        let total = match self.operation {
            Operation::Reply(byte_count)
            | Operation::Sense(byte_count)
            | Operation::Read {
                bytes: byte_count, ..
            } => byte_count,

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
        self.offset    = 0;
        self.staged.fill(0);
    }
}

/// One shared packet and simulated completion events. Only the host's ACK of
/// a queued CSW may advance the transport to the next command.
pub struct Endpoints<'a> {
    pub device    : Device<'a>,
    pub io        : Composite,
        queued_out: Option<Ticket<BOT_OUT>>,
        queued_in : Option<Ticket<BOT_IN>>,
}

impl Default for Endpoints<'_> {
    fn default() -> Self {
        let mut io     = Composite::default();
        let mut device = Device::default();
        assert!(device.log.configure(&mut io, 0));
        Self {
            device,
            io,
            queued_out: None,
            queued_in : None,
        }
    }
}

impl<'a> Endpoints<'a> {
    pub fn ufi(medium: Medium) -> Self {
        assert!(medium.floppy());
        let mut ep = Self::default();
        ep.device.ufi = Some(medium);
        ep
    }

    pub fn diagnostic(
        status   : &'static [u8],
        active   : &'static [u8],
        workspace: &'a mut mountweazle_core::diagnostic_fat::Workspace,
    ) -> Self {
        Self::with_reports(status, active, Default::default(), workspace)
    }

    pub fn with_reports(
        status   : &'a [u8],
        active   : &'a [u8],
        reports  : mountweazle_core::diagnostic_fat::Reports<'a>,
        workspace: &'a mut mountweazle_core::diagnostic_fat::Workspace,
    ) -> Self {
        let mut ep = Self::default();
        ep.device.diagnostic =
            Some(Volume::with_reports(status, active, reports, workspace).unwrap());
        ep.device.layout = Some(Layout::new([1; 16], [2; 16], false).unwrap());
        ep.device.store  = Some(Box::new(StagingStore::new()));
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
        use mountweazle_core::backup_identity::Role::*;
        self.configure_roles(&[Diagnostics, DriveA, DriveB]);
    }

    /// Wire LUNs are contiguous. Keep sense, serial and geometry indexed
    /// together in fixed backing slots when the enumeration order changes.
    pub fn configure_roles(&mut self, roles: &[mountweazle_core::backup_identity::Role]) {
        use mountweazle_core::backup_identity::Role::*;
        assert!(self.device.diagnostic.is_some());
        assert!((1..=self.device.wire_to_slot.len()).contains(&roles.len()));
        // Only a fresh fixture can change topology. Simulate deconfiguration.
        assert_eq!(self.device.transport.phase(), Phase::AwaitCommand);
        assert!(self.queued_in.is_none() && self.queued_out.is_none());
        self.io.bus_reset();
        let idle = Idle {
            ep0       : true,
            bulk_out  : true,
            bulk_in   : true,
            storage   : true,
            cdc_in    : true,
            cdc_out   : true,
            cdc_notify: true,
        };
        assert_eq!(
            self.device
                .log
                .drain(&mut self.io, &mut self.device.transport, idle),
            Some(Drained::Unconfigured)
        );

        for (lun, role) in roles.iter().enumerate() {
            assert!(!roles[..lun].contains(role));

            self.device.wire_to_slot[lun] = match role {
                Diagnostics => 0,
                DriveA      => 1,
                DriveB      => 2,
            };
        }

        assert!(
            self.device
                .log
                .configure(&mut self.io, (roles.len() - 1) as u8)
        );
    }

    pub fn cut_next_checkpoint(&mut self, after_bytes: usize) {
        self.device.store.as_mut().unwrap().cut = Some(after_bytes);
    }

    pub fn control(&mut self, setup: [u8; 8]) -> Reply {
        let action = self.device.log.setup(&mut self.io, setup);

        if action == Reply::CancelStorage {
            assert_eq!(self.drain_reset(true), Some(Drained::AckClassReset));
            return Reply::Ack;
        }

        action
    }

    pub fn clear_halt(&mut self, pipe: Pipe) -> Result<(), Error> {
        let address = match pipe {
            Pipe::In  => BOT_IN,
            Pipe::Out => BOT_OUT,
        };

        let setup = [2, 1, 0, 0, address, 0, 0, 0];
        self.io.new_setup();
        let ticket = self
                         .io
                         .bulk()
                         .ok_or(Error::WrongPhase)?
                         .begin_clear(&self.device.transport, setup)?;
        self.io.bulk().ok_or(Error::WrongPhase)?.finish_clear(
            &mut self.device.transport,
            ticket,
            true,
            true,
        )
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
        let ticket = self
                         .io
                         .bulk()
                         .ok_or(Error::WrongPhase)?
                         .queue_out(&self.device.transport, bytes)?;
        self.queued_out = Some(ticket);
        Ok(ticket)
    }

    pub fn service_out(&mut self) -> Result<(), Error> {
        self.finish_out(self.queued_out.ok_or(Error::WrongPhase)?)
    }

    pub fn finish_out(&mut self, ticket: Ticket<BOT_OUT>) -> Result<(), Error> {
        let (data, byte_count) = self
                                     .io
                                     .bulk()
                                     .ok_or(Error::WrongPhase)?
                                     .take_out(ticket, true)?;
        self.queued_out = None;
        self.device.bulk_out(&self.io, &data[..byte_count])
    }

    pub fn queue_in(&mut self) -> Result<Ticket<BOT_IN>, Error> {
        if self.queued_in.is_some() {
            return Err(Error::WrongPhase);
        }

        let mut bytes = [0; PACKET];
        let mut len   = 0;

        if self.device.transport.phase() != Phase::StatusReady {
            let data = self.device.next_data()?;
            len = data.len();
            bytes[..len].copy_from_slice(data);
        }

        let ticket = self
                         .io
                         .bulk()
                         .ok_or(Error::WrongPhase)?
                         .queue_in(&mut self.device.transport, &bytes[..len])?;
        self.queued_in = Some(ticket);
        Ok(ticket)
    }

    pub fn consume_in(&mut self, bytes: &mut [u8; PACKET]) -> Result<usize, Error> {
        self.finish_in(self.queued_in.ok_or(Error::WrongPhase)?, bytes)
    }

    pub fn finish_in(
        &mut self,
        ticket: Ticket<BOT_IN>,
        bytes : &mut [u8; PACKET],
    ) -> Result<usize, Error> {
        let data       = self
                             .io
                             .bulk()
                             .ok_or(Error::WrongPhase)?
                             .transmit(ticket)
                             .ok_or(Error::WrongPhase)?;
        let byte_count = data.len();
        bytes[..byte_count].copy_from_slice(data);
        let completed = self.io.bulk().ok_or(Error::WrongPhase)?.sent(
                            &mut self.device.transport,
                            ticket,
                            true,
                        )?;
        self.queued_in = None;

        if let Some(size) = completed {
            self.device.complete_in(size)?;
        }

        Ok(byte_count)
    }

    pub fn reset(&mut self) {
        self.begin_reset();
        assert_eq!(self.drain_reset(true), Some(Drained::AckClassReset));
    }

    pub fn begin_reset(&mut self) {
        assert_eq!(
            self.device
                .log
                .setup(&mut self.io, [0x21, 0xff, 0, 0, 2, 0, 0, 0]),
            Reply::CancelStorage
        );
    }

    pub fn drain_reset(&mut self, both_idle: bool) -> Option<Drained> {
        let idle = Idle {
            bulk_in : both_idle,
            bulk_out: both_idle,
            storage : true,
            ..Idle::default()
        };
        // Storage retirement is independent of which request owns EP0 status.
        let result = self
                         .device
                         .log
                         .drain(&mut self.io, &mut self.device.transport, idle)?;
        self.queued_in  = None;
        self.queued_out = None;
        self.device.reset();
        Some(result)
    }
}

impl Endpoints<'_> {
    /// Readback of the simulated NOR only, independent of the live FAT cache.
    pub fn committed_banks(&self) -> [&Bank; 2] {
        self.device.store.as_ref().unwrap().banks.each_ref()
    }
}
