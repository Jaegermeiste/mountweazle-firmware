// SPDX-License-Identifier: MIT
//! Controller-only metrics accompanying one simulated diagnostic mount.
use super::{Error, Monitor, Number, Privacy, Reports, Text, Thresholds, Timeline, freeze_into};
use crate::{
    health::{Attribute, Observations, Reading},
    phy::Bus,
};
use core::fmt::Write;

/// The caller supplies a single coherent measurement window. Origin fields
/// constrain admission even when all exported identifiers are withheld.
pub struct Sample {
    pub controller: u64,
    pub boot: u64,
    pub attach: u64,
    pub uptime_ms: u64,
    pub values: Observations,
}

pub struct Snapshot<'a> {
    pub status: &'a [u8],
    pub reports: Reports<'a>,
}

impl Sample {
    /// All three sectors share a timestamp and sequence. Discard the contents
    /// of the caller's scratch buffers on any failure.
    pub fn freeze<'a>(
        &self,
        [status, stats, media]: [&'a mut [u8]; 3],
        bus: &Bus,
        monitors: [Option<&Monitor>; 2],
        clock: &mut Timeline,
        privacy: Privacy,
        limits: Thresholds,
    ) -> Result<Snapshot<'a>, Error> {
        status.fill(0);
        for monitor in monitors.into_iter().flatten() {
            let (_, id) = monitor.binding();
            if (id.controller, id.boot, id.attach) != (self.controller, self.boot, self.attach) {
                return Err(Error::Binding);
            }
        }

        let mut preview = Timeline { ..*clock };
        let reports = freeze_into([stats, media], bus, monitors, &mut preview, privacy, limits)?;
        if preview.last_ms != self.uptime_ms {
            return Err(Error::Observation);
        }

        let mut out = Text::new(status);
        write!(
            out,
            "MW1 boot={} snapshot={} uptime_ms={}\r\n",
            reports.boot_id, reports.generation, self.uptime_ms
        )?;
        // Keep the anchor separate from the projected UTC in STATS. A host
        // correction must never change a previous mount or determine ordering.
        write!(
            out,
            "sync_uptime_ms={} sync_utc_ms={}\r\n",
            Number(preview.anchor.map(|anchor| anchor.uptime_ms)),
            Number(preview.anchor.map(|anchor| anchor.utc_ms))
        )?;
        out.write_str("Controller\tUnit\tSource\tValue\r\n")?;
        for attribute in [
            Attribute::ResetCause,
            Attribute::IdlePermille,
            Attribute::StackPeakBytes,
            Attribute::DmaErrors,
            Attribute::UsbErrors,
            Attribute::ClockHz,
            Attribute::FlashErases,
            Attribute::TemperatureMilliC,
            Attribute::SupplyMv,
        ] {
            let (name, unit) = attribute.metadata();
            let name = name.strip_prefix("controller.").unwrap_or(name);
            let unit = if attribute == Attribute::TemperatureMilliC {
                "mC"
            } else {
                unit
            };
            let (source, value) = match self.values.read(attribute) {
                Reading::Direct(value) => ("direct", Some(value)),
                Reading::Derived(value) => ("derived", Some(value)),
                Reading::Unavailable => ("NA", None),
            };
            write!(out, "{name}\t{unit}\t{source}\t{}\r\n", Number(value))?;
        }
        // Matching evidence belongs to a specific unit, instance and complete
        // profile. Neither field grants permission for a live write.
        out.write_str("Role\tUnit\tProfileWrite\tMatched\r\n")?;
        for (role, profile) in ["A", "B"].into_iter().zip(bus.profiles()) {
            if let Some(profile) = profile {
                let declared = if profile.declared().writable {
                    "yes"
                } else {
                    "no"
                };
                let matched = if profile.tested() { "yes" } else { "no" };
                write!(out, "{role}\t{}\t{declared}\t{matched}\r\n", profile.unit())?;
            }
        }
        *clock = preview;
        Ok(Snapshot {
            status: out.finish(),
            reports,
        })
    }
}
