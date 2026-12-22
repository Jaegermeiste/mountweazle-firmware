// SPDX-License-Identifier: MIT
//! Device-side BOT sequencing for synchronous host simulation (BOT 1.0 §§5.3, 6).
use crate::bot::{Command, DecodeError, HostTransfer, decode};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pipe {
    In,
    Out,
}

/// Next transport action. HaltBoth stays latched until a class reset.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    AwaitCommand,
    PlanCommand,
    Execute,
    Transfer(Pipe),
    HaltForStatus(Pipe),
    StatusReady,
    StatusInFlight,
    HaltBoth,
    ClearInAfterReset,
    ClearOutAfterReset,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Wrapper(DecodeError),
    WrongPhase,
    InvalidCount,
    IncompleteData,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
#[rustfmt::skip]
pub enum Status {
    Passed     = 0,
    Failed     = 1,
    PhaseError = 2,
}

/// One serialized BOT interface. The adapter owns all packets and endpoint I/O.
/// Before reset, cancel and drain outstanding callbacks; old completions must
/// never be submitted to a subsequent transaction.
pub struct Transport {
    phase    : Phase,
    tag      : [u8; 4],
    pipe     : Option<Pipe>,
    requested: u32,
    intended : u32,
    processed: u32,
    status   : Status,
}

fn intent(transfer: &HostTransfer) -> (Option<Pipe>, u32) {
    match transfer {
        HostTransfer::None | HostTransfer::In(0) | HostTransfer::Out(0) => (None, 0),
        HostTransfer::In(transfer_bytes) => (Some(Pipe::In), *transfer_bytes),
        HostTransfer::Out(transfer_bytes) => (Some(Pipe::Out), *transfer_bytes),
    }
}

impl Default for Transport {
    fn default() -> Self {
        Self {
            phase    : Phase::AwaitCommand,
            tag      : [0; 4],
            pipe     : None,
            requested: 0,
            intended : 0,
            processed: 0,
            status   : Status::Passed,
        }
    }
}

impl Transport {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Submit only transfers identified as command wrappers by the adapter.
    /// Conservative policy for nonmeaningful wrappers: halt both pipes too.
    pub fn command<'a>(&mut self, packet: &'a [u8], max_lun: u8) -> Result<Command<'a>, Error> {
        if self.phase != Phase::AwaitCommand {
            // Preserve recovery progress when rejecting traffic during reset.
            if !matches!(
                self.phase,
                Phase::ClearInAfterReset | Phase::ClearOutAfterReset
            ) {
                self.phase = Phase::HaltBoth;
            }

            return Err(Error::WrongPhase);
        }

        let cmd = decode(packet, max_lun).map_err(|err| {
                      self.phase = Phase::HaltBoth;
                      Error::Wrapper(err)
                  })?;
        (self.pipe, self.requested) = intent(&cmd.transfer);
        self.tag                    = cmd.tag;
        self.phase                  = Phase::PlanCommand;
        Ok(cmd)
    }

    /// Supply device intent after subclass validation, before any side effect.
    /// For a phase disagreement the model chooses zero relevant bytes and
    /// terminates the host data phase by HALT when the host requested data.
    pub fn plan(&mut self, device: HostTransfer) -> Result<(), Error> {
        if self.phase != Phase::PlanCommand {
            return Err(Error::WrongPhase);
        }

        let (pipe, bytes) = intent(&device);

        if bytes > self.requested || (bytes != 0 && pipe != self.pipe) {
            self.end_data(Status::PhaseError);
        } else {
            self.intended = bytes;
            self.phase    = pipe.map_or(Phase::Execute, Phase::Transfer);
        }

        Ok(())
    }

    pub(crate) fn remaining(&self, pipe: Pipe) -> Option<u32> {
        (self.phase == Phase::Transfer(pipe)).then(|| self.intended - self.processed)
    }

    /// Relevant bytes sent on IN or processed on OUT. Caller schedules at
    /// most the intended data; this model chooses HALT over padding/discard.
    pub fn progress(&mut self, pipe: Pipe, bytes: u32) -> Result<(), Error> {
        if self.phase != Phase::Transfer(pipe) {
            return Err(Error::WrongPhase);
        }

        if bytes == 0 || bytes > self.intended - self.processed {
            return Err(Error::InvalidCount);
        }

        self.processed += bytes;
        Ok(())
    }

    /// Report actual command completion. Failure may end data early.
    pub fn finish(&mut self, success: bool) -> Result<(), Error> {
        if !matches!(self.phase, Phase::Execute | Phase::Transfer(_)) {
            return Err(Error::WrongPhase);
        }

        if success && self.processed != self.intended {
            return Err(Error::IncompleteData);
        }

        self.end_data(if success {
            Status::Passed
        } else {
            Status::Failed
        });
        Ok(())
    }

    fn end_data(&mut self, status: Status) {
        self.status = status;

        self.phase = match self.pipe {
            Some(pipe) if self.processed < self.requested => Phase::HaltForStatus(pipe),
            _                                             => Phase::StatusReady,
        };
    }

    /// Called after class reset cancellation. A second reset restarts recovery.
    pub fn bulk_reset(&mut self) {
        *self = Self {
            phase: Phase::ClearInAfterReset,
            ..Self::default()
        };
    }

    pub(crate) fn expected_clear(&self) -> Option<Pipe> {
        match self.phase {
            Phase::HaltForStatus(pipe) => Some(pipe),
            Phase::ClearInAfterReset   => Some(Pipe::In),
            Phase::ClearOutAfterReset  => Some(Pipe::Out),
            _                          => None,
        }
    }

    /// Observe completion of CLEAR_FEATURE(HALT). Physical endpoint halt and
    /// toggle handling belong to the adapter. Early/unrelated clears do not
    /// advance recovery. A normal data stall has its own clearance path.
    pub fn clear_halt(&mut self, pipe: Pipe) -> Result<(), Error> {
        if self.expected_clear() != Some(pipe) {
            return Err(Error::WrongPhase);
        }

        self.phase = match self.phase {
            Phase::HaltForStatus(_)   => Phase::StatusReady,
            Phase::ClearInAfterReset  => Phase::ClearOutAfterReset,
            Phase::ClearOutAfterReset => Phase::AwaitCommand,
            _                         => return Err(Error::WrongPhase),
        };

        Ok(())
    }

    /// Produce one CSW for transmission. The next CBW must wait for the IN
    /// completion, even when the last data and status fit in a single packet.
    pub fn take_status(&mut self) -> Result<[u8; 13], Error> {
        if self.phase != Phase::StatusReady {
            return Err(Error::WrongPhase);
        }

        let mut csw = [0; 13];
        csw[..4]  .copy_from_slice(b"USBS");
        csw[4..8] .copy_from_slice(&self.tag);
        csw[8..12].copy_from_slice(&(self.requested - self.processed).to_le_bytes());
        csw[12]    = self.status as u8;
        self.phase = Phase::StatusInFlight;
        Ok(csw)
    }

    /// Acknowledge that the CSW was actually sent on bulk IN.
    pub fn status_sent(&mut self) -> Result<(), Error> {
        if self.phase != Phase::StatusInFlight {
            return Err(Error::WrongPhase);
        }

        let recovery = self.status == Status::PhaseError;
        *self = Self::default();

        if recovery {
            self.phase = Phase::HaltBoth;
        }

        Ok(())
    }
}
