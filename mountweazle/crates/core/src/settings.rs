// SPDX-License-Identifier: MIT
//! M1 settings bundle. The caller assembles an immutable snapshot of the INI
//! settings and named mechanism-profile sections. All text is checked before
//! staging; the returned view borrows the exact bytes that were validated.
use crate::record::{self, Store};

/// INI syntax, independent of the storage record and backup envelope versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schema {
    One,
    Two,
}

/// Applied only when constructing a fresh USB topology.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Diagnostics {
    Disabled,
    Letterless,
    AutoLetter,
}

/// Mechanical self-test for a logical drive on startup or fresh attach.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PostSeek {
    #[default]
    Classic,
    Minimal,
    Disabled,
}

/// Transparent SCSI presentation request for one logical drive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presentation {
    #[default]
    Floppy,
    Generic,
    Auto,
}

pub(crate) const MAX_PROFILES: usize = 8;
pub(crate) const MAX_PAYLOAD : usize = record::MAX_PAYLOAD;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    TooLarge,
    Syntax,
    Unsupported,
    Duplicate,
    Missing,
    ProfileLimit,
    MissingProfile,
    InvalidValue,
    UnitConflict,
    InstanceConflict,
    OutsideEnvelope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid {
    /// One-based line, or zero for a bundle-wide failure.
    pub line   : usize,
    pub problem: Problem,
}

/// Trusted per-unit limits supplied by the board/mechanism integration layer.
/// Absent units are unavailable. Values are milliseconds; the parser supplies
/// no physical timing defaults.
pub type Limits = [Option<core::ops::RangeInclusive<u16>>; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drive<'a> {
    pub unit          : usize,
    pub post_seek     : PostSeek,
    pub presentation  : Presentation,
    pub instance      : &'a str,
    pub profile       : &'a str,
    pub head_settle_ms: u16,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Candidate<'a> {
    pub(crate) bytes          : &'a [u8],
    pub        schema         : Schema,
    pub        diagnostics    : Diagnostics,
               floppy_subclass: FloppySubclass,
               drives         : [Option<Drive<'a>>; 2],
}

impl<'a> Candidate<'a> {
    pub fn floppy_subclass(&self) -> FloppySubclass {
        self.floppy_subclass
    }

    pub fn drives(&self) -> &[Option<Drive<'a>>; 2] {
        &self.drives
    }

    /// Prepare an erased-marker record in a caller-owned staging buffer.
    /// The caller owns generation sequencing, readback and the commit marker.
    pub fn prepare(&self, slot: &mut [u8], generation: u32) -> Result<(), record::Error> {
        record::prepare(slot, Store::Settings, generation, self.bytes)
    }
}

#[derive(Clone, Copy, Default)]
struct Binding<'a> {
    line        : usize,
    unit        : Option<usize>,
    post_seek   : Option<PostSeek>,
    presentation: Option<Presentation>,
    instance    : Option<&'a str>,
    profile     : Option<&'a str>,
    settle      : Option<u16>,
}

#[derive(Clone, Copy, Default)]
struct Profile<'a> {
    name  : &'a str,
    settle: Option<u16>,
    line  : usize,
}

#[derive(Clone, Copy)]
enum Section {
    Usb,
    System,
    Diagnostics,
    Drive(usize),
    Override(usize),
    Profile(usize),
}

pub(crate) fn identifier(value: &str) -> Result<&str, Problem> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err(Problem::InvalidValue);
    }

    Ok(value)
}

fn assign<T>(field: &mut Option<T>, value: T) -> Result<(), Problem> {
    if field.is_some() {
        return Err(Problem::Duplicate);
    }

    *field = Some(value);
    Ok(())
}

#[derive(Default)]
struct Parser<'a> {
    version           : Option<Schema>,
    visibility        : Option<Diagnostics>,
    floppy_subclass   : Option<FloppySubclass>,
    diagnostic_enabled: Option<bool>,
    auto_letter       : Option<bool>,
    drives            : [Binding<'a>; 2],
    profiles          : [Profile<'a>; MAX_PROFILES],
    count             : usize,
}

impl<'a> Parser<'a> {
    fn section(&mut self, name: &'a str, line: usize) -> Result<Section, Problem> {
        match name {
            "usb"         => Ok(Section::Usb),
            "system"      => Ok(Section::System),
            "diagnostics" => Ok(Section::Diagnostics),

            "drive_a" | "drive_b" => {
                let drive_index = usize::from(name == "drive_b");
                self.drives[drive_index].line = line;
                Ok(Section::Drive(drive_index))
            }

            "drive_a.overrides" | "drive_b.overrides" => {
                Ok(Section::Override(usize::from(name == "drive_b.overrides")))
            }

            _ => {
                let id = identifier(name.strip_prefix("profile.").ok_or(Problem::Unsupported)?)?;

                if self.profiles[..self.count]
                    .iter()
                    .any(|profile| profile.name == id)
                {
                    return Err(Problem::Duplicate);
                }

                let profile = self
                                  .profiles
                                  .get_mut(self.count)
                                  .ok_or(Problem::ProfileLimit)?;
                *profile = Profile {
                    name  : id,
                    settle: None,
                    line,
                };
                self.count += 1;
                Ok(Section::Profile(self.count - 1))
            }
        }
    }

    // Keep field dispatch separate from the parser loop for the ARM debug link.
    #[inline(never)]
    fn field(&mut self, section: Section, key: &str, value: &'a str) -> Result<(), Problem> {
        // Share one decimal parser across units and timing values on Thumb.
        let number = || value.parse::<usize>().map_err(|_| Problem::InvalidValue);
        let ms     = || u16::try_from(number()?).map_err(|_| Problem::InvalidValue);
        let flag   = || value.parse::<bool>().map_err(|_| Problem::InvalidValue);

        match (section, key) {
            (Section::Diagnostics, "visibility") => {
                let policy = match value {
                    "Disabled"   => Diagnostics::Disabled,
                    "Letterless" => Diagnostics::Letterless,
                    "AutoLetter" => Diagnostics::AutoLetter,
                    _            => return Err(Problem::InvalidValue),
                };

                assign(&mut self.visibility, policy)
            }

            (Section::Diagnostics, "enabled") => assign(&mut self.diagnostic_enabled, flag()?),

            (Section::Diagnostics, "auto_assign_drive_letter") => {
                assign(&mut self.auto_letter, flag()?)
            }

            (Section::Usb, "floppy_subclass") => {
                let subclass = if value.eq_ignore_ascii_case("SCSI") {
                    FloppySubclass::Scsi
                } else if value.eq_ignore_ascii_case("UFI") {
                    FloppySubclass::Ufi
                } else {
                    return Err(Problem::InvalidValue);
                };

                assign(&mut self.floppy_subclass, subclass)
            }

            (Section::System, "schema_version") => {
                let schema = match value.as_bytes() {
                    b"1" => Schema::One,
                    b"2" => Schema::Two,
                    _    => return Err(Problem::Unsupported),
                };

                assign(&mut self.version, schema)
            }

            // Resolve the binding once for all fields of this logical drive.
            (Section::Drive(drive_index), key) => {
                let binding = &mut self.drives[drive_index];

                match key {
                    "post_seek" => {
                        let mode = if value.eq_ignore_ascii_case("Classic") {
                            PostSeek::Classic
                        } else if value.eq_ignore_ascii_case("Minimal") {
                            PostSeek::Minimal
                        } else if value.eq_ignore_ascii_case("Disabled") {
                            PostSeek::Disabled
                        } else {
                            return Err(Problem::InvalidValue);
                        };

                        assign(&mut binding.post_seek, mode)
                    }

                    "presentation" => {
                        let policy = if value.eq_ignore_ascii_case("Floppy") {
                            Presentation::Floppy
                        } else if value.eq_ignore_ascii_case("Generic") {
                            Presentation::Generic
                        } else if value.eq_ignore_ascii_case("Auto") {
                            Presentation::Auto
                        } else {
                            return Err(Problem::InvalidValue);
                        };

                        assign(&mut binding.presentation, policy)
                    }

                    "physical_unit" => assign(&mut binding.unit, number()?),

                    "profile" => assign(&mut binding.profile, identifier(value)?),

                    "instance_id" => assign(&mut binding.instance, identifier(value)?),

                    _ => Err(Problem::Unsupported),
                }
            }

            (Section::Override(drive_index), "head_settle_ms") => {
                assign(&mut self.drives[drive_index].settle, ms()?)
            }

            (Section::Profile(profile_index), "head_settle_ms") => {
                assign(&mut self.profiles[profile_index].settle, ms()?)
            }

            _ => Err(Problem::Unsupported),
        }
    }

    fn resolve(&self, binding: &Binding<'a>, limits: &Limits) -> Result<Drive<'a>, Problem> {
        let unit      = binding.unit.ok_or(Problem::Missing)?;
        let range     = limits
                            .get(unit)
                            .and_then(Option::as_ref)
                            .ok_or(Problem::OutsideEnvelope)?;
        let name      = binding.profile.ok_or(Problem::Missing)?;
        let profile   = self.profiles[..self.count]
                            .iter()
                            .find(|profile| profile.name == name)
                            .ok_or(Problem::MissingProfile)?;
        let base      = profile.settle.ok_or(Problem::Missing)?;
        let effective = binding.settle.unwrap_or(base);

        if !range.contains(&base) || !range.contains(&effective) {
            return Err(Problem::OutsideEnvelope);
        }

        if     self.floppy_subclass                     == Some(FloppySubclass::Ufi)
            && binding.presentation.unwrap_or_default() != Presentation::Floppy
        {
            return Err(Problem::Unsupported);
        }

        Ok(Drive {
            unit,
            instance      : binding.instance.ok_or(Problem::Missing)?,
            profile       : name,
            head_settle_ms: effective,
            post_seek     : binding.post_seek.unwrap_or_default(),
            presentation  : binding.presentation.unwrap_or_default(),
        })
    }
}

/// Validate the supported INI schemas without allocating or mutating
/// active state. Unknown settings cannot silently disappear during activation.
pub fn validate<'a>(bytes: &'a [u8], limits: &Limits) -> Result<Candidate<'a>, Invalid> {
    if bytes.len() > MAX_PAYLOAD {
        return Err(Invalid {
            line   : 0,
            problem: Problem::TooLarge,
        });
    }

    // Check the complete bundle, including comments, before reporting line errors.
    let utf8 = |input| {
        core::str::from_utf8(input).map_err(|_| Invalid {
            line   : 0,
            problem: Problem::Syntax,
        })
    };
    utf8(bytes)?;
    let mut parser  = Parser::default();
    let mut section = None;

    // Split on ASCII LF. Preserve a bare final CR, as str::lines does.
    let mut remaining = bytes.len();

    for (index, mut raw) in bytes.split(|&byte| byte == b'\n').enumerate() {
        let line = index + 1;
        remaining -= raw.len();

        if remaining > 0 {
            remaining -= 1;
            raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        }

        while let [b' ' | b'\t', rest @ ..] = raw {
            raw = rest;
        }

        if matches!(raw, [] | [b'#' | b';', ..]) {
            continue;
        }

        while let [rest @ .., b' ' | b'\t'] = raw {
            raw = rest;
        }

        let error = |problem| Invalid { line, problem };

        if let [b'[', rest @ ..] = raw {
            let name = rest
                           .strip_suffix(b"]")
                           .ok_or_else(|| error(Problem::Syntax))?;
            section = Some(parser.section(utf8(name)?, line).map_err(error)?);
        } else {
            // Find the first ASCII delimiter directly to keep the Thumb parser compact.
            let separator =  raw
                                 .iter()
                                 .position(|&byte| byte == b'=')
                                 .ok_or_else(|| error(Problem::Syntax))?;
            let key       = &raw[..separator];
            let value     = &raw[separator + 1..];
            parser
                .field(
                    section.ok_or_else(|| error(Problem::Syntax))?,
                    utf8(key.trim_ascii())?,
                    utf8(value.trim_ascii())?,
                )
                .map_err(error)?;
        }
    }

    let schema = parser.version.ok_or(Invalid {
                     line   : 0,
                     problem: Problem::Missing,
                 })?;

    if parser.drives.iter().all(|binding| binding.line == 0) {
        return Err(Invalid {
            line   : 0,
            problem: Problem::Missing,
        });
    }

    for profile in &parser.profiles[..parser.count] {
        if profile.settle.is_none() {
            return Err(Invalid {
                line   : profile.line,
                problem: Problem::Missing,
            });
        }
    }

    let mut drives = [None; 2];

    for (drive_index, binding) in parser.drives.iter().enumerate() {
        if binding.line != 0 || binding.settle.is_some() {
            drives[drive_index] =
                Some(parser.resolve(binding, limits).map_err(|problem| Invalid {
                    line: binding.line,
                    problem,
                })?);
        }
    }

    if let [Some(drive_a), Some(drive_b)] = &drives {
        if drive_a.unit == drive_b.unit {
            return Err(Invalid {
                line   : parser.drives[1].line,
                problem: Problem::UnitConflict,
            });
        }

        if drive_a.instance == drive_b.instance {
            return Err(Invalid {
                line   : parser.drives[1].line,
                problem: Problem::InstanceConflict,
            });
        }
    }

    // The version can follow diagnostics. Reject foreign keys even when
    // they would have the same effective value as the default.
    let diagnostics = match (
        schema,
        parser.visibility,
        parser.diagnostic_enabled,
        parser.auto_letter,
    ) {
        (Schema::One, None, Some(false), _) => Diagnostics::Disabled,
        (Schema::One, None, _, Some(true))  => Diagnostics::AutoLetter,
        (Schema::One, None, _, _)           => Diagnostics::Letterless,
        (Schema::Two, policy, None, None)   => policy.unwrap_or(Diagnostics::Letterless),

        _ => {
            return Err(Invalid {
                line   : 0,
                problem: Problem::Unsupported,
            });
        }
    };

    Ok(Candidate {
        schema,
        bytes,
        drives,
        diagnostics,
        floppy_subclass: parser.floppy_subclass.unwrap_or_default(),
    })
}

/// Preview an explicit version change in separate caller-owned storage.
/// The caller pins the source revision and checks the active generation
/// again at save time. On failure discard the scratch contents. No erase,
/// activation or automatic conversion occurs here.
pub fn migrate<'a>(
    source : &str,
    target : Schema,
    limits : &Limits,
    scratch: &'a mut [u8],
) -> Result<&'a [u8], Invalid> {
    let current = validate(source.as_bytes(), limits)?;

    if current.schema == target {
        return Err(Invalid {
            line   : 0,
            problem: Problem::Unsupported,
        });
    }

    let policy = match (target, current.diagnostics) {
        (Schema::Two, Diagnostics::Disabled)   => "visibility=Disabled",
        (Schema::Two, Diagnostics::Letterless) => "visibility=Letterless",
        (Schema::Two, Diagnostics::AutoLetter) => "visibility=AutoLetter",
        (Schema::One, Diagnostics::Disabled)   => "enabled=false",
        (Schema::One, Diagnostics::Letterless) => "enabled=true",
        (Schema::One, Diagnostics::AutoLetter) => "auto_assign_drive_letter=true",
    };

    let mut emitted = false;
    let mut used    = 0;

    for (index, line) in source.split_inclusive('\n').enumerate() {
        // Only these validated keys change. Keep comments, other assignments
        // and their original line endings byte-for-byte.
        let key = line.split_once('=').map(|(name, _)| name.trim_ascii());

        let replacement = match key {
            Some("schema_version") => Some(match target {
                Schema::One => "schema_version=1",
                Schema::Two => "schema_version=2",
            }),

            Some("enabled" | "auto_assign_drive_letter" | "visibility") => {
                if emitted {
                    continue;
                }

                emitted = true;
                Some(policy)
            }

            _ => None,
        };

        let parts = match replacement {
            Some(value) => [value, &line[line.trim_end_matches(['\r', '\n']).len()..]],
            None        => [line, ""],
        };

        for part in parts {
            let end = used + part.len();
            scratch
                .get_mut(used..end)
                .ok_or(Invalid {
                    line   : index + 1,
                    problem: Problem::TooLarge,
                })?
                .copy_from_slice(part.as_bytes());
            used = end;
        }
    }

    validate(&scratch[..used], limits)?;
    Ok(&scratch[..used])
}

#[derive(Debug, PartialEq, Eq)]
pub enum RecoveryError {
    Envelope(record::Error),
    Invalid { generation: u32, reason: Invalid },
}

/// A committed envelope is only usable after validating it against today's
/// board limits. Report a rejected latest set to the caller for diagnostics;
/// activation of an older generation requires an explicit recovery policy.
pub fn recover<'a>(
    first : &'a [u8],
    second: &'a [u8],
    limits: &Limits,
) -> Result<Option<(u32, Candidate<'a>)>, RecoveryError> {
    let Some(record) = record::latest_settings(first, second).map_err(RecoveryError::Envelope)?
    else {
        return Ok(None);
    };
    let candidate    = validate(record.payload, limits).map_err(|reason| RecoveryError::Invalid {
                           generation: record.generation,
                           reason,
                       })?;
    Ok(Some((record.generation, candidate)))
}

/// MSC overview 1.4 table 1. One command set per floppy interface.
/// UFI is a private experimental selection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
#[rustfmt::skip]
pub enum FloppySubclass {
    #[default]
    Scsi = 0x06,
    Ufi  = 0x04,
}
