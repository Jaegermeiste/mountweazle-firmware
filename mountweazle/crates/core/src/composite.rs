// SPDX-License-Identifier: MIT
//! Foreground class routing for configuration C. USB 2.0 §§9.1, 9.3,
//! USB MSC BOT 1.0 §3. The EP0 owner serializes SETUP, status and reset.
//! No device descriptor, hardware access or storage backend here.
use crate::{
    bulk_io::{BulkIo, Reset},
    completion::{Slot, Ticket},
    control::{self, Action},
    native_usb::{
        CDC_NOTIFY, DiagnosticIo, LineCoding, MASS_STORAGE, PortReply, SERIAL_STATE_BYTES,
        SET_LINE_CODING_SETUP,
    },
    transport::Transport,
};

const EP0: u8 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodingTicket(Ticket<EP0>);

#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Unhandled,
    Stall,
    Ack,
    MaxLun(u8),
    LineCoding(LineCoding),
    ReceiveCoding(CodingTicket),
    /// Stop storage work and defer the status stage until drain completes.
    CancelStorage,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Drained {
    /// Queue status now while still serialized against new SETUP and reset.
    AckClassReset,
    /// The reset completed but another SETUP owns EP0.
    Superseded,
    Unconfigured,
}

#[derive(Default)]
enum State {
    #[default]
    Offline,
    CdcOnly,
    Active,
    ClassDrain {
        status_due: bool,
    },
    BusDrain,
}

/// A single, current observation. Include the notification endpoint in CDC.
#[derive(Default, Clone, Copy)]
pub struct Idle {
    pub ep0       : bool,
    pub bulk_out  : bool,
    pub bulk_in   : bool,
    pub storage   : bool,
    pub cdc_out   : bool,
    pub cdc_in    : bool,
    pub cdc_notify: bool,
}

/// Keep this object and the associated transport across reconfiguration so
/// delayed callbacks cannot reuse ticket values from the previous session.
#[derive(Default)]
pub struct Composite {
    state       : State,
    coding      : Slot<EP0>,
    notify      : Slot<CDC_NOTIFY>,
    max_lun     : u8,
    bulk        : BulkIo,
    port        : DiagnosticIo,
    recovery_due: bool,
}

impl Composite {
    /// Consume exactly once after every producer is idle. The owner must
    /// apply the override to Layout::for_attach before accepting configuration.
    pub fn take_attach_recovery(&mut self) -> bool {
        matches!(self.state, State::Offline) && core::mem::take(&mut self.recovery_due)
    }

    /// Once per accepted configuration after bank initialization. Use zero
    /// for diagnostics alone. A topology change needs a full drain first.
    pub fn configure(&mut self, max_lun: u8) -> bool {
        self.activate_storage(max_lun, false)
    }

    pub(crate) fn activate_storage(&mut self, max_lun: u8, recovered: bool) -> bool {
        if     !matches!(self.state, State::Offline)
            ||  self.recovery_due != recovered
            ||  max_lun           >  crate::bot::MAX_LUN
            || !self.bulk.configure()
        {
            return false;
        }

        self.recovery_due = false;
        self.max_lun      = max_lun;
        self.state        = State::Active;
        true
    }

    /// Use the same inclusive LUN limit for GET MAX LUN and CBW decoding.
    pub fn command<'a>(
        &self,
        transport: &mut Transport,
        wrapper  : &'a [u8],
    ) -> Result<crate::bot::Command<'a>, crate::transport::Error> {
        if !matches!(self.state, State::Active) {
            return Err(crate::transport::Error::WrongPhase);
        }

        transport.command(wrapper, self.max_lun)
    }

    /// For serialized data and clear completions. Configuration, class and
    /// bus reset must always be driven through the composite owner.
    pub fn bulk(&mut self) -> Option<&mut BulkIo> {
        matches!(self.state, State::Active).then_some(&mut self.bulk)
    }

    pub fn diagnostics(&mut self) -> Option<&mut DiagnosticIo> {
        matches!(
            self.state,
            State::CdcOnly | State::Active | State::ClassDrain { .. }
        )
        .then_some(&mut self.port)
    }

    /// On explicit demand when the interrupt bank can accept a packet.
    /// The caller retains the ticket across retries until ACK or bus reset.
    pub fn serial_state(&mut self) -> Option<(Ticket<CDC_NOTIFY>, [u8; SERIAL_STATE_BYTES])> {
        let bytes = self.diagnostics()?.serial_state();
        Some((self.notify.submit()?, bytes))
    }

    /// A BOT reset does not cancel this independent interrupt transfer.
    pub fn notified(&mut self, ticket: Ticket<CDC_NOTIFY>, idle_and_acked: bool) -> bool {
        self.notify.complete(ticket, idle_and_acked)
    }

    /// Call on every new SETUP, even before collecting a control OUT payload
    /// or dispatching standard requests. Cancellation does not end a drain.
    pub fn new_setup(&mut self) {
        self.bulk.cancel_clear();
        // This slot observes the transaction only, never the PMA buffer.
        self.coding.cancel();
        self.coding.drain(true);

        if let State::ClassDrain { status_due } = &mut self.state {
            *status_due = false;
        }
    }

    /// First dispatch for each SETUP. Standard and vendor requests pass
    /// through after retiring any superseded class observation.
    pub fn setup(&mut self, setup: [u8; 8]) -> Reply {
        self.new_setup();

        if !control::is_class_interface(setup[0]) {
            return Reply::Unhandled;
        }

        if setup == SET_LINE_CODING_SETUP && self.diagnostics().is_some() {
            return self
                .coding
                .submit()
                .map_or(Reply::Stall, |id| Reply::ReceiveCoding(CodingTicket(id)));
        }

        let Some(port) = self.diagnostics() else {
            return Reply::Stall;
        };

        if setup[4] != MASS_STORAGE {
            return match port.control(setup, &[]) {
                PortReply::Unhandled | PortReply::Stall => Reply::Stall,
                PortReply::Ack                          => Reply::Ack,
                PortReply::LineCoding(bytes)            => Reply::LineCoding(bytes),
            };
        }

        if matches!(self.state, State::CdcOnly) {
            return Reply::Stall;
        }

        match control::dispatch(setup, MASS_STORAGE, self.max_lun) {
            Action::Reset => {
                self.bulk.begin_reset(Reset::Class);
                self.state = State::ClassDrain { status_due: true };
                Reply::CancelStorage
            }

            Action::ReplyMaxLun(max_lun) => Reply::MaxLun(max_lun),
            _                            => Reply::Stall,
        }
    }

    /// None means a stale or duplicate callback. Never ACK or stall a
    /// different transfer on its behalf. Consume malformed current data.
    pub fn coding_out(&mut self, ticket: CodingTicket, bytes: &[u8]) -> Option<Reply> {
        if !self.coding.complete(ticket.0, true) {
            return None;
        }

        Some(match self.port.control(SET_LINE_CODING_SETUP, bytes) {
            PortReply::Ack => Reply::Ack,
            _              => Reply::Stall,
        })
    }

    /// Stop submissions and cancel the storage owner before reporting idle.
    /// Also used when dropping a configuration. Never reinitialize counters.
    pub fn bus_reset(&mut self) {
        // Preserve an ACK even when the next SETUP outruns foreground polling.
        // Pending replies and partial lines are discarded during the drain.
        self.recovery_due |= self.port.take_acked_reset_request();
        self.new_setup();
        self.bulk.begin_reset(Reset::Bus);
        self.port.begin_reset();
        self.notify.cancel();
        self.state = State::BusDrain;
    }

    pub fn drain(&mut self, transport: &mut Transport, idle: Idle) -> Option<Drained> {
        let completion = match self.state {
            State::ClassDrain { status_due: true }  => Drained::AckClassReset,
            State::ClassDrain { status_due: false } => Drained::Superseded,

            State::BusDrain if idle.ep0 && idle.cdc_out && idle.cdc_in && idle.cdc_notify => {
                Drained::Unconfigured
            }

            _ => return None,
        };

        self.bulk
            .drain(transport, idle.bulk_out, idle.bulk_in, idle.storage)?;

        if completion == Drained::Unconfigured {
            if !self.notify.drain(idle.cdc_notify) || !self.port.drain_reset(true) {
                return None;
            }

            self.state = State::Offline;
        } else {
            self.state = State::Active;
        }

        Some(completion)
    }
}

/// Frozen for one diagnostic-only attachment. A failed settings read keeps
/// recovery available without activating or replacing any settings.
pub struct DiagnosticAttachment {
    pub generation: Result<Option<u32>, crate::settings::RecoveryError>,
        recovered : bool,
        layout    : Option<crate::diagnostic_disk::Layout>,
}

impl DiagnosticAttachment {
    pub fn recovered(&self) -> bool {
        self.recovered
    }

    pub fn layout(&self) -> Option<&crate::diagnostic_disk::Layout> {
        self.layout.as_ref()
    }

    pub fn descriptor(&self) -> &'static [u8] {
        if self.layout.is_some() {
            &crate::native_usb::DIAGNOSTIC_CONFIG
        } else {
            &crate::native_usb::CDC_ONLY_CONFIG
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum AttachError {
    Busy,
    InvalidIdentity,
}

impl Composite {
    /// Called at an externally confirmed safe attachment boundary, before
    /// responding to enumeration. Keep the returned descriptor and layout
    /// together. Do not use this single-disk fixture for floppy topologies.
    pub fn plan_diagnostics(
        &self,
        slots    : [&[u8]; 2],
        limits   : &crate::settings::Limits,
        disk     : [u8; 16],
        partition: [u8; 16],
    ) -> Result<DiagnosticAttachment, AttachError> {
        use crate::settings::{self, Diagnostics};

        if !matches!(self.state, State::Offline) {
            return Err(AttachError::Busy);
        }

        let saved = settings::recover(slots[0], slots[1], limits);

        let policy = match &saved {
            Ok(Some((_, candidate))) => candidate.diagnostics,
            _                        => Diagnostics::Letterless,
        };

        let layout = crate::diagnostic_disk::Layout::for_attach(
                         disk,
                         partition,
                         policy,
                         true,
                         self.recovery_due,
                     )
                     .map_err(|_| AttachError::InvalidIdentity)?;
        Ok(DiagnosticAttachment {
            generation: saved.map(|entry| entry.map(|(generation, _)| generation)),
            recovered : self.recovery_due,
            layout,
        })
    }

    /// Accept SET_CONFIGURATION after endpoint initialization. Repeated bus
    /// resets during enumeration must not consume the one-shot request.
    pub fn configure_diagnostics(&mut self, attachment: &DiagnosticAttachment) -> bool {
        if attachment.layout.is_some() {
            return self.activate_storage(0, attachment.recovered);
        }

        !self.recovery_due && self.activate_cdc_only()
    }

    /// Preserve an acknowledged RECOVER until storage can honor it.
    pub(crate) fn activate_cdc_only(&mut self) -> bool {
        if !matches!(self.state, State::Offline) {
            return false;
        }

        self.state = State::CdcOnly;
        true
    }
}

impl Composite {
    pub(crate) fn attach_recovery_pending(&self) -> bool {
        self.recovery_due
    }
}
