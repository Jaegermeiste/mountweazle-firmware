// SPDX-License-Identifier: MIT
//! Local, immutable mount snapshots. No diagnostic reads feed mechanism history.
use super::{Checks, Identity, Outcome, Privacy, Reading, Stamp, Timeline, Trend};
use crate::{
    controller::Fault,
    mechanism::{Monitor, Report, Thresholds},
    phy::Bus,
};
use core::fmt::{self, Write};
use mountweazle_core::diagnostic_fat::{Reports, Sector};

#[path = "health_status.rs"]
pub mod status;

const STATS: usize = 3;
const MEDIA: usize = 4;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Binding,
    Observation,
    Width,
    Capacity,
}

/// Caller supplies one workspace per live mount. The returned slices hold
/// the borrow until the volume and all other consumers have released it.
pub struct Workspace {
    stats: Sector,
    media: Sector,
}

impl Workspace {
    pub const fn empty() -> Self {
        Self {
            stats: [0; size_of::<Sector>()],
            media: [0; size_of::<Sector>()],
        }
    }

    pub fn freeze(
        &mut self,
        bus: &Bus,
        monitors: [Option<&Monitor>; 2],
        clock: &mut Timeline,
        privacy: Privacy,
        limits: Thresholds,
    ) -> Result<Reports<'_>, Error> {
        freeze_into(
            [&mut self.stats, &mut self.media],
            bus,
            monitors,
            clock,
            privacy,
            limits,
        )
    }
}

/// Render directly into caller-owned STATS and MEDIA buffers. Only the returned
/// slices are publishable. A short buffer never advances the snapshot clock.
pub fn freeze_into<'a>(
    [stats, media]: [&'a mut [u8]; 2],
    bus: &Bus,
    monitors: [Option<&Monitor>; 2],
    clock: &mut Timeline,
    privacy: Privacy,
    limits: Thresholds,
) -> Result<Reports<'a>, Error> {
    stats.fill(0);
    media.fill(0);
    let mut draft = Draft::new(stats, media);
    let mut binding: Option<Identity> = None;
    let mut staged = None;

    for (role, monitor) in monitors.into_iter().enumerate() {
        if monitor.is_some() != bus.profiles()[role].is_some() {
            return Err(Error::Binding);
        }
        let Some(monitor) = monitor else {
            continue;
        };
        let (owner, id) = monitor.binding();
        if owner != role {
            return Err(Error::Binding);
        }
        if let Some(first) = binding
            && ((first.controller, first.boot, first.attach) != (id.controller, id.boot, id.attach)
                || first.mechanism == id.mechanism)
        {
            return Err(Error::Binding);
        }
        // Each role sees the same pre-snapshot sequence and anchor. Publish
        // exactly one advance only after both files fit and all roles agree.
        let mut preview = Timeline { ..*clock };
        let report = monitor
            .report(bus.controller(), &mut preview, privacy, limits)
            .ok_or(Error::Observation)?;
        if binding.is_none() {
            draft.start(&report.history.stamp, bus.controller().diagnostics())?;
            binding = Some(id);
        }
        draft.append(["A", "B"][role], &report, id.media_session.is_some())?;
        staged = Some(preview);
    }
    draft.publish(clock, staged)
}

// Nothing escapes until all configured roles have been rendered successfully.
struct Draft<'a> {
    stats: Text<'a>,
    media: Text<'a>,
    reports: Reports<'a>,
}

impl<'a> Draft<'a> {
    fn new(stats: &'a mut [u8], media: &'a mut [u8]) -> Self {
        Self {
            stats: Text::new(stats),
            media: Text::new(media),
            reports: Reports::default(),
        }
    }

    fn start(&mut self, stamp: &Stamp, checks: Checks) -> Result<(), Error> {
        self.reports.boot_id = stamp.boot.try_into().map_err(|_| Error::Width)?;
        self.reports.generation = stamp.sequence.try_into().map_err(|_| Error::Width)?;
        headers(&mut self.stats, &mut self.media, stamp, checks).map_err(Error::from)
    }

    fn append(&mut self, label: &str, report: &Report, session: bool) -> Result<(), Error> {
        rows(&mut self.stats, &mut self.media, label, report, session).map_err(Error::from)
    }

    fn publish(
        mut self,
        clock: &mut Timeline,
        staged: Option<Timeline>,
    ) -> Result<Reports<'a>, Error> {
        *clock = staged.ok_or(Error::Binding)?;
        self.reports.files[STATS] = self.stats.finish();
        self.reports.files[MEDIA] = self.media.finish();
        Ok(self.reports)
    }
}

struct Text<'a> {
    bytes: &'a mut [u8],
    used: usize,
}
impl<'a> Text<'a> {
    fn finish(self) -> &'a [u8] {
        &self.bytes[..self.used]
    }
    fn new(bytes: &'a mut [u8]) -> Self {
        let limit = bytes.len().min(size_of::<Sector>());
        Self {
            bytes: &mut bytes[..limit],
            used: 0,
        }
    }
}
impl Write for Text<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let out = self.bytes[self.used..]
            .get_mut(..text.len())
            .ok_or(fmt::Error)?;
        out.copy_from_slice(text.as_bytes());
        self.used += text.len();
        Ok(())
    }
}
impl From<fmt::Error> for Error {
    fn from(_: fmt::Error) -> Self {
        Self::Capacity
    }
}

// Only explicitly approved fields are formatted. Never use a Debug dump.
struct Number(Option<u64>);
impl fmt::Display for Number {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(value) => write!(out, "{value}"),
            None => out.write_str("-"),
        }
    }
}

fn outcome(result: Outcome) -> &'static str {
    match result {
        Outcome::Pass => "PASS",
        Outcome::Fail => "FAIL",
        Outcome::Warning => "WARN",
        Outcome::Skipped => "SKIP",
        Outcome::Unavailable => "NA",
    }
}

fn reading(value: Reading) -> Number {
    Number(match value {
        Reading::Direct(value) | Reading::Derived(value) => Some(value),
        Reading::Unavailable => None,
    })
}

fn headers<'a>(
    stats: &mut Text<'a>,
    media: &mut Text<'a>,
    stamp: &Stamp,
    checks: Checks,
) -> fmt::Result {
    for file in [&mut *stats, &mut *media] {
        write!(
            file,
            "MW1 boot={} snapshot={} uptime_ms={}\r\n",
            stamp.boot, stamp.sequence, stamp.uptime_ms
        )?;
    }
    write!(
        stats,
        "controller={} attach={} host_utc_ms={}\r\n",
        Number(stamp.controller),
        stamp.attach,
        Number(stamp.host_utc_ms)
    )?;
    stats.write_str("clock\tram\tconfig\tstore\tlog\tusb\tlayout\tgate\r\n")?;
    write!(
        stats,
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\r\n",
        outcome(checks.clock),
        outcome(checks.memory),
        outcome(checks.config),
        outcome(checks.storage),
        outcome(checks.journal),
        outcome(checks.transport),
        outcome(checks.compatibility),
        outcome(checks.write_gate_control)
    )?;
    stats.write_str("Drive\tID\tHome\tRotation\tFault\tLifetimeStarts\tSteps\tMotor_ms\r\n")?;
    media.write_str("Drive\tSession\tReads\tFailed\tAllReads\tAllFailed\tTrend\tLastRead_ms\tRPM\tJitter_us\tSpin_ms\tStartup\tStability\r\n")
}

fn fault_label(fault: Option<Fault>) -> &'static str {
    match fault {
        None => "-",
        Some(Fault::Mechanism) => "mechanism",
        Some(Fault::Sensor) => "sensor",
        Some(Fault::Timeout) => "timeout",
        Some(Fault::Travel) => "travel",
    }
}
fn trend_label(trend: Trend) -> &'static str {
    match trend {
        Trend::Unknown => "unknown",
        Trend::Normal => "normal",
        Trend::Marginal => "marginal",
        Trend::MultipleMediaFailures => "multi-disk",
    }
}
fn rows(
    stats: &mut Text<'_>,
    media: &mut Text<'_>,
    label: &str,
    report: &Report,
    session: bool,
) -> fmt::Result {
    let history = &report.history;
    let fault = fault_label(report.fault);
    let trend = trend_label(history.trend);
    let usage = report.lifetime;
    write!(
        stats,
        "{label}\t{}\t{}\t{}\t{fault}\t{}\t{}\t{}\r\n",
        Number(history.stamp.mechanism),
        outcome(report.home),
        outcome(report.rotation_post),
        usage.starts,
        usage.steps,
        usage.runtime_ms
    )?;
    write!(
        media,
        "{label}\t{}\t{}\t{}\t{}\t{}\t{trend}\t{}\t{}\t{}\t{}\t{}\t{}\r\n",
        Number(history.stamp.media_session),
        Number(session.then_some(history.session_samples.into())),
        Number(session.then_some(history.session_failures.into())),
        history.samples,
        history.failures,
        Number(report.last_read_ms),
        reading(report.speed),
        reading(report.jitter),
        reading(report.spin_up),
        outcome(report.startup),
        outcome(report.stability)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::{HealthSnapshot, checkpoint::Usage};

    #[test]
    fn maximum_two_drive_fields_fit_and_overflow_is_explicit() {
        let mut report = Report {
            history: HealthSnapshot {
                stamp: Stamp {
                    sequence: u32::MAX.into(),
                    boot: u32::MAX.into(),
                    uptime_ms: u64::MAX,
                    host_anchor: None,
                    host_utc_ms: Some(u64::MAX),
                    attach: u64::MAX,
                    controller: Some(u64::MAX),
                    mechanism: Some(u64::MAX),
                    media_session: Some(u64::MAX),
                },
                samples: u32::MAX,
                failures: u32::MAX,
                session_samples: u32::MAX,
                session_failures: u32::MAX,
                trend: Trend::MultipleMediaFailures,
            },
            home: Outcome::Warning,
            rotation_post: Outcome::Warning,
            fault: Some(Fault::Mechanism),
            runtime_ms: u64::MAX,
            lifetime: Usage {
                starts: u32::MAX,
                steps: u32::MAX,
                runtime_ms: u64::MAX,
            },
            spin_up: Reading::Derived(u64::MAX),
            speed: Reading::Derived(60000),
            jitter: Reading::Derived(u64::MAX),
            startup: Outcome::Warning,
            stability: Outcome::Warning,
            last_read_ms: Some(u64::MAX),
        };
        let checks = Checks {
            clock: Outcome::Pass,
            memory: Outcome::Fail,
            config: Outcome::Warning,
            storage: Outcome::Skipped,
            journal: Outcome::Fail,
            transport: Outcome::Pass,
            compatibility: Outcome::Pass,
            write_gate_control: Outcome::Pass,
        };
        let mut workspace = Workspace::empty();
        let mut draft = Draft::new(&mut workspace.stats, &mut workspace.media);
        let stamp = &mut report.history.stamp;
        stamp.sequence += 1;
        assert_eq!(draft.start(stamp, checks), Err(Error::Width));
        stamp.sequence -= 1;
        stamp.boot += 1;
        assert_eq!(draft.start(stamp, checks), Err(Error::Width));
        stamp.boot -= 1;
        draft.start(stamp, checks).unwrap();
        // Every truncated header must fail, even on a field boundary.
        for capacity in 0..draft.stats.used {
            let mut small = [0; 512];
            let mut other = [0; 512];
            let mut truncated = Draft::new(&mut small[..capacity], &mut other);
            assert_eq!(truncated.start(stamp, checks), Err(Error::Capacity));
        }
        for label in ["A", "B"] {
            draft.append(label, &report, true).unwrap();
        }
        let lengths = (draft.stats.used, draft.media.used);
        assert_eq!(draft.append("C", &report, true), Err(Error::Capacity));
        assert!(matches!(
            draft.publish(&mut Timeline::default(), None),
            Err(Error::Binding)
        ));
        assert_eq!(lengths, (485, 493));

        let mut valid = Draft::new(&mut workspace.stats, &mut workspace.media);
        valid.start(&report.history.stamp, checks).unwrap();
        for label in ["A", "B"] {
            valid.append(label, &report, true).unwrap();
        }
        let published = valid
            .publish(&mut Timeline::default(), Some(Timeline::default()))
            .unwrap();
        assert_eq!(published.boot_id, u32::MAX);
        assert_eq!(published.generation, u32::MAX);
        assert_eq!(
            (published.files[STATS].len(), published.files[MEDIA].len()),
            lengths
        );
    }

    #[test]
    fn stable_fault_and_trend_labels() {
        assert_eq!(fault_label(None), "-");
        assert_eq!(trend_label(Trend::Unknown), "unknown");
        assert_eq!(outcome(Outcome::Unavailable), "NA");
        let mut field = [0; 1];
        let mut value = Text::new(&mut field);
        write!(value, "{}", reading(Reading::Unavailable)).unwrap();
        assert_eq!(value.finish(), b"-");
        assert_eq!(fault_label(Some(Fault::Sensor)), "sensor");
        assert_eq!(fault_label(Some(Fault::Travel)), "travel");
        assert_eq!(fault_label(Some(Fault::Timeout)), "timeout");
        assert_eq!(trend_label(Trend::Normal), "normal");
        assert_eq!(trend_label(Trend::Marginal), "marginal");
    }
}
