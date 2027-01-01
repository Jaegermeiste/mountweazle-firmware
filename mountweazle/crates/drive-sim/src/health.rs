// SPDX-License-Identifier: MIT
//! Local-only observations. Nothing here samples a sensor or supplies wall time.
#[path = "health_checkpoint.rs"]
pub mod checkpoint;
#[path = "health_export.rs"]
pub mod export;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
    Warning,
    #[default]
    Skipped,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checks {
    pub clock: Outcome,
    pub memory: Outcome,
    pub config: Outcome,
    pub storage: Outcome,
    pub journal: Outcome,
    pub transport: Outcome,
    /// Fixture verdict on persistent layout and firmware compatibility.
    pub compatibility: Outcome,
    /// Independent confirmation that the physical gate can be held inactive.
    pub write_gate_control: Outcome,
}
impl Checks {
    pub fn safe_to_move(self) -> bool {
        [
            self.clock,
            self.memory,
            self.config,
            self.storage,
            self.transport,
            self.compatibility,
            self.write_gate_control,
        ]
        .into_iter()
        .all(|status| status == Outcome::Pass)
    }
    pub fn durable(self) -> bool {
        self.journal == Outcome::Pass
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    Direct(u64),
    Derived(u64),
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribute {
    ResetCause,
    IdlePermille,
    StackPeakBytes,
    DmaErrors,
    UsbErrors,
    ClockHz,
    FlashErases,
    TemperatureMilliC,
    SupplyMv,
    MotorCurrentMa,
    Rpm,
    IndexJitterUs,
    SpinUpMs,
    MotorRuntimeMs,
    MediaSamples,
    MediaFailures,
}

impl Attribute {
    /// Local model identifiers and units only. Do not serialize enum ordinals.
    pub const fn metadata(self) -> (&'static str, &'static str) {
        use Attribute::*;
        match self {
            ResetCause => ("controller.reset_cause", "code"),
            IdlePermille => ("controller.idle", "permille"),
            StackPeakBytes => ("controller.stack_peak", "bytes"),
            DmaErrors => ("controller.dma_errors", "count"),
            UsbErrors => ("controller.usb_errors", "count"),
            ClockHz => ("controller.clock", "Hz"),
            FlashErases => ("controller.flash_erases", "count"),
            TemperatureMilliC => ("controller.temperature", "m°C"),
            SupplyMv => ("controller.supply", "mV"),
            MotorCurrentMa => ("mechanism.motor_current", "mA"),
            Rpm => ("mechanism.speed", "rpm"),
            IndexJitterUs => ("mechanism.index_jitter", "µs"),
            SpinUpMs => ("mechanism.spin_up", "ms"),
            MotorRuntimeMs => ("mechanism.motor_runtime", "ms"),
            MediaSamples => ("media.samples", "count"),
            MediaFailures => ("media.failures", "count"),
        }
    }
}

#[derive(Default)]
pub struct Observations {
    pub reset_cause: Option<u32>,
    pub idle_and_total_cycles: Option<(u32, u32)>,
    pub stack_peak_bytes: Option<u32>,
    pub dma_errors: Option<u32>,
    pub usb_errors: Option<u32>,
    pub clock_hz: Option<u32>,
    pub flash_erases: Option<u32>,
}
impl Observations {
    pub fn read(&self, attribute: Attribute) -> Reading {
        use Attribute::*;
        match attribute {
            ResetCause => self.reset_cause,
            StackPeakBytes => self.stack_peak_bytes,
            DmaErrors => self.dma_errors,
            UsbErrors => self.usb_errors,
            ClockHz => self.clock_hz,
            FlashErases => self.flash_erases,
            IdlePermille => {
                return match self.idle_and_total_cycles {
                    Some((idle, total)) if total > 0 && idle <= total => {
                        Reading::Derived(u64::from(idle) * 1000 / u64::from(total))
                    }
                    _ => Reading::Unavailable,
                };
            }
            _ => None,
        }
        .map_or(Reading::Unavailable, |value| {
            Reading::Direct(u64::from(value))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub controller: u64,
    pub boot: u64,
    pub attach: u64,
    pub mechanism: u64,
    pub media_session: Option<u64>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Privacy {
    pub controller: bool,
    pub mechanism: bool,
    pub media_session: bool,
}

/// Original driverless time observation. No host identifier is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostAnchor {
    pub uptime_ms: u64,
    pub utc_ms: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Stamp {
    pub sequence: u64,
    pub uptime_ms: u64,
    pub host_anchor: Option<HostAnchor>,
    pub host_utc_ms: Option<u64>,
    pub boot: u64,
    pub attach: u64,
    pub controller: Option<u64>,
    pub mechanism: Option<u64>,
    pub media_session: Option<u64>,
}

impl Stamp {
    /// V1 stores boot-relative time only. A corrected wall clock must never
    /// reorder events or leak optional identifiers into the journal.
    pub fn journal_event(
        &self,
        kind: mountweazle_core::events::Kind,
    ) -> Option<mountweazle_core::events::Event> {
        Some(mountweazle_core::events::Event {
            kind,
            boot_id: self.boot.try_into().ok()?,
            sequence: self.sequence.try_into().ok()?,
            uptime_us: self.uptime_ms.checked_mul(1000)?,
        })
    }
}

#[derive(Default)]
pub struct Timeline {
    origin: Option<(u64, u64)>,
    last_ms: u64,
    sequence: u64,
    anchor: Option<HostAnchor>,
}
impl Timeline {
    fn accepts(&self, now_ms: u64, id: Identity) -> bool {
        now_ms >= self.last_ms
            && self
                .origin
                .is_none_or(|prior| prior == (id.controller, id.boot))
    }

    /// Bind even a pre-first-event synchronization to this controller boot.
    /// None withdraws time without changing any previously returned stamp.
    pub fn synchronize(&mut self, now_ms: u64, id: Identity, host_utc_ms: Option<u64>) -> bool {
        if !self.accepts(now_ms, id) {
            return false;
        }
        self.origin = Some((id.controller, id.boot));
        self.last_ms = now_ms;
        self.anchor = host_utc_ms.map(|utc_ms| HostAnchor {
            uptime_ms: now_ms,
            utc_ms,
        });
        true
    }
    pub fn stamp(&mut self, now_ms: u64, id: Identity, privacy: Privacy) -> Option<Stamp> {
        if !self.accepts(now_ms, id) {
            return None;
        }
        self.sequence = self.sequence.checked_add(1)?;
        self.origin = Some((id.controller, id.boot));
        self.last_ms = now_ms;
        Some(Stamp {
            sequence: self.sequence,
            uptime_ms: now_ms,
            host_anchor: self.anchor,
            host_utc_ms: self
                .anchor
                .and_then(|anchor| anchor.utc_ms.checked_add(now_ms - anchor.uptime_ms)),
            boot: id.boot,
            attach: id.attach,
            controller: privacy.controller.then_some(id.controller),
            mechanism: privacy.mechanism.then_some(id.mechanism),
            media_session: id.media_session.filter(|_| privacy.media_session),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trend {
    Unknown,
    Normal,
    Marginal,
    MultipleMediaFailures,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct History {
    id: Identity,
    epoch: u64,
    session_samples: u32,
    session_failures: u32,
    samples: u32,
    failures: u32,
    first_failed_medium: Option<u64>,
    multiple: bool,
}
/// Capture when dispatching work. Consumed by completion, never exported.
#[must_use]
pub struct ObservationTicket {
    id: Identity,
    epoch: u64,
}

impl History {
    pub fn new(id: Identity) -> Self {
        Self {
            id,
            epoch: 0,
            session_samples: 0,
            session_failures: 0,
            samples: 0,
            failures: 0,
            first_failed_medium: None,
            multiple: false,
        }
    }
    pub fn counts(&self) -> (u32, u32) {
        (self.samples, self.failures)
    }
    pub fn identity(&self) -> Identity {
        self.id
    }
    /// Counts since the last identity transition or explicit statistics reset.
    pub fn session_counts(&self) -> (u32, u32) {
        (self.session_samples, self.session_failures)
    }

    /// No active disk is different from a disk with zero failures.
    pub fn read(&self, attribute: Attribute) -> Reading {
        match (self.id.media_session, attribute) {
            (Some(_), Attribute::MediaSamples) => Reading::Derived(self.session_samples.into()),
            (Some(_), Attribute::MediaFailures) => Reading::Derived(self.session_failures.into()),
            _ => Reading::Unavailable,
        }
    }

    pub fn begin_observation(&self) -> ObservationTicket {
        ObservationTicket {
            id: self.id,
            epoch: self.epoch,
        }
    }

    /// Reject delayed results before updating either scope or correlation.
    /// Caller retains the prior snapshot. Distinct sessions alone do not
    /// establish distinct disks. Only confirmed media keys count here.
    #[must_use]
    pub fn record(
        &mut self,
        ticket: ObservationTicket,
        failed: bool,
        confirmed_medium: Option<u64>,
    ) -> bool {
        if ticket.id != self.id || ticket.epoch != self.epoch {
            return false;
        }
        self.session_samples = self.session_samples.saturating_add(1);
        self.session_failures = self.session_failures.saturating_add(u32::from(failed));
        self.samples = self.samples.saturating_add(1);
        if failed {
            self.failures = self.failures.saturating_add(1);
            if let Some(key) = self.id.media_session.and(confirmed_medium) {
                self.multiple |= *self.first_failed_medium.get_or_insert(key) != key;
            }
        }
        true
    }
    pub fn trend(&self, min_samples: u32, min_failures: u32) -> Trend {
        if min_samples == 0 || min_failures == 0 || self.samples < min_samples {
            Trend::Unknown
        } else if self.failures < min_failures {
            Trend::Normal
        } else if self.multiple {
            Trend::MultipleMediaFailures
        } else {
            Trend::Marginal
        }
    }
    pub fn new_session(&mut self, next: Identity) -> Option<Self> {
        if next.controller != self.id.controller || next == self.id {
            return None;
        }
        self.transition(next, next.mechanism != self.id.mechanism)
    }

    pub fn reset_stats(&mut self) -> Option<Self> {
        self.transition(self.id, true)
    }

    fn transition(&mut self, next: Identity, clear_mechanism: bool) -> Option<Self> {
        let epoch = self.epoch.checked_add(1)?;
        let prior = *self;
        *self = Self {
            id: next,
            epoch,
            session_samples: 0,
            session_failures: 0,
            ..if clear_mechanism {
                Self::new(next)
            } else {
                prior
            }
        };
        Some(prior)
    }
}

/// Public projection of one mechanism history. Internal correlation keys
/// and raw identities never leave History through this interface.
#[derive(Debug, PartialEq, Eq)]
pub struct HealthSnapshot {
    pub stamp: Stamp,
    pub samples: u32,
    pub failures: u32,
    pub session_samples: u32,
    pub session_failures: u32,
    pub trend: Trend,
}

impl History {
    /// Bind the timestamp to the recorded instance, even when returning an
    /// archived history after replacement. No caller-supplied identity.
    pub fn snapshot(
        &self,
        timeline: &mut Timeline,
        now_ms: u64,
        privacy: Privacy,
        min_samples: u32,
        min_failures: u32,
    ) -> Option<HealthSnapshot> {
        Some(HealthSnapshot {
            stamp: timeline.stamp(now_ms, self.id, privacy)?,
            samples: self.samples,
            failures: self.failures,
            session_samples: self.session_samples,
            session_failures: self.session_failures,
            trend: self.trend(min_samples, min_failures),
        })
    }
}

impl Checks {
    /// Apply the shared flash owner's verdict to this safety sample. A busy
    /// queue is normal. Neither idle nor pending proves journal POST passed.
    pub fn with_journal_state(mut self, state: mountweazle_core::flash_service::State) -> Self {
        if matches!(
            state,
            mountweazle_core::flash_service::State::VolatileOnly(_)
        ) {
            self.journal = Outcome::Fail;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exhausted_epoch_cannot_wrap_or_discard_history() {
        let mut history = History::new(Identity {
            controller: 1,
            boot: 2,
            attach: 3,
            mechanism: 4,
            media_session: None,
        });
        history.epoch = u64::MAX;
        assert!(history.record(history.begin_observation(), true, None));
        let before = history;
        assert_eq!(history.reset_stats(), None);
        assert_eq!(history, before);
    }
}
