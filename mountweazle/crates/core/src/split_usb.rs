// SPDX-License-Identifier: MIT
//! Mount mode with independent floppy and diagnostic BOT interfaces.
//! USB 2.0 §9.6, MSC BOT 1.0 §§3,5.3. Private synthetic experiments only.
//! Keep one owner through resets. The adapter serializes EP0 and completions.
use crate::{
    backup_identity::Role,
    bot::Command,
    bulk_io::{BulkIo, Channel, Reset},
    composite::{Composite, Drained, Idle, Reply},
    control::{self, Action},
    diagnostic_disk::Layout,
    native_usb::{BULK_PACKET, CDC_ONLY_CONFIG, DIAGNOSTIC_CONFIG, MASS_STORAGE},
    scsi::{self, DriveAttachment, Medium, Operation, REPLY_BYTES, Sense},
    settings::{Candidate, Diagnostics, FloppySubclass},
    transport::{Error, Transport},
};

pub const FLOPPY            : u8    = MASS_STORAGE;
pub const DIAGNOSTICS       : u8    = FLOPPY + 1;
pub const DIAGNOSTIC_IN     : u8    = 0x86;
pub const DIAGNOSTIC_OUT    : u8    = 0x07;

pub type  DiagnosticBulk            = Channel<DIAGNOSTIC_IN, DIAGNOSTIC_OUT>;

    const INTERFACE_BYTES   : usize = 9;
    const ENDPOINT_BYTES    : usize = 7;
    const FUNCTION_BYTES    : usize = INTERFACE_BYTES + 2 * ENDPOINT_BYTES;
    const FLOPPY_OFFSET     : usize = DIAGNOSTIC_CONFIG.len() - FUNCTION_BYTES;
    const CONFIG_BYTES      : usize = DIAGNOSTIC_CONFIG.len() + FUNCTION_BYTES;
    const SUBCLASS          : usize = 6;
    const BTABLE_BYTES      : usize = 8 * 8;
    const NOTIFICATION_BYTES: usize = 16;

// EP0 RX/TX, CDC RX/TX and one pair for each BOT function.
pub const SPLIT_PMA_BYTES   : usize = BTABLE_BYTES + NOTIFICATION_BYTES + 8 * BULK_PACKET as usize;
pub const FLOPPY_PMA_BYTES  : usize = SPLIT_PMA_BYTES - 2 * BULK_PACKET as usize;
pub const CDC_PMA_BYTES     : usize = FLOPPY_PMA_BYTES - 2 * BULK_PACKET as usize;

#[derive(Debug, PartialEq, Eq)]
pub enum PlanError {
    InvalidIdentity,
    InvalidMedium,
    PacketMemory,
}

/// Freeze once at a safe attach boundary. For zero drives use
/// Composite::plan_diagnostics, including its CDC-only recovery path.
pub struct Attachment {
    descriptor: [u8; CONFIG_BYTES],
    first     : Option<Role>,
    subclass  : FloppySubclass,
    drives    : [Option<DriveAttachment>; 2],
    max_lun   : u8,
    layout    : Option<Layout>,
    recovered : bool,
    letterless: bool,
}

impl Attachment {
    /// Mount recovery before enumeration when neither storage channel is usable.
    /// No media, identity or validated settings are required for the console.
    pub fn cdc_only(pma_bytes: usize) -> Result<Self, PlanError> {
        if pma_bytes < CDC_PMA_BYTES {
            return Err(PlanError::PacketMemory);
        }

        let mut descriptor = [0; CONFIG_BYTES];
        descriptor[..CDC_ONLY_CONFIG.len()].copy_from_slice(&CDC_ONLY_CONFIG);
        Ok(Self {
            descriptor,
            first     : None,
            subclass  : FloppySubclass::Scsi,
            drives    : [None; 2],
            max_lun   : 0,
            layout    : None,
            recovered : false,
            letterless: false,
        })
    }

    /// Freeze the logical drive order and reserve packet memory before enumeration.
    /// The diagnostic interface has its own bulk endpoints and LUN namespace.
    pub fn plan(
        candidate: &Candidate<'_>,
        initial  : [Option<Medium>; 2],
        disk     : [u8; 16],
        partition: [u8; 16],
        recovered: bool,
        pma_bytes: usize,
    ) -> Result<Self, PlanError> {
        let (first, max_lun) = match candidate.drives() {
            [Some(_), Some(_)] => (Role::DriveA, 1),
            [Some(_), None]    => (Role::DriveA, 0),
            // Candidate construction requires at least one configured drive.
            [None, _]          => (Role::DriveB, 0),
        };

        let mut drives = [None, None];

        for (index, drive) in candidate.drives().iter().enumerate() {
            if let Some(drive) = drive {
                drives[index] = Some(
                                    DriveAttachment::attach(drive, initial[index])
                                        .ok_or(PlanError::InvalidMedium)?,
                                );
            }
        }

        let     layout     =
            Layout::for_attach(disk, partition, candidate.diagnostics, true, recovered)
            .map_err(|_| PlanError::InvalidIdentity)?;
        let mut descriptor = [0; CONFIG_BYTES];
        descriptor[..DIAGNOSTIC_CONFIG.len()].copy_from_slice(&DIAGNOSTIC_CONFIG);

        if layout.is_some() {
            if pma_bytes < SPLIT_PMA_BYTES {
                return Err(PlanError::PacketMemory);
            }

            descriptor[2..4].copy_from_slice(&(CONFIG_BYTES as u16).to_le_bytes());
            descriptor[4] = DIAGNOSTICS + 1;
            let extra = &mut descriptor[DIAGNOSTIC_CONFIG.len()..];
            extra.copy_from_slice(&DIAGNOSTIC_CONFIG[FLOPPY_OFFSET..]);
            const ADDRESS: usize = 2;
            extra[ADDRESS]                                    = DIAGNOSTICS;
            extra[INTERFACE_BYTES + ADDRESS]                  = DIAGNOSTIC_IN;
            extra[INTERFACE_BYTES + ENDPOINT_BYTES + ADDRESS] = DIAGNOSTIC_OUT;
        } else if pma_bytes < FLOPPY_PMA_BYTES {
            return Err(PlanError::PacketMemory);
        }

        descriptor[FLOPPY_OFFSET + SUBCLASS] = candidate.floppy_subclass() as u8;
        Ok(Self {
            descriptor,
            first: Some(first),
            drives,
            subclass: candidate.floppy_subclass(),
            max_lun,
            layout,
            recovered,
            letterless: candidate.diagnostics == Diagnostics::Letterless,
        })
    }

    pub fn descriptor(&self) -> &[u8] {
        &self.descriptor[..usize::from(self.descriptor[2])]
    }

    pub fn layout(&self) -> Option<&Layout> {
        self.layout.as_ref()
    }
}

#[derive(Default, Clone, Copy)]
pub struct DiagnosticIdle {
    pub input  : bool,
    pub output : bool,
    pub storage: bool,
}

#[derive(Default)]
pub struct Split {
    primary         : Composite,
    floppy          : Transport,
    diagnostic      : Transport,
    extra           : DiagnosticBulk,
    first           : Option<Role>,
    subclass        : FloppySubclass,
    drives          : [Option<DriveAttachment>; 2],
    enabled         : bool,
    // Some(false) means a later SETUP superseded the pending status.
    diagnostic_reset: Option<bool>,
    bus_drain       : bool,
}

impl Split {
    pub fn configure(&mut self, plan: &Attachment) -> bool {
        if plan.first.is_none() {
            return self.primary.activate_cdc_only();
        }

        // A bus reset can reuse a frozen plan only if it already provides
        // the requested letterless diagnostics. Hidden and opt-in layouts
        // need a fresh plan before the one-shot request can be consumed.
        let recovered = plan.recovered || (plan.letterless && self.recovery_due());

        if !self.primary.activate_storage(plan.max_lun, recovered) {
            return false;
        }

        self.first    = plan.first;
        self.drives   = plan.drives;
        self.subclass = plan.subclass;
        self.enabled  = plan.layout.is_some();

        // The bus drain always retires both channels before allowing activation.
        if self.enabled {
            assert!(self.extra.configure());
        }

        true
    }

    pub fn recovery_due(&self) -> bool {
        self.primary.attach_recovery_pending()
    }

    pub fn floppy_io(&mut self) -> Option<(&mut BulkIo, &mut Transport)> {
        Some((self.primary.bulk()?, &mut self.floppy))
    }

    /// Keep the diagnostic banks unavailable during either a bus drain or their class reset.
    pub fn diagnostic_io(&mut self) -> Option<(&mut DiagnosticBulk, &mut Transport)> {
        (self.enabled && !self.bus_drain && self.diagnostic_reset.is_none())
            .then_some((&mut self.extra, &mut self.diagnostic))
    }

    /// Route by interface before interpreting an interface-local LUN.
    pub fn command<'a>(
        &mut self,
        interface: u8,
        wrapper  : &'a [u8],
    ) -> Result<(Role, Command<'a>), Error> {
        let (role, mut command) = match interface {
            FLOPPY => {
                let first   = self.first.ok_or(Error::WrongPhase)?;
                let command = self.primary.command(&mut self.floppy, wrapper)?;

                let role = if command.lun == 0 {
                    first
                } else {
                    Role::DriveB
                };

                (role, command)
            }

            DIAGNOSTICS => {
                let (_, transport) = self.diagnostic_io().ok_or(Error::WrongPhase)?;
                (Role::Diagnostics, transport.command(wrapper, 0)?)
            }

            _ => return Err(Error::WrongPhase),
        };

        // Both scheduled and read-only callers need the same Windows
        // REQUEST SENSE handling. Preserve UFI and mutating CDBs verbatim.
        if role == Role::Diagnostics || self.subclass == FloppySubclass::Scsi {
            command.cdb = scsi::transparent_cdb(command.cdb);
        }

        Ok((role, command))
    }

    /// Decode once and select the read-only planner from the frozen interface.
    /// The media array is indexed by logical drive, never by local LUN.
    /// The caller handles BOT phase and sense completion for this role.
    pub fn prepare(
        &mut self,
        interface: u8,
        wrapper  : &[u8],
        media    : [Medium; 2],
        sense    : [Sense; 3],
        reply    : &mut [u8; REPLY_BYTES],
    ) -> Result<(Role, Result<Operation, Sense>), Error> {
        reply.fill(0);
        let (role, command) = self.command(interface, wrapper)?;

        if role == Role::Diagnostics {
            return Ok((
                role,
                scsi::prepare_read_only(command.cdb, sense[2], Medium::Diagnostic, reply),
            ));
        }

        let index = usize::from(role == Role::DriveB);

        let result = match self.subclass {
            FloppySubclass::Scsi => self.drives[index]
                .as_ref()
                .ok_or(Error::WrongPhase)?
                .prepare(&command, sense[index], media[index], reply),

            FloppySubclass::Ufi => {
                scsi::prepare_attached_ufi(command.cdb, sense[index], media[index], reply)
            }
        };

        Ok((role, result))
    }

    /// Retire both storage observations when another EP0 handler owns
    /// the new request. Do not consume a CDC payload on its behalf.
    pub fn supersede_setup(&mut self) {
        self.primary.new_setup();
        self.cancel_diagnostic_status();
    }

    fn cancel_diagnostic_status(&mut self) {
        self.extra.cancel_clear();

        if let Some(due) = self.diagnostic_reset.as_mut() {
            *due = false;
        }
    }

    /// Dispatch every SETUP here, including standard requests. CancelStorage
    /// applies only to the addressed interface. EP0 status is shared.
    pub fn setup(&mut self, setup: [u8; 8]) -> Reply {
        self.cancel_diagnostic_status();
        let primary = self.primary.setup(setup);

        if !self.enabled || self.bus_drain {
            return primary;
        }

        match control::dispatch(setup, DIAGNOSTICS, 0) {
            Action::ReplyMaxLun(limit) => Reply::MaxLun(limit),

            Action::Reset => {
                self.extra.begin_reset(Reset::Class);
                self.diagnostic_reset = Some(true);
                Reply::CancelStorage
            }

            _ => primary,
        }
    }

    pub fn bus_reset(&mut self) {
        self.primary.bus_reset();
        self.extra.begin_reset(Reset::Bus);
        self.diagnostic_reset = None;
        self.bus_drain        = true;
    }

    /// During a bus reset poll only drain_primary. For class resets poll
    /// each addressed interface independently, even after SETUP supersession.
    pub fn drain_primary(&mut self, idle: Idle, extra: DiagnosticIdle) -> Option<Drained> {
        if self.bus_drain && self.enabled && !(extra.input && extra.output && extra.storage) {
            return None;
        }

        let result = self.primary.drain(&mut self.floppy, idle)?;

        if self.bus_drain {
            self.extra.drain(&mut self.diagnostic, true, true, true);
            self.first     = None;
            self.drives    = [None, None];
            self.enabled   = false;
            self.bus_drain = false;
        }

        Some(result)
    }

    pub fn drain_diagnostics(&mut self, idle: DiagnosticIdle) -> Option<Drained> {
        let due = self.diagnostic_reset?;
        self.extra
            .drain(&mut self.diagnostic, idle.output, idle.input, idle.storage)?;
        self.diagnostic_reset = None;
        Some(if due {
            Drained::AckClassReset
        } else {
            Drained::Superseded
        })
    }
}

impl crate::foreground::ConsoleOwner for Split {
    fn console(&mut self) -> Option<&mut crate::native_usb::DiagnosticIo> {
        self.primary.diagnostics()
    }
}

impl Split {
    pub fn coding_out(
        &mut self,
        ticket: crate::composite::CodingTicket,
        bytes : &[u8],
    ) -> Option<Reply> {
        self.primary.coding_out(ticket, bytes)
    }

    pub fn serial_state(
        &mut self,
    ) -> Option<(
        crate::completion::Ticket<{ crate::native_usb::CDC_NOTIFY }>,
        [u8; crate::native_usb::SERIAL_STATE_BYTES],
    )> {
        self.primary.serial_state()
    }

    pub fn notified(
        &mut self,
        ticket        : crate::completion::Ticket<{ crate::native_usb::CDC_NOTIFY }>,
        idle_and_acked: bool,
    ) -> bool {
        self.primary.notified(ticket, idle_and_acked)
    }
}

impl Attachment {
    /// Construct one disposable complete-transfer simulator for a configured
    /// floppy LUN. Keep the object across commands. Diagnostics never use it.
    pub fn ram_floppy<'a>(
        &self,
        lun      : u8,
        medium   : Medium,
        protected: bool,
        slots    : &'a mut [scsi::floppy::Sector],
    ) -> Result<scsi::floppy::RamFloppy<'a>, Sense> {
        if self.first.is_none() || lun > self.max_lun {
            return Err(Sense::BAD_FIELD);
        }

        let drive = usize::from(self.first == Some(Role::DriveB)) + usize::from(lun);
        scsi::floppy::RamFloppy::new(
            self.subclass,
            self.drives[drive].ok_or(Sense::BAD_FIELD)?,
            lun,
            medium,
            protected,
            slots,
        )
    }
}
