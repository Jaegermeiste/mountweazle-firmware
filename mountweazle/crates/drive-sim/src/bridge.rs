// SPDX-License-Identifier: MIT
//! One BOT floppy interface, one outstanding command, connector-local media.
//! Only the scheduler owns position, selection, motor and transfer permission.
use crate::{
    controller::{Access, Controller, Denied, Motor, Ticket, WriteTarget},
    media::{Block, Media, Work},
    phy::{Bus, Frame, Job},
    profile::Recording,
};
use core::task::Poll;
use mountweazle_core::{
    bot::Command,
    scsi::{
        BLOCK, Sense,
        floppy::{BlockOp, Plan, Protocol},
    },
};

const RECORDING: Recording = Recording {
    cylinders: 80,
    heads: 2,
    double_step: false,
};
const LEASE_MS: u32 = 500;
const COMMAND_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key(u64);

pub enum Input<'a> {
    /// Recheck safety during USB control traffic without ticking POST or I/O.
    Observe,
    Idle,
    /// A decoded wrapper and control payload or reply space. Sector payloads
    /// travel one at a time through Poll, never through the control slice.
    Submit(&'a Command<'a>, &'a mut [u8]),
    /// Keep one complete sector stable while Pending. Advance on Sector.
    Poll(Key, &'a mut Block),
    Cancel(Key),
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Idle,
    Pending(Key),
    Sector(Key, usize),
    Complete(usize),
    Failed(Sense, usize),
}

struct Drive<M: ?Sized> {
    role: usize,
    protocol: Protocol,
    sense: Sense,
    medium: M,
}

struct Active {
    key: Key,
    lun: usize,
    generation: u64,
    deadline: u64,
    plan: Plan,
    done: usize,
    lease: Option<Ticket>,
    homing: bool,
}

pub struct Engine<M> {
    bus: Bus,
    drives: [Option<Drive<M>>; 2],
    active: Option<Active>,
    serial: u64,
}

impl<M: Media> Engine<M> {
    /// The same recovered settings drive USB presentation and PHY routing.
    /// Media arrive in physical order. Compact the configured roles into LUNs.
    pub fn new(bus: Bus, mut media: [Option<M>; 2]) -> Result<Self, Sense> {
        let mut drives = [None, None];
        let mut next = 0;
        for (role, profile) in bus.profiles().iter().enumerate() {
            if let Some(profile) = profile {
                profile
                    .physical_track(RECORDING, 0, 0)
                    .ok_or(Sense::BAD_ADDRESS)?;
                let medium = media[profile.unit()].take().ok_or(Sense::NoMedium)?;
                let attachment = bus.attachments[role].expect("bound role");
                let protocol = Protocol::new(bus.subclass, attachment, medium.medium())?;
                drives[next] = Some(Drive {
                    role,
                    medium,
                    protocol,
                    sense: Sense::default(),
                });
                next += 1;
            }
        }
        Ok(Self {
            bus,
            drives,
            active: None,
            serial: 0,
        })
    }

    pub fn controller(&self) -> &Controller<2> {
        self.bus.controller()
    }

    /// A tick advances time once. A reset, cancellation or new request makes
    /// a safety observation only, so it cannot emit a queued step first.
    pub fn turn(
        &mut self,
        frame: Frame,
        input: Input<'_>,
        apply: &mut dyn FnMut(Job) -> bool,
    ) -> Result<Progress, Denied> {
        let Self {
            bus,
            drives,
            active,
            serial,
        } = self;
        // A stale callback may revoke unsafe outputs but cannot advance another
        // request, even when the caller provides a later timestamp.
        let tick = match (&input, active.as_ref()) {
            (Input::Idle, None) => true,
            (Input::Poll(key, _), Some(current)) => *key == current.key,
            _ => false,
        };
        let result = bus.cycle(frame, tick, apply, |controller| {
            if matches!(input, Input::Reset) {
                controller.reset();
                if let Some(request) = active.take() {
                    drives[request.lun].as_mut().unwrap().medium.abort();
                }
                for drive in drives.iter_mut().flatten() {
                    drive.sense = Sense::default();
                }
                return Ok(Progress::Idle);
            }
            if let Some(request) = active.as_mut() {
                let drive = drives[request.lun].as_mut().unwrap();
                let result = match input {
                    Input::Poll(key, block) if key == request.key => {
                        request.advance(controller, drive, frame.now_ms, block)
                    }
                    Input::Cancel(key) if key == request.key => Err(Sense::ABORTED),
                    _ => return Err(Denied::Busy),
                };
                let status = result.unwrap_or_else(|sense| {
                    controller.cancel(drive.role);
                    drive.medium.abort();
                    drive.sense = sense;
                    Progress::Failed(sense, request.done)
                });
                if matches!(status, Progress::Complete(_) | Progress::Failed(..)) {
                    *active = None;
                }
                return Ok(status);
            }
            match input {
                Input::Observe | Input::Idle => Ok(Progress::Idle),
                Input::Submit(command, data) => {
                    let lun = usize::from(command.lun);
                    let drive = drives
                        .get_mut(lun)
                        .and_then(Option::as_mut)
                        .ok_or(Denied::InvalidUnit)?;
                    let key = Key(serial.checked_add(1).ok_or(Denied::Unavailable)?);
                    *serial = key.0;
                    match Drive::admit(drive, controller, command, data) {
                        Err(sense) => {
                            drive.sense = sense;
                            Ok(Progress::Failed(sense, 0))
                        }
                        Ok(Plan::Reply(bytes)) => {
                            if command.cdb[0] != 0x12 {
                                drive.sense = Sense::default();
                            }
                            Ok(Progress::Complete(bytes))
                        }
                        Ok(plan) => {
                            drive.sense = Sense::default();
                            *active = Some(Active {
                                key,
                                lun,
                                generation: drive.medium.generation(),
                                deadline: frame.now_ms.saturating_add(COMMAND_MS),
                                plan,
                                done: 0,
                                lease: None,
                                homing: false,
                            });
                            Ok(Progress::Pending(key))
                        }
                    }
                }
                _ => Err(Denied::Unavailable),
            }
        });
        // Lost publication or failed safety sampling invalidates all work.
        if matches!(result, Err(Denied::Clock | Denied::Unsafe))
            && let Some(request) = active.take()
        {
            drives[request.lun].as_mut().unwrap().medium.abort();
        }
        result
    }
}

impl Drive<dyn Media + '_> {
    fn admit(
        &self,
        ctl: &Controller<2>,
        command: &Command<'_>,
        data: &mut [u8],
    ) -> Result<Plan, Sense> {
        let sample = ctl.sample(self.role);
        let profile = ctl.profiles()[self.role].unwrap();
        let writable = sample.physical_wp == Some(false)
            && sample.board_enable
            && sample.policy_allows
            && sample.writable_media
            && !sample.preservation
            && profile.write_capable()
            && ctl.diagnostics().durable();
        let plan = self.protocol.plan(command, data, self.sense, !writable)?;
        if matches!(plan, Plan::Blocks { .. }) && !data.is_empty() {
            return Err(Sense::ABORTED);
        }
        // Identification and sense remain available during POST or media loss.
        if matches!(command.cdb[0], 0x12 | 0x03) {
            return Ok(plan);
        }
        if ctl.post_pending()
            || !sample.owner_confirmed
            || !profile.tested()
            || ctl.motion(self.role).unwrap().fault.is_some()
        {
            return Err(Sense::ABORTED);
        }
        if sample.generation != Some(self.medium.generation())
            && !matches!(plan, Plan::Motor(false))
        {
            return Err(Sense::NoMedium);
        }
        match plan {
            Plan::Ready => Ok(Plan::Reply(0)),
            Plan::Blocks {
                operation: BlockOp::Write,
                first,
                end,
            } => {
                self.medium.reserve(first, end)?;
                Ok(plan)
            }
            _ => Ok(plan),
        }
    }
}

impl Active {
    fn advance(
        &mut self,
        ctl: &mut Controller<2>,
        drive: &mut Drive<dyn Media + '_>,
        now: u64,
        block: &mut Block,
    ) -> Result<Progress, Sense> {
        let role = drive.role;
        let pending = Progress::Pending(self.key);
        let motion = ctl.motion(role).unwrap();
        let sample = ctl.sample(role);
        if now >= self.deadline || motion.fault.is_some() || !sample.owner_confirmed {
            return Err(Sense::ABORTED);
        }
        if self.plan == Plan::Motor(false) {
            ctl.cancel(role);
            return Ok(Progress::Complete(0));
        }
        if sample.generation != Some(self.generation)
            || drive.medium.generation() != self.generation
        {
            return Err(Sense::NoMedium);
        }
        // Never reacquire a revoked transfer by restarting or reseeking.
        if self.lease.is_some_and(|ticket| !ctl.holds(ticket)) {
            return Err(Sense::ABORTED);
        }
        if ctl.motion_wake().is_some() {
            return Ok(pending);
        }
        if self.plan == Plan::Home && self.homing {
            return Ok(Progress::Complete(0));
        }
        if self.plan == Plan::Home || (motion.cylinder.is_none() && self.plan != Plan::Motor(true))
        {
            ctl.home(role).map_err(|_| Sense::ABORTED)?;
            self.homing = true;
            return Ok(pending);
        }
        if motion.motor != Motor::Ready {
            ctl.request_motor(role).map_err(|_| Sense::ABORTED)?;
            return Ok(pending);
        }
        if self.plan == Plan::Motor(true) {
            return Ok(Progress::Complete(0));
        }
        ctl.confirm_position(role).map_err(|_| Sense::ABORTED)?;
        let width = u32::from(drive.protocol.track_blocks());
        let address = match self.plan {
            Plan::Seek(first) | Plan::Blocks { first, .. } | Plan::Format { first, .. } => first,
            _ => 0,
        };
        let track = address / width;
        let cylinder = (track / 2) as u16;
        if motion.cylinder != Some(cylinder) {
            ctl.seek(role, cylinder).map_err(|_| Sense::ABORTED)?;
            return Ok(pending);
        }
        let work = match self.plan {
            Plan::Diagnostic => Work::Diagnostic,
            Plan::Format { .. } => Work::FormatTrack(address),
            Plan::Blocks { operation, .. } => match operation {
                BlockOp::Read => Work::Read(address),
                BlockOp::Write => Work::Write(address),
                BlockOp::Verify => Work::Verify(address),
            },
            _ => return Ok(Progress::Complete(0)),
        };
        let Some(ticket) = self.lease else {
            let access = if matches!(work, Work::Write(_) | Work::FormatTrack(_)) {
                let target = WriteTarget {
                    generation: self.generation,
                    media: RECORDING,
                    cylinder,
                    head: (track % 2) as u8,
                };
                // The producer supplies a fresh, target-specific revolution.
                if sample.write_sample.is_none_or(|sample| {
                    sample.target != target
                        || sample
                            .observed_ms
                            .saturating_sub(u64::from(sample.period_ms))
                            < ctl.valid_since(role)
                }) {
                    return Ok(pending);
                }
                Access::Write(target)
            } else {
                Access::Read
            };
            self.lease = Some(
                ctl.begin(role, access, self.generation, LEASE_MS)
                    .map_err(|_| Sense::ABORTED)?,
            );
            return Ok(pending);
        };
        let Poll::Ready(result) = drive.medium.poll(work, block) else {
            return Ok(pending);
        };
        result?;
        ctl.finish(ticket);
        self.lease = None;
        match &mut self.plan {
            Plan::Blocks {
                operation,
                first,
                end,
            } => {
                *first += 1;
                if *operation != BlockOp::Verify {
                    self.done += BLOCK;
                }
                if first < end {
                    if *operation == BlockOp::Verify {
                        return Ok(pending);
                    }
                    return Ok(Progress::Sector(self.key, self.done));
                }
            }
            Plan::Format { first, end } => {
                *first += width;
                if first < end {
                    return Ok(pending);
                }
                self.done = 12;
            }
            _ => {}
        }
        Ok(Progress::Complete(self.done))
    }
}
