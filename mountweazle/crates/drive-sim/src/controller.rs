// SPDX-License-Identifier: MIT
//! One cooperative turn per supplied observation. Deadlines use virtual
//! milliseconds. The model can never select, move or write a real mechanism.
use crate::{
    health::{Checks, Outcome},
    profile::{Invalid, PostSeek, Profile, Recording},
};

const MS_PER_MINUTE: u64 = 60_000;
// At most u16::MAX steps, plus a settling interval and scheduler slack.
const CLOCK_MARGIN_MS: u64 = (u16::MAX as u64 + 3) * MS_PER_MINUTE;
const OBSERVATION_SLACK_MS: u64 = 1000;
const MAX_LEASE_MS: u32 = 60_000;

/// A synthetic observation for a single physical write target. Speed can
/// vary within the fixture tolerance, but a lease cannot switch tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteTarget {
    pub generation: u64,
    pub media: Recording,
    pub cylinder: u16,
    pub head: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteSample {
    pub target: WriteTarget,
    pub period_ms: u32,
    pub observed_ms: u64,
}

// One virtual millisecond of quantization, not a drive tolerance.
fn nominal(period_ms: u64, rpm: u16) -> bool {
    let rpm = u64::from(rpm);
    period_ms > 0 && period_ms.saturating_mul(rpm).abs_diff(MS_PER_MINUTE) <= rpm
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Signals {
    /// Current trusted fixture observation. Missing evidence disables writing.
    pub write_sample: Option<WriteSample>,
    pub track_zero: Option<bool>,
    /// One timestamped edge, not a sampled high level.
    pub index_edge: bool,
    /// Fixture tokens increase per connector. None retires the current token.
    pub generation: Option<u64>,
    pub writable_media: bool,
    pub physical_wp: Option<bool>,
    pub board_enable: bool,
    pub policy_allows: bool,
    pub preservation: bool,
    /// Per-drive permission to operate, separate from shared bus selection.
    pub owner_confirmed: bool,
    pub fault: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motor {
    #[default]
    Off,
    Queued,
    Starting,
    Settling,
    Ready,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Sensor,
    Travel,
    Timeout,
    Mechanism,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    InvalidUnit,
    Unsafe,
    Busy,
    Unavailable,
    Bounds,
    Clock,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write(WriteTarget),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    role: usize,
    serial: u64,
}

/// Identifies one explicit home or seek across all its steps and settling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionTicket(Ticket);

/// One scheduled turn. A timer carries no sampled pins or authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionWake {
    request: MotionTicket,
    due_ms: u64,
}

impl MotionWake {
    pub fn due_ms(self) -> u64 {
        self.due_ms
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion {
    pub home: Outcome,
    pub rotation: Outcome,
    pub fault: Option<Fault>,
    pub cylinder: Option<u16>,
    pub steps: u32,
    pub starts: u32,
    pub runtime_ms: u64,
    pub motor: Motor,
    pub spin_up_ms: Option<u64>,
    pub period_ms: Option<u64>,
    pub jitter_ms: Option<u64>,
}
impl Motion {
    pub fn read(&self, attribute: crate::health::Attribute) -> crate::health::Reading {
        use crate::health::{Attribute, Reading};
        match attribute {
            Attribute::MotorRuntimeMs => Some(self.runtime_ms),
            Attribute::Rpm => self.rpm(),
            Attribute::IndexJitterUs => self.jitter_ms.and_then(|ms| ms.checked_mul(1000)),
            Attribute::SpinUpMs => self.spin_up_ms,
            _ => None,
        }
        .map_or(Reading::Unavailable, Reading::Derived)
    }
    pub fn rpm(&self) -> Option<u64> {
        MS_PER_MINUTE.checked_div(self.period_ms?)
    }
}

#[derive(Clone, Copy, Default)]
struct Drive {
    motion: Motion,
    deadline: u64,
    started: Option<u64>,
    evidence_since: u64,
    highest_generation: Option<u64>,
    // Belong to the mechanism, not a cancellable command. A reset cannot
    // undo a pulse, shorten the next interval or grant more inward travel.
    next_step_ms: u64,
    inward_left: u16,
    last_edge: Option<u64>,
    min_period: u64,
    max_period: u64,
}
impl Drive {
    fn accepts_sample(
        &self,
        sample: WriteSample,
        profile: Profile,
        generation: u64,
        now: u64,
    ) -> bool {
        let target = sample.target;
        let period = u64::from(sample.period_ms);
        target.generation == generation
            && !target.media.double_step
            && profile.physical_track(target.media, target.cylinder, target.head)
                == self.motion.cylinder
            && nominal(period, profile.spec.rpm)
            && sample
                .observed_ms
                .checked_sub(period)
                .is_some_and(|start| start >= self.evidence_since)
            && now
                .checked_sub(sample.observed_ms)
                .is_some_and(|age| age < u64::from(profile.spec.index_timeout_ms))
            && self
                .motion
                .period_ms
                .is_none_or(|measured| nominal(measured, profile.spec.rpm))
    }
    fn index(&mut self, now: u64, from_start: bool) {
        if let Some(previous) = self.last_edge {
            let period = now - previous;
            if period == 0 {
                return;
            }
            self.min_period = self.min_period.min(period);
            self.max_period = self.max_period.max(period);
            if self.motion.period_ms.is_some() {
                self.motion.jitter_ms = Some(self.max_period - self.min_period);
            }
            self.motion.period_ms = Some(period);
        } else {
            // First edge of a continuous selection. Earlier samples (even
            // from POST on the same motor) are not part of this window.
            self.min_period = u64::MAX;
            self.max_period = 0;
            self.motion.period_ms = None;
            self.motion.jitter_ms = None;
            if from_start && self.motion.spin_up_ms.is_none() {
                self.motion.spin_up_ms = self.started.map(|start| now - start);
            }
        }
        self.last_edge = Some(now);
    }
    fn step(&mut self, now: u64, delay_ms: u32, inward_left: u16) {
        self.motion.steps = self.motion.steps.saturating_add(1);
        self.next_step_ms = now + u64::from(delay_ms);
        self.inward_left = inward_left;
    }
    fn stop(&mut self) {
        self.motion.motor = Motor::Off;
        self.last_edge = None;
    }
}

#[derive(Clone, Copy)]
enum Job {
    Home,
    ConfirmHome {
        due: u64,
    },
    Spin,
    Index {
        until: u64,
    },
    Seek {
        target: u16,
        due: u64,
    },
    Transfer {
        ticket: Ticket,
        access: Access,
        generation: u64,
        until: u64,
    },
}

pub struct Controller<const UNITS: usize> {
    profiles: [Option<Profile>; UNITS],
    pulse: crate::phy::Step,
    drives: [Drive; UNITS],
    signals: [Signals; UNITS],
    checks: Checks,
    now: u64,
    next_start: u64,
    first_waiter: usize,
    motion_timeout: u64,
    post: Option<usize>,
    job: Option<(usize, Job)>,
    serial: u64,
    clock_failed: bool,
}

impl<const UNITS: usize> Controller<UNITS> {
    /// Array indices are logical roles. The fixture supplies physical capacity.
    pub fn new(
        profiles: [Option<Profile>; UNITS],
        capacity: usize,
        checks: Checks,
    ) -> Result<Self, Invalid> {
        if UNITS == 0 || capacity == 0 {
            return Err(Invalid::Topology);
        }
        for (role, profile) in profiles.iter().enumerate() {
            if let Some(profile) = profile
                && (profile.unit >= capacity
                    || profiles[..role]
                        .iter()
                        .flatten()
                        .any(|other| other.unit == profile.unit))
            {
                return Err(Invalid::Topology);
            }
        }
        Ok(Self {
            profiles,
            drives: profiles.map(|profile| Drive {
                inward_left: profile.map_or(0, |profile| profile.spec.cylinders - 1),
                ..Drive::default()
            }),
            signals: [Signals::default(); UNITS],
            checks,
            now: 0,
            next_start: 0,
            first_waiter: 0,
            motion_timeout: 0,
            post: Some(0),
            job: None,
            serial: 0,
            clock_failed: false,
            pulse: crate::phy::Step::None,
        })
    }
    pub fn post_pending(&self) -> bool {
        self.post.is_some()
    }
    pub fn selected_unit(&self) -> Option<usize> {
        self.profiles[self.job?.0].map(Profile::unit)
    }
    pub fn motion(&self, role: usize) -> Option<Motion> {
        self.drives.get(role).map(|drive| drive.motion)
    }
    pub fn diagnostics(&self) -> Checks {
        self.checks
    }
    pub fn volatile_only(&self) -> bool {
        !self.checks.durable()
    }
    pub fn write_gate(&self) -> bool {
        matches!(
            self.job,
            Some((
                _,
                Job::Transfer {
                    access: Access::Write(_),
                    ..
                }
            ))
        )
    }
    fn eligible(&self, role: usize) -> Result<Profile, Denied> {
        let profile = self
            .profiles
            .get(role)
            .copied()
            .flatten()
            .ok_or(Denied::InvalidUnit)?;
        if self.clock_failed || !self.checks.safe_to_move() || !profile.tested() {
            return Err(Denied::Unsafe);
        }
        if self.drives[role].motion.fault.is_some() || self.signals[role].fault {
            return Err(Denied::Unavailable);
        }
        Ok(profile)
    }
    fn permitted(&self, role: usize, access: Access, generation: u64) -> bool {
        let Ok(profile) = self.eligible(role) else {
            return false;
        };
        let signal = self.signals[role];
        let motion = self.drives[role].motion;
        motion.motor == Motor::Ready
            && motion.cylinder.is_some()
            && signal.track_zero == Some(motion.cylinder == Some(0))
            && signal.generation == Some(generation)
            && signal.owner_confirmed
            && (access == Access::Read
                || (profile.write_capable()
                    && self.checks.durable()
                    && signal.physical_wp == Some(false)
                    && signal.board_enable
                    && signal.policy_allows
                    && signal.writable_media
                    && signal.write_sample.is_some_and(|sample| {
                        access == Access::Write(sample.target)
                            && self.drives[role]
                                .accepts_sample(sample, profile, generation, self.now)
                    })
                    && !signal.preservation))
    }
    fn admit_request(&self, role: usize) -> Result<Profile, Denied> {
        let profile = self.eligible(role)?;
        if self.post_pending() {
            return Err(Denied::Busy);
        }
        if !self.signals[role].owner_confirmed {
            return Err(Denied::Unsafe);
        }
        Ok(profile)
    }
    pub fn request_motor(&mut self, role: usize) -> Result<(), Denied> {
        self.admit_request(role)?;
        let state = &mut self.drives[role].motion.motor;
        if *state == Motor::Off {
            *state = Motor::Queued;
        }
        Ok(())
    }
    /// Explicit bounded recovery after cancellation. No implicit POST on
    /// ordinary reset. A quarantined unit cannot use this to clear its fault.
    pub fn home(&mut self, role: usize) -> Result<MotionTicket, Denied> {
        let profile = self.admit_request(role)?;
        if self.job.is_some() {
            return Err(Denied::Busy);
        }
        let request = MotionTicket(self.issue_ticket(role)?);
        self.drives[role].motion.cylinder = None;
        self.start_home(role, profile);
        Ok(request)
    }
    fn start_home(&mut self, role: usize, profile: Profile) {
        self.motion_timeout = self.now + motion_budget(profile);
        let drive = &mut self.drives[role];
        drive.next_step_ms = drive.next_step_ms.max(self.now);
        drive.motion.home = Outcome::Skipped;
        self.job = Some((role, Job::Home));
    }
    pub fn seek(&mut self, role: usize, target: u16) -> Result<MotionTicket, Denied> {
        let profile = self.admit_request(role)?;
        if target >= profile.spec.cylinders {
            return Err(Denied::Bounds);
        }
        if self.job.is_some() {
            return Err(Denied::Busy);
        }
        let motion = self.drives[role].motion;
        if motion.motor != Motor::Ready || motion.cylinder.is_none() {
            return Err(Denied::Unavailable);
        }
        let request = MotionTicket(self.issue_ticket(role)?);
        self.motion_timeout = self.now + motion_budget(profile);
        self.job = Some((
            role,
            Job::Seek {
                target,
                due: self.now,
            },
        ));
        Ok(request)
    }

    fn issue_ticket(&mut self, role: usize) -> Result<Ticket, Denied> {
        self.serial = self.serial.checked_add(1).ok_or(Denied::Unavailable)?;
        Ok(Ticket {
            role,
            serial: self.serial,
        })
    }

    /// The shared engine admits one job at a time. Its serial cannot
    /// change until release. Internal POST uses the ordinary tick only.
    pub fn motion_wake(&self) -> Option<MotionWake> {
        let (role, job) = self.job?;
        if self.post_pending() {
            return None;
        }
        let due_ms = match job {
            Job::Home => self.drives[role].next_step_ms,
            Job::ConfirmHome { due } | Job::Seek { due, .. } => due,
            _ => return None,
        };
        Some(MotionWake {
            request: MotionTicket(Ticket {
                role,
                serial: self.serial,
            }),
            due_ms: due_ms.min(self.motion_timeout),
        })
    }

    /// Foreground dispatch only. A true result means one turn ran, never
    /// that the motion succeeded. Safety polling continues independently.
    pub fn motion_callback(
        &mut self,
        wake: MotionWake,
        now_ms: u64,
        observe: impl FnOnce() -> (Checks, [Signals; UNITS]),
    ) -> Result<bool, Denied> {
        if self.motion_wake() != Some(wake) || now_ms < wake.due_ms {
            return Ok(false);
        }
        let (checks, signals) = observe();
        self.tick(now_ms, checks, signals)?;
        Ok(true)
    }

    /// Cancellation addresses the request even after its timer advances.
    #[must_use]
    pub fn cancel_motion(&mut self, request: MotionTicket) -> bool {
        if self
            .motion_wake()
            .is_none_or(|wake| wake.request != request)
        {
            return false;
        }
        self.cancel(request.0.role);
        true
    }

    pub fn begin(
        &mut self,
        role: usize,
        access: Access,
        generation: u64,
        duration_ms: u32,
    ) -> Result<Ticket, Denied> {
        self.admit_request(role)?;
        if self.job.is_some() {
            return Err(Denied::Busy);
        }
        if !(1..=MAX_LEASE_MS).contains(&duration_ms) {
            return Err(Denied::Bounds);
        }
        if !self.permitted(role, access, generation) {
            return Err(Denied::Unsafe);
        }
        let ticket = self.issue_ticket(role)?;
        self.job = Some((
            role,
            Job::Transfer {
                ticket,
                access,
                generation,
                until: self.now + u64::from(duration_ms),
            },
        ));
        Ok(ticket)
    }
    /// Retires only a simulated lease. Never signals physical data durability.
    pub fn finish(&mut self, ticket: Ticket) -> bool {
        if !matches!(self.job,Some((_,Job::Transfer{ticket:active,..})) if active==ticket) {
            return false;
        }
        self.release(ticket.role);
        true
    }
    /// Delayed cancellation must identify the exact transfer. A stale
    /// callback cannot stop POST, a seek or a newer lease on the same role.
    #[must_use]
    pub fn cancel_transfer(&mut self, ticket: Ticket) -> bool {
        if !self.finish(ticket) {
            return false;
        }
        self.cancel(ticket.role);
        true
    }
    fn release(&mut self, role: usize) {
        self.drives[role].last_edge = None;
        self.job = None;
        if let Some(profile) = self.profiles[role] {
            self.drives[role].deadline = self.now + u64::from(profile.spec.idle_ms);
        }
    }
    fn advance_post(&mut self, role: usize) {
        self.post = (role + 1 < UNITS).then_some(role + 1);
        self.job = None;
    }
    /// Immediate role-wide stop only. Use cancel_transfer for callbacks.
    pub fn cancel(&mut self, role: usize) {
        if role >= UNITS {
            return;
        }
        if let Some((active, job)) = self.job
            && active == role
        {
            if matches!(job, Job::Seek { .. } | Job::Home) {
                self.drives[role].motion.cylinder = None;
            }
            self.job = None;
        }
        self.drives[role].stop();
        if self.post == Some(role) {
            self.advance_post(role);
        }
    }
    fn fail(&mut self, role: usize, fault: Fault) {
        self.cancel(role);
        let motion = &mut self.drives[role].motion;
        motion.fault = Some(fault);
        motion.cylinder = None;
        if motion.home != Outcome::Pass {
            motion.home = Outcome::Fail;
        }
    }
    /// Preserve the start exclusion deadline and ticket counter across stops.
    pub fn reset(&mut self) {
        self.post = None;
        for role in 0..UNITS {
            self.cancel(role);
        }
    }
    // Controller integrity loss invalidates position on every drive. Keep
    // independent connector faults latched even if the next sample clears.
    fn shutdown(&mut self, signals: &[Signals; UNITS]) {
        self.reset();
        for (role, signal) in signals.iter().enumerate() {
            self.drives[role].motion.cylinder = None;
            if signal.fault && self.profiles[role].is_some() {
                self.fail(role, Fault::Mechanism);
            }
        }
    }

    pub fn fresh_attach(&mut self) {
        self.reset();
        self.post = Some(0);
        for drive in &mut self.drives {
            drive.motion = Motion {
                // USB attachment is no evidence of mechanism repair.
                fault: drive.motion.fault,
                starts: drive.motion.starts,
                runtime_ms: drive.motion.runtime_ms,
                steps: drive.motion.steps,
                ..Motion::default()
            };
        }
    }

    /// Route virtual connector observations through the configured unit map.
    /// A missing configured unit is a local fault, never an alias for unit zero.
    pub fn tick_units(
        &mut self,
        now_ms: u64,
        checks: Checks,
        units: &[Option<Signals>],
    ) -> Result<(), Denied> {
        self.tick(now_ms, checks, self.unit_mapper()(units))
    }

    /// Safety observations use the same connector order as ordinary turns.
    pub fn poll_safety_units(
        &mut self,
        now_ms: u64,
        checks: Checks,
        units: &[Option<Signals>],
    ) -> Result<(), Denied> {
        self.poll_safety(now_ms, checks, self.unit_mapper()(units))
    }

    /// Capture only routing, never pin samples. A queued observation must
    /// read the current connector state after the ticket and deadline checks.
    pub(crate) fn unit_mapper(
        &self,
    ) -> impl Fn(&[Option<Signals>]) -> [Signals; UNITS] + use<UNITS> {
        let connectors = self.profiles.map(|profile| profile.map(Profile::unit));
        move |units| {
            connectors.map(|connector| {
                connector
                    .and_then(|index| units.get(index).copied().flatten())
                    .unwrap_or(Signals {
                        fault: true,
                        ..Signals::default()
                    })
            })
        }
    }

    /// Signals are supplied in logical role order after the fixture maps pins.
    /// One turn issues at most one virtual step. Never catch up in a burst.
    pub fn tick(
        &mut self,
        now_ms: u64,
        checks: Checks,
        signals: [Signals; UNITS],
    ) -> Result<(), Denied> {
        self.observe(now_ms, checks, signals, true)
    }

    /// Independent simulated safety turn. May stop or revoke, never
    /// starts a motor, issues STEP, confirms position or advances POST jobs.
    pub fn poll_safety(
        &mut self,
        now_ms: u64,
        checks: Checks,
        signals: [Signals; UNITS],
    ) -> Result<(), Denied> {
        self.observe(now_ms, checks, signals, false)
    }

    fn observe(
        &mut self,
        now_ms: u64,
        checks: Checks,
        mut signals: [Signals; UNITS],
        foreground: bool,
    ) -> Result<(), Denied> {
        self.pulse = crate::phy::Step::None;
        if self.clock_failed {
            self.reset();
            return Err(Denied::Clock);
        }
        if now_ms < self.now || now_ms > u64::MAX - CLOCK_MARGIN_MS {
            self.shutdown(&signals);
            self.checks = checks;
            self.clock_failed = true;
            self.checks.clock = Outcome::Fail;
            return Err(Denied::Clock);
        }
        let elapsed = now_ms - self.now;
        self.now = now_ms;
        // A later observation can authorize a new lease, but cannot fill
        // a gap in the evidence for an outstanding write.
        if let Some((
            role,
            Job::Transfer {
                access: access @ Access::Write(_),
                generation,
                ..
            },
        )) = self.job
            && !self.permitted(role, access, generation)
        {
            self.release(role);
        }
        for ((drive, previous), current) in
            self.drives.iter_mut().zip(self.signals).zip(&mut signals)
        {
            if matches!(
                drive.motion.motor,
                Motor::Starting | Motor::Settling | Motor::Ready
            ) {
                drive.motion.runtime_ms = drive.motion.runtime_ms.saturating_add(elapsed);
            }
            // A continuous observation may repeat. Once interrupted, require
            // a newer fixture token, even across reset or fresh attach.
            if let Some(token) = current.generation
                && previous.generation != Some(token)
            {
                if drive
                    .highest_generation
                    .is_none_or(|highest| token > highest)
                {
                    drive.highest_generation = Some(token);
                } else {
                    current.generation = None;
                }
            }
            if previous.generation != current.generation {
                drive.evidence_since = now_ms;
                drive.started = None;
                drive.last_edge = None;
                drive.motion.period_ms = None;
                drive.motion.jitter_ms = None;
                drive.motion.spin_up_ms = None;
                drive.motion.rotation = Outcome::Unavailable;
            }
        }
        self.checks = checks;
        self.signals = signals;
        if !checks.safe_to_move() {
            self.shutdown(&signals);
            return Err(Denied::Unsafe);
        }
        for role in 0..UNITS {
            let Some(profile) = self.profiles[role] else {
                continue;
            };
            if self.signals[role].fault {
                self.fail(role, Fault::Mechanism);
                continue;
            }
            // Revoke before accepting INDEX, advancing a job or starting a
            // queued motor. Another owner may have moved the head.
            if !self.signals[role].owner_confirmed {
                self.cancel(role);
                self.drives[role].motion.cylinder = None;
                continue;
            }
            let selected = self.job.is_some_and(|(owner, _)| owner == role);
            // Even a safety-only observation can exhaust inward travel.
            // It cannot assign position or finish a pending home.
            if matches!(self.job, Some((owner, Job::Home)) if owner == role)
                && self.signals[role].track_zero == Some(true)
            {
                self.drives[role].inward_left = 0;
            }
            // Require continuous home confirmation during explicit settling
            // and while POST keeps this drive selected for spin and INDEX.
            if matches!(self.job, Some((owner, Job::ConfirmHome { .. } | Job::Spin | Job::Index { .. })) if owner == role)
                && self.signals[role].track_zero != Some(true)
            {
                self.fail(role, Fault::Sensor);
                continue;
            }
            // Safety polls can veto a Classic step once its sensor deadline
            // arrives. A later good sample cannot erase that contradiction.
            if selected
                && self.post == Some(role)
                && let Some((_, Job::Seek { due, .. })) = self.job
                && now_ms >= due
                && self.signals[role].track_zero
                    != self.drives[role].motion.cylinder.map(|track| track == 0)
            {
                self.fail(role, Fault::Sensor);
                continue;
            }
            let drive = &mut self.drives[role];
            if selected
                && match self.job {
                    Some((_, Job::Index { until })) => now_ms <= until,
                    Some((
                        _,
                        Job::Transfer {
                            until, generation, ..
                        },
                    )) => now_ms < until && self.signals[role].generation == Some(generation),
                    _ => true,
                }
                && self.signals[role].index_edge
                && self.signals[role].generation.is_some()
                && matches!(
                    drive.motion.motor,
                    Motor::Starting | Motor::Settling | Motor::Ready
                )
            {
                drive.index(now_ms, self.post == Some(role));
                // The first edge after reselection clears the displayed period.
                // A contrary revolution still retires older write evidence.
                if drive
                    .motion
                    .period_ms
                    .is_some_and(|period| !nominal(period, profile.spec.rpm))
                {
                    drive.evidence_since = now_ms;
                }
            }
            if now_ms < drive.deadline {
                continue;
            }
            match drive.motion.motor {
                Motor::Starting if foreground => {
                    drive.motion.motor = Motor::Settling;
                    drive.deadline = now_ms + u64::from(profile.spec.settle_ms);
                    self.next_start = self.next_start.max(drive.deadline);
                }
                Motor::Settling if foreground => {
                    // Discard accelerating periods before sampling steady rotation.
                    drive.last_edge = None;
                    drive.motion.period_ms = None;
                    drive.motion.jitter_ms = None;
                    drive.min_period = u64::MAX;
                    drive.max_period = 0;
                    drive.motion.motor = Motor::Ready;
                    drive.evidence_since = now_ms;
                    drive.deadline = now_ms + u64::from(profile.spec.idle_ms);
                }
                Motor::Ready if !selected => drive.stop(),
                _ => {}
            }
        }
        if foreground
            && let Some(role) = self.post
            && self.job.is_none()
        {
            if let Ok(profile) = self.eligible(role) {
                if profile.post_seek == PostSeek::Disabled {
                    // No automatic movement. A later explicit home must establish position.
                    self.advance_post(role);
                } else {
                    self.start_home(role, profile);
                }
            } else {
                if self.profiles[role].is_some() && self.drives[role].motion.fault.is_none() {
                    self.drives[role].motion.home = Outcome::Unavailable;
                }
                self.advance_post(role);
            }
        }
        if let Some((role, job)) = self.job {
            match job {
                Job::Transfer {
                    access,
                    generation,
                    until,
                    ..
                } => {
                    if now_ms >= until || !self.permitted(role, access, generation) {
                        self.release(role);
                    }
                }
                Job::Home | Job::ConfirmHome { .. } | Job::Seek { .. }
                    if now_ms >= self.motion_timeout =>
                {
                    self.fail(role, Fault::Timeout)
                }
                _ if foreground => self.motion_turn(role, job),
                _ => {}
            }
        }
        if foreground
            && now_ms >= self.next_start
            && !self
                .drives
                .iter()
                .any(|drive| matches!(drive.motion.motor, Motor::Starting | Motor::Settling))
            && let Some(role) = (self.first_waiter..UNITS)
                .chain(0..self.first_waiter)
                .find(|&role| self.drives[role].motion.motor == Motor::Queued)
            && let Ok(profile) = self.eligible(role)
        {
            let drive = &mut self.drives[role];
            self.first_waiter = (role + 1) % UNITS;
            drive.started = Some(now_ms);
            drive.deadline = now_ms + u64::from(profile.spec.spin_ms);
            drive.motion.motor = Motor::Starting;
            drive.motion.starts = drive.motion.starts.saturating_add(1);
            drive.motion.spin_up_ms = None;
            drive.motion.period_ms = None;
            drive.motion.jitter_ms = None;
            drive.min_period = u64::MAX;
            drive.max_period = 0;
            let exclusion = (u64::from(profile.spec.spin_ms) + u64::from(profile.spec.settle_ms))
                .max(u64::from(profile.spec.start_gap_ms));
            self.next_start = now_ms + exclusion;
        }
        Ok(())
    }

    fn begin_index(&mut self, role: usize, timeout_ms: u32) {
        self.job = Some((
            role,
            Job::Index {
                until: self.now + u64::from(timeout_ms),
            },
        ));
    }

    fn motion_turn(&mut self, role: usize, job: Job) {
        let Ok(profile) = self.eligible(role) else {
            self.fail(role, Fault::Mechanism);
            return;
        };
        let spec = profile.spec;
        let drive = &mut self.drives[role];
        match job {
            Job::Home if self.now >= drive.next_step_ms => match self.signals[role].track_zero {
                Some(true) => {
                    drive.inward_left = 0;
                    if self.post.is_some() {
                        drive.motion.home = Outcome::Pass;
                        drive.motion.cylinder = Some(0);
                        drive.motion.motor = Motor::Queued;
                        self.job = Some((role, Job::Spin));
                    } else {
                        // Hold ownership through head settling and recheck TRACK0.
                        self.job = Some((
                            role,
                            Job::ConfirmHome {
                                due: self.now + u64::from(spec.settle_ms),
                            },
                        ));
                    }
                }
                Some(false) if drive.inward_left > 0 => {
                    drive.step(self.now, spec.step_ms, drive.inward_left - 1);
                    self.pulse = crate::phy::Step::TowardZero;
                }
                Some(false) => self.fail(role, Fault::Travel),
                None => self.fail(role, Fault::Sensor),
            },
            Job::ConfirmHome { due } if self.now >= due => {
                drive.motion.home = Outcome::Pass;
                drive.motion.cylinder = Some(0);
                drive.evidence_since = self.now;
                self.release(role);
            }
            Job::Spin if drive.motion.motor == Motor::Ready => {
                let target = classic_extent(profile);
                if target == 0 {
                    self.begin_index(role, spec.index_timeout_ms);
                } else {
                    // One deadline covers both legs, even if the scheduler stalls.
                    let worst_step = spec.step_ms.max(CLASSIC_STEP_MS) + spec.settle_ms;
                    self.motion_timeout = self.now
                        + 2 * u64::from(target) * u64::from(worst_step)
                        + OBSERVATION_SLACK_MS;
                    drive.motion.home = Outcome::Skipped;
                    self.job = Some((
                        role,
                        Job::Seek {
                            target,
                            due: self.now,
                        },
                    ));
                }
            }
            // No disk can supply a valid revolution without a current generation.
            // Skip the remaining INDEX wait but preserve the motor start deadline.
            Job::Index { until }
                if self.signals[role].generation.is_none()
                    || drive.motion.period_ms.is_some()
                    || self.now >= until =>
            {
                drive.motion.rotation = if let Some(period) = drive.motion.period_ms {
                    if nominal(period, spec.rpm) {
                        Outcome::Pass
                    } else {
                        Outcome::Warning
                    }
                } else {
                    Outcome::Unavailable
                };
                drive.deadline = self.now + u64::from(spec.idle_ms);
                drive.last_edge = None;
                self.advance_post(role);
            }
            Job::Seek { target, due } if self.now >= due => {
                let Some(current) = drive.motion.cylinder else {
                    self.fail(role, Fault::Sensor);
                    return;
                };
                if self.signals[role].track_zero != Some(current == 0) {
                    self.fail(role, Fault::Sensor);
                } else if current == target {
                    if self.post.is_none() {
                        drive.evidence_since = self.now;
                        self.release(role);
                    } else if target != 0 {
                        // The last outward step already included the reversal settle.
                        self.job = Some((
                            role,
                            Job::Seek {
                                target: 0,
                                due: self.now,
                            },
                        ));
                    } else {
                        // Preserve time to first INDEX but require a fresh
                        // steady revolution after the last step has settled.
                        drive.last_edge = None;
                        drive.motion.period_ms = None;
                        drive.motion.jitter_ms = None;
                        drive.motion.home = Outcome::Pass;
                        drive.evidence_since = self.now;
                        self.begin_index(role, spec.index_timeout_ms);
                    }
                } else {
                    let next = if target < current {
                        current - 1
                    } else {
                        current + 1
                    };
                    drive.motion.cylinder = Some(next);
                    let delay = if self.post.is_some() {
                        classic_delay(profile, target, next)
                    } else if next == target {
                        spec.settle_ms.max(spec.step_ms)
                    } else {
                        spec.step_ms
                    };
                    drive.step(self.now, delay, next);
                    self.pulse = if next < current {
                        crate::phy::Step::TowardZero
                    } else {
                        crate::phy::Step::AwayFromZero
                    };
                    self.job = Some((
                        role,
                        Job::Seek {
                            target,
                            due: drive.next_step_ms,
                        },
                    ));
                }
            }
            _ => {}
        }
    }
    /// An asynchronous oscillator failure invalidates the time base itself.
    /// No elapsed time, fresh observation or callback can be trusted. Only a
    /// new controller lifetime can issue work after this event.
    pub fn clock_loss(&mut self) {
        self.clock_failed = true;
        self.checks.clock = Outcome::Fail;
        self.pulse = crate::phy::Step::None;
        self.reset();
        for drive in &mut self.drives {
            drive.motion.cylinder = None;
        }
    }
}

// IBM-style long seek and incremental return in physical cylinders. Never
// probe capacity by seeking past the configured end of travel.
const CLASSIC_STEP_MS: u32 = 6;
const QUIET_RETURN: u16 = 10;

fn classic_extent(profile: Profile) -> u16 {
    if profile.post_seek != PostSeek::Classic {
        return 0;
    }
    let cylinders = profile.spec.cylinders;
    let excursion = if cylinders >= 80 { 48 } else { 32 };
    excursion.min(cylinders - 1)
}

// Settle before reversing and between the last ten individual return steps.
fn classic_delay(profile: Profile, target: u16, next: u16) -> u32 {
    let cadence = profile.spec.step_ms.max(CLASSIC_STEP_MS);
    if next == target || (target == 0 && next <= QUIET_RETURN) {
        cadence + profile.spec.settle_ms
    } else {
        cadence
    }
}

fn motion_budget(profile: Profile) -> u64 {
    let spec = profile.spec;
    u64::from(spec.cylinders) * u64::from(spec.step_ms)
        + u64::from(spec.settle_ms)
        + OBSERVATION_SLACK_MS
}

impl MotionWake {
    /// One controller lifetime only. Request serials never wrap and each
    /// step or settling turn advances the deadline within a request.
    pub(crate) fn schedule_key(self) -> (u64, u64) {
        (self.request.0.serial, self.due_ms)
    }
}

impl Controller<2> {
    /// The simulated sink rejected a job. No subsequent diagnosis may rely
    /// on the intended step, position or completion of a transfer.
    pub(crate) fn lost_dispatch(&mut self) {
        self.checks.transport = Outcome::Fail;
        self.pulse = crate::phy::Step::None;
        let last = self.signals;
        self.shutdown(&last);
    }

    pub(crate) fn profiles(&self) -> &[Option<Profile>; 2] {
        &self.profiles
    }

    /// Translate once, after admission and any safety revocation. These masks
    /// are bounded by the two-connector capacity checked during Bus recovery.
    pub(crate) fn outputs(&self) -> crate::phy::Job {
        let mut motors = 0;
        for (profile, drive) in self.profiles.iter().zip(&self.drives) {
            if let Some(profile) = profile
                && matches!(
                    drive.motion.motor,
                    Motor::Starting | Motor::Settling | Motor::Ready
                )
            {
                motors |= 1 << profile.unit();
            }
        }
        let (transfer, track_zero_n) = match self.job {
            Some((role, Job::Transfer { access, .. })) => {
                let intent = match access {
                    Access::Read => 1,
                    Access::Write(_) => 2,
                };
                (
                    intent,
                    u8::from(self.signals[role].track_zero != Some(true)),
                )
            }
            _ => (0, 0),
        };
        crate::phy::Job {
            motors,
            select: self.selected_unit().map_or(0, |unit| 1 << unit),
            step: self.pulse as u8,
            transfer,
            track_zero_n,
        }
    }
}

impl<const UNITS: usize> Controller<UNITS> {
    /// Capture only a current read lease, in logical role order.
    pub(crate) fn active_read(&self, role: usize) -> Option<(Ticket, u64)> {
        match self.job {
            Some((
                owner,
                Job::Transfer {
                    ticket,
                    access: Access::Read,
                    ..
                },
            )) if owner == role => Some((ticket, self.now)),
            _ => None,
        }
    }

    pub(crate) fn health_frame(&self, role: usize) -> Option<crate::mechanism::Frame> {
        if self.clock_failed {
            return None;
        }
        let profile = self.profiles.get(role)?.as_ref()?;
        let drive = &self.drives[role];
        let fresh = drive
            .last_edge
            .is_some_and(|edge| self.now - edge < u64::from(profile.spec.index_timeout_ms));
        Some(crate::mechanism::Frame {
            now_ms: self.now,
            generation: self.signals[role].generation,
            motion: drive.motion,
            fresh,
            nominal: drive
                .motion
                .period_ms
                .is_some_and(|period| nominal(period, profile.spec.rpm)),
        })
    }
}

impl Controller<2> {
    // Command admission and completion must use the effective observation,
    // including stale insertion filtering performed by observe().
    pub(crate) fn sample(&self, role: usize) -> Signals {
        self.signals[role]
    }

    /// Called only after motion settles. Even a zero-distance seek must
    /// agree with the sensor before the caller reports success.
    pub(crate) fn confirm_position(&mut self, role: usize) -> Result<(), Denied> {
        if self.signals[role].track_zero
            != self.drives[role]
                .motion
                .cylinder
                .map(|cylinder| cylinder == 0)
        {
            self.fail(role, Fault::Sensor);
            return Err(Denied::Unsafe);
        }
        Ok(())
    }

    pub(crate) fn valid_since(&self, role: usize) -> u64 {
        self.drives[role].evidence_since
    }

    pub(crate) fn holds(&self, ticket: Ticket) -> bool {
        matches!(self.job, Some((_, Job::Transfer { ticket: active, .. })) if active == ticket)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_ticket_cannot_be_reissued_after_reset_or_attach() {
        let checks = Checks {
            clock: Outcome::Pass,
            memory: Outcome::Pass,
            config: Outcome::Pass,
            storage: Outcome::Pass,
            journal: Outcome::Pass,
            transport: Outcome::Pass,
            compatibility: Outcome::Pass,
            write_gate_control: Outcome::Pass,
        };
        let mut controller = Controller::new([None], 1, checks).unwrap();
        controller.serial = u64::MAX - 1;
        let last = controller.issue_ticket(0).unwrap();
        assert_eq!(last.serial, u64::MAX);
        controller.reset();
        assert_eq!(controller.issue_ticket(0), Err(Denied::Unavailable));
        controller.fresh_attach();
        assert_eq!(controller.issue_ticket(0), Err(Denied::Unavailable));
        assert_eq!(controller.serial, last.serial);
    }
}
