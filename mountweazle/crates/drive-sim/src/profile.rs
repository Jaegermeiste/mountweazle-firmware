// SPDX-License-Identifier: MIT
//! Trusted limits and simulated validation evidence are separate from user declarations.
use mountweazle_core::settings;
pub use settings::PostSeek;

/// Synthetic scheduler clock budget, not a mechanism rating.
const MAX_INTERVAL_MS: u32 = 60_000;
pub const MAX_CATALOG: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mechanism {
    pub cylinders: u16,
    pub heads: u8,
    pub step_ms: u32,
    pub settle_ms: u32,
    pub spin_ms: u32,
    pub start_gap_ms: u32,
    pub idle_ms: u32,
    pub index_timeout_ms: u32,
    pub rpm: u16,
    pub writable: bool,
}

/// Values are deliberately synthetic. They must never be copied to a board.
pub const BENCH: Mechanism = Mechanism {
    cylinders: 80,
    heads: 2,
    step_ms: 4,
    settle_ms: 12,
    spin_ms: 500,
    start_gap_ms: 600,
    idle_ms: 2000,
    index_timeout_ms: 500,
    rpm: 300,
    writable: false,
};

#[derive(Clone, Copy, Debug)]
pub struct Envelope {
    pub cylinders: u16,
    pub heads: u8,
    pub min_step_ms: u32,
    pub min_settle_ms: u16,
    pub max_settle_ms: u16,
    pub min_spin_ms: u32,
    pub min_gap_ms: u32,
    pub rpm: u16,
    pub writes_supported: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    Settings,
    Topology,
    Profile,
    Timing,
    Capability,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    pub(crate) unit: usize,
    pub(crate) spec: Mechanism,
    tested: bool,
    pub(crate) post_seek: PostSeek,
}

impl Profile {
    /// Evidence comes from the trusted fixture for this unit. Changing any
    /// effective field invalidates it. No evidence here qualifies hardware.
    pub fn checked(
        unit: usize,
        spec: Mechanism,
        limit: Envelope,
        tested_for_unit: Option<Mechanism>,
    ) -> Result<Self, Invalid> {
        if spec.cylinders == 0
            || spec.cylinders > limit.cylinders
            || spec.heads == 0
            || spec.heads > limit.heads
            || spec.rpm == 0
            || spec.rpm != limit.rpm
            || (spec.writable && !limit.writes_supported)
        {
            return Err(Invalid::Capability);
        }
        let intervals = [
            spec.step_ms,
            spec.settle_ms,
            spec.spin_ms,
            spec.start_gap_ms,
            spec.idle_ms,
            spec.index_timeout_ms,
        ];
        if intervals
            .iter()
            .any(|ms| !(1..=MAX_INTERVAL_MS).contains(ms))
            || spec.step_ms < limit.min_step_ms
            || !(u32::from(limit.min_settle_ms)..=u32::from(limit.max_settle_ms))
                .contains(&spec.settle_ms)
            || spec.spin_ms < limit.min_spin_ms
            || spec.start_gap_ms < limit.min_gap_ms
            || spec.index_timeout_ms < 60_000u32.div_ceil(u32::from(spec.rpm))
            || spec.idle_ms < spec.settle_ms
        {
            return Err(Invalid::Timing);
        }
        Ok(Self {
            unit,
            spec,
            post_seek: PostSeek::default(),
            tested: tested_for_unit == Some(spec),
        })
    }
    /// Startup policy belongs to the role, independent of the mechanism limits.
    #[must_use]
    pub fn with_post_seek(mut self, mode: PostSeek) -> Self {
        self.post_seek = mode;
        self
    }
    pub fn post_seek(self) -> PostSeek {
        self.post_seek
    }
    pub fn unit(self) -> usize {
        self.unit
    }
    pub fn declared(self) -> Mechanism {
        self.spec
    }
    pub fn tested(self) -> bool {
        self.tested
    }
    pub fn write_capable(self) -> bool {
        self.tested && self.spec.writable
    }
}

/// Indexed by physical connector. Replacement invalidates prior bench evidence
/// even when every timing and geometry setting is identical.
#[derive(Clone, Copy)]
pub struct FixtureEvidence<'a> {
    pub instance: &'a str,
    pub mechanism: Mechanism,
}

/// The parser owns syntax and identity conflicts. The model binds the
/// resolved profile name to a bounded typed catalog. No INI schema changes.
pub fn configured_pair(
    bytes: &[u8],
    catalog: &[(&str, Mechanism)],
    limits: [Option<Envelope>; 2],
    tested: [Option<FixtureEvidence<'_>>; 2],
) -> Result<[Option<Profile>; 2], Invalid> {
    let ranges = limits.map(|entry| entry.map(|limit| limit.min_settle_ms..=limit.max_settle_ms));
    let settings = settings::validate(bytes, &ranges).map_err(|_| Invalid::Settings)?;
    bind_candidate(&settings, catalog, limits, tested)
}

/// Recheck the entire assembled or recovered snapshot against today's physical
/// limits and instance evidence before returning either logical drive.
pub fn bind_candidate(
    settings: &settings::Candidate<'_>,
    catalog: &[(&str, Mechanism)],
    limits: [Option<Envelope>; 2],
    tested: [Option<FixtureEvidence<'_>>; 2],
) -> Result<[Option<Profile>; 2], Invalid> {
    if catalog.len() > MAX_CATALOG
        || catalog.iter().enumerate().any(|(index, (name, _))| {
            name.is_empty()
                || catalog[..index]
                    .iter()
                    .any(|(other, _)| other.eq_ignore_ascii_case(name))
        })
    {
        return Err(Invalid::Profile);
    }
    let mut result = [None; 2];
    for (role, drive) in settings.drives().iter().enumerate() {
        if let Some(drive) = drive {
            let limit = limits
                .get(drive.unit)
                .copied()
                .flatten()
                .ok_or(Invalid::Topology)?;
            let mut spec = catalog
                .iter()
                .find(|(name, _)| *name == drive.profile)
                .ok_or(Invalid::Profile)?
                .1;
            spec.settle_ms = u32::from(drive.head_settle_ms);
            result[role] = Some(
                Profile::checked(
                    drive.unit,
                    spec,
                    limit,
                    tested[drive.unit]
                        .filter(|record| record.instance == drive.instance)
                        .map(|record| record.mechanism),
                )?
                .with_post_seek(drive.post_seek),
            );
        }
    }
    Ok(result)
}

/// Synthetic media geometry, independent of the validated mechanism and filesystem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recording {
    pub cylinders: u16,
    pub heads: u8,
    pub double_step: bool,
}

impl Profile {
    /// Check the entire geometry before translating even the first track.
    pub fn physical_track(self, media: Recording, cylinder: u16, head: u8) -> Option<u16> {
        let stride = if media.double_step { 2 } else { 1 };
        if cylinder >= media.cylinders
            || head >= media.heads
            || media.heads > self.spec.heads
            || (media.cylinders - 1).checked_mul(stride)? >= self.spec.cylinders
        {
            return None;
        }
        Some(cylinder * stride)
    }
}
