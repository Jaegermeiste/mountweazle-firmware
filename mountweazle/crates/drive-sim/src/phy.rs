// SPDX-License-Identifier: MIT
//! Synchronous, two-connector PHY model. All electrical levels are synthetic.
use crate::{
    controller::{Access, Controller, Denied, Signals, Ticket},
    health::Checks,
    profile::{Envelope, FixtureEvidence, Invalid, Mechanism, Profile, bind_candidate},
};
use mountweazle_core::{scsi::DriveAttachment, settings};

/// Zero is asserted, one released, everything else unknown.
/// These levels supersede any corresponding flags in the policy sample.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pins {
    pub track_zero_n: u8,
    pub protected_n: u8,
    pub enable_n: u8,
}

fn asserted(level: u8) -> Option<bool> {
    match level {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

impl Pins {
    fn sample(self, policy: Signals) -> Signals {
        Signals {
            track_zero: asserted(self.track_zero_n),
            physical_wp: asserted(self.protected_n),
            board_enable: self.enable_n == 0,
            ..policy
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy)]
pub(crate) enum Step {
    None = 0,
    TowardZero = 1,
    AwayFromZero = 2,
}

/// Connector masks, a one-turn STEP, and simulated transfer intent.
/// Never retain a job for a later turn. See quality/phy/model.h.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Job {
    pub motors: u8,
    pub select: u8,
    pub step: u8,
    /// 0 idle, 1 read, 2 write. No buffers cross this boundary.
    pub transfer: u8,
    /// Expected active-low position sense during a transfer.
    pub track_zero_n: u8,
}

pub enum Command {
    Tick,
    Safety,
    Motor(usize),
    Home(usize),
    Seek(usize, u16),
    Begin {
        role: usize,
        access: Access,
        generation: u64,
        duration_ms: u32,
    },
    Finish(Ticket),
    /// Synchronous operator stop. Delayed completions must use a ticket.
    Stop(usize),
    Reset,
}

pub struct Bus {
    controller: Controller<2>,
    generation: u32,
    rejected: bool,
    pub(crate) attachments: [Option<DriveAttachment>; 2],
    pub(crate) subclass: settings::FloppySubclass,
}

impl Bus {
    /// Cold binding only. A valid CRC cannot confer permission to move.
    pub fn recover(
        slots: [&[u8]; 2],
        catalog: &[(&str, Mechanism)],
        limits: [Option<Envelope>; 2],
        tested: [Option<FixtureEvidence<'_>>; 2],
        checks: Checks,
    ) -> Result<Self, Invalid> {
        let ranges =
            limits.map(|entry| entry.map(|limit| limit.min_settle_ms..=limit.max_settle_ms));
        let (generation, candidate) = settings::recover(slots[0], slots[1], &ranges)
            .map_err(|_| Invalid::Settings)?
            .ok_or(Invalid::Settings)?;
        let profiles = bind_candidate(&candidate, catalog, limits, tested)?;
        Ok(Self {
            controller: Controller::new(profiles, 2, checks)?,
            generation,
            rejected: false,
            attachments: candidate.drives().each_ref().map(|entry| {
                entry
                    .as_ref()
                    .and_then(|drive| DriveAttachment::attach(drive, None))
            }),
            subclass: candidate.floppy_subclass(),
        })
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    pub fn controller(&self) -> &Controller<2> {
        &self.controller
    }

    pub fn profiles(&self) -> &[Option<Profile>; 2] {
        self.controller.profiles()
    }

    /// Model the hardware emergency path without sampling pins or waiting
    /// for the next foreground turn. The returned job requests all outputs off.
    #[must_use]
    pub fn clock_loss(&mut self) -> Job {
        self.controller.clock_loss();
        self.controller.outputs()
    }

    fn request(controller: &mut Controller<2>, command: Command) -> Result<Option<Ticket>, Denied> {
        match command {
            Command::Safety | Command::Tick => (),
            Command::Motor(role) => controller.request_motor(role)?,
            Command::Home(role) => {
                controller.home(role)?;
            }
            Command::Seek(role, target) => {
                controller.seek(role, target)?;
            }
            Command::Begin {
                role,
                access,
                generation,
                duration_ms,
            } => {
                return controller
                    .begin(role, access, generation, duration_ms)
                    .map(Some);
            }
            Command::Finish(ticket) => {
                if !controller.finish(ticket) {
                    return Err(Denied::Unavailable);
                }
            }
            Command::Stop(role) => {
                if role >= 2 {
                    return Err(Denied::InvalidUnit);
                }
                controller.cancel(role);
            }
            Command::Reset => controller.reset(),
        }
        Ok(None)
    }

    /// The sink must apply immediately or drop all outputs before returning
    /// false. Rejection makes position uncertain, requiring a new cold bind.
    /// Even a denied request publishes the current safe state to the sink.
    pub fn turn(
        &mut self,
        now_ms: u64,
        checks: Checks,
        units: [Option<(Pins, Signals)>; 2],
        command: Command,
        apply: &mut dyn FnMut(Job) -> bool,
    ) -> Result<Option<Ticket>, Denied> {
        self.cycle(
            Frame {
                now_ms,
                checks,
                units,
            },
            matches!(command, Command::Tick),
            apply,
            |controller| Self::request(controller, command),
        )
    }

    // Exactly one sample, one scheduler action and one synchronous publication.
    pub(crate) fn cycle<T>(
        &mut self,
        frame: Frame,
        tick: bool,
        apply: &mut dyn FnMut(Job) -> bool,
        action: impl FnOnce(&mut Controller<2>) -> Result<T, Denied>,
    ) -> Result<T, Denied> {
        let Frame {
            now_ms,
            checks,
            units,
        } = frame;
        if self.rejected {
            return Err(Denied::Unsafe);
        }
        let samples = units.map(|unit| unit.map(|(pins, policy)| pins.sample(policy)));
        let observation = if tick {
            self.controller.tick_units(now_ms, checks, &samples)
        } else {
            self.controller.poll_safety_units(now_ms, checks, &samples)
        };
        let result = observation.and_then(|()| action(&mut self.controller));
        if !apply(self.controller.outputs()) {
            self.controller.lost_dispatch();
            self.rejected = true;
            return Err(Denied::Unsafe);
        }
        result
    }
}

/// Inputs in physical connector order, observed at one virtual instant.
#[derive(Clone, Copy)]
pub struct Frame {
    pub now_ms: u64,
    pub checks: Checks,
    pub units: [Option<(Pins, Signals)>; 2],
}
