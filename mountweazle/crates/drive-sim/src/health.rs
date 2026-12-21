// SPDX-License-Identifier: MIT
//! Local-only observations. Nothing here samples a sensor or supplies wall time.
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
}
impl Checks {
    pub fn safe_to_move(self) -> bool {
        [
            self.clock,
            self.memory,
            self.config,
            self.storage,
            self.transport,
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

#[derive(Debug, PartialEq, Eq)]
pub struct Stamp {
    pub sequence: u64,
    pub uptime_ms: u64,
    pub host_utc_ms: Option<u64>,
    pub boot: u64,
    pub attach: u64,
    pub controller: Option<u64>,
    pub mechanism: Option<u64>,
    pub media_session: Option<u64>,
}

#[derive(Default)]
pub struct Timeline {
    origin: Option<(u64, u64)>,
    last_ms: u64,
    sequence: u64,
    anchor: Option<(u64, u64)>,
}
impl Timeline {
    /// One per boot. Host UTC may move backwards without changing event order.
    pub fn synchronize(&mut self, now_ms: u64, host_utc_ms: u64) -> bool {
        if now_ms < self.last_ms {
            return false;
        }
        self.last_ms = now_ms;
        self.anchor = Some((now_ms, host_utc_ms));
        true
    }
    pub fn stamp(&mut self, now_ms: u64, id: Identity, privacy: Privacy) -> Option<Stamp> {
        let origin = (id.controller, id.boot);
        if now_ms < self.last_ms || self.origin.is_some_and(|prior| prior != origin) {
            return None;
        }
        self.sequence = self.sequence.checked_add(1)?;
        self.origin = Some(origin);
        self.last_ms = now_ms;
        Some(Stamp {
            sequence: self.sequence,
            uptime_ms: now_ms,
            host_utc_ms: self
                .anchor
                .and_then(|(base, utc)| utc.checked_add(now_ms - base)),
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
    samples: u32,
    failures: u32,
    first_failed_medium: Option<u64>,
    multiple: bool,
}
impl History {
    pub fn new(id: Identity) -> Self {
        Self {
            id,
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
    /// Caller retains the prior snapshot. Distinct sessions alone do not
    /// establish distinct disks. Only confirmed media keys count here.
    pub fn record(&mut self, failed: bool, confirmed_medium: Option<u64>) {
        self.samples = self.samples.saturating_add(1);
        if failed {
            self.failures = self.failures.saturating_add(1);
            if let Some(key) = confirmed_medium {
                self.multiple |= *self.first_failed_medium.get_or_insert(key) != key;
            }
        }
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
        let prior = *self;
        if next.mechanism != self.id.mechanism {
            *self = Self::new(next);
        } else {
            self.id = next;
        }
        Some(prior)
    }
    pub fn reset_stats(&mut self) -> Self {
        core::mem::replace(self, Self::new(self.id))
    }
}

/// Public projection of one mechanism history. Internal correlation keys
/// and raw identities never leave History through this interface.
#[derive(Debug, PartialEq, Eq)]
pub struct HealthSnapshot {
    pub stamp: Stamp,
    pub samples: u32,
    pub failures: u32,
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
            trend: self.trend(min_samples, min_failures),
        })
    }
}
