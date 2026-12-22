// SPDX-License-Identifier: MIT
//! M1 immutable file assembly and portable settings-only backup.
use crate::{
    backup_identity::checked_backup_id,
    record,
    settings::{self, Candidate, Limits, MAX_PAYLOAD, MAX_PROFILES},
};

/// Revision of the frozen directory view (including rename and deletion),
/// not the individual file's mtime. The filesystem must pin that view.
#[derive(Clone, Copy)]
pub struct File<'a> {
    pub revision: u64,
    pub bytes   : &'a [u8],
}

#[derive(Clone, Copy)]
pub struct ProfileFile<'a> {
    pub name: &'a str,
    pub file: File<'a>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Revision,
    Size,
    File,
    Invalid(settings::Invalid),
    Recovery(settings::RecoveryError),
    NoActiveSet,
    Format,
    Integrity,
    Readback,
    UnknownSource,
    DifferentController,
}

fn append(out: &mut [u8], used: &mut usize, data: &[u8]) -> Result<(), Error> {
    let end = used.checked_add(data.len()).ok_or(Error::Size)?;
    out.get_mut(*used..end)
        .ok_or(Error::Size)?
        .copy_from_slice(data);
    *used = end;
    Ok(())
}

/// Assemble CONFIG.INI and profile files from one immutable directory read.
/// Profile names are file stems; their INI contents contain only profile keys.
/// Scratch may be partially filled on failure. Only success yields a candidate.
pub fn assemble<'a>(
    revision: u64,
    config  : File<'_>,
    profiles: &[ProfileFile<'_>],
    scratch : &'a mut [u8],
    limits  : &Limits,
) -> Result<Candidate<'a>, Error> {
    if revision != config.revision {
        return Err(Error::Revision);
    }

    if profiles.len() > MAX_PROFILES || config.bytes.len() > MAX_PAYLOAD {
        return Err(Error::Size);
    }

    let text = core::str::from_utf8(config.bytes).map_err(|_| Error::File)?;

    if text
        .lines()
        .any(|line| line.trim_start().starts_with("[profile."))
    {
        return Err(Error::File);
    }

    let     cap     =  scratch.len().min(MAX_PAYLOAD);
    let     scratch = &mut scratch[..cap];
    let mut used    = 0;
    append(scratch, &mut used, config.bytes)?;

    for (index, profile) in profiles.iter().enumerate() {
        if profile.file.revision != revision {
            return Err(Error::Revision);
        }

        if profile.name.len() > MAX_PAYLOAD || profile.file.bytes.len() > MAX_PAYLOAD {
            return Err(Error::Size);
        }

        settings::identifier(profile.name).map_err(|_| Error::File)?;

        if profiles[..index]
            .iter()
            .any(|prior| profile.name.eq_ignore_ascii_case(prior.name))
        {
            return Err(Error::File);
        }

        let body = core::str::from_utf8(profile.file.bytes).map_err(|_| Error::File)?;

        if body.lines().any(|line| line.trim_start().starts_with('[')) {
            return Err(Error::File);
        }

        for bytes in [
            b"\n[profile.".as_slice(),
            profile.name.as_bytes(),
            b"]\n",
            profile.file.bytes,
        ] {
            append(scratch, &mut used, bytes)?;
        }
    }

    settings::validate(&scratch[..used], limits).map_err(Error::Invalid)
}

// MWBK v1/v2: magic, version (LE u16), length (LE u16), opaque source
// controller ID (12 bytes), source generation (LE u32), payload, CRC32 (LE).
const HEADER: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    pub controller: [u8; 12],
    pub generation: u32,
}

pub struct Imported<'a> {
    pub origin   : Origin,
    pub candidate: Candidate<'a>,
}

/// Export only the most recent committed, semantically valid settings set.
/// No queued commands, health counters, or journal bytes enter this format.
pub fn export<'a>(
    slots    : [&[u8]; 2],
    uid_words: [u32; 3],
    limits   : &Limits,
    out      : &'a mut [u8],
) -> Result<&'a [u8], Error> {
    let (generation, set) = settings::recover(slots[0], slots[1], limits)
                                .map_err(Error::Recovery)?
                                .ok_or(Error::NoActiveSet)?;
    let origin            = checked_backup_id(uid_words).ok_or(Error::UnknownSource)?;
    let end               = HEADER + set.bytes.len();
    let out               = out.get_mut(..end + 4).ok_or(Error::Size)?;
    out[..4]        .copy_from_slice(b"MWBK");
    out[4..6]       .copy_from_slice(&2u16.to_le_bytes());
    out[6..8]       .copy_from_slice(&(set.bytes.len() as u16).to_le_bytes());
    out[8..20]      .copy_from_slice(&origin);
    out[20..24]     .copy_from_slice(&generation.to_le_bytes());
    out[HEADER..end].copy_from_slice(set.bytes);
    let crc = record::checksum(&out[..end]);
    out[end..]      .copy_from_slice(&crc.to_le_bytes());
    Ok(out)
}

/// Validate against the destination's trusted limits. Source provenance is
/// returned separately. The destination chooses its own fresh generation.
pub fn import<'a>(bytes: &'a [u8], limits: &Limits) -> Result<Imported<'a>, Error> {
    if bytes.len() < HEADER + 4 || &bytes[..4] != b"MWBK" || !matches!(&bytes[4..6], [1 | 2, 0]) {
        return Err(Error::Format);
    }

    let payload_bytes = usize::from(u16::from_le_bytes([bytes[6], bytes[7]]));

    if payload_bytes > MAX_PAYLOAD || bytes.len() != HEADER + payload_bytes + 4 {
        return Err(Error::Size);
    }

    let (body, crc) = bytes.split_at(HEADER + payload_bytes);

    if crc != record::checksum(body).to_le_bytes() {
        return Err(Error::Integrity);
    }

    let mut controller = [0; 12];
    controller.copy_from_slice(&body[8..20]);
    let generation = u32::from_le_bytes([body[20], body[21], body[22], body[23]]);

    if generation == 0 {
        return Err(Error::Format);
    }

    let candidate = settings::validate(&body[HEADER..], limits).map_err(Error::Invalid)?;
    Ok(Imported {
        origin: Origin {
            controller,
            generation,
        },
        candidate,
    })
}

/// Compare an independently reread off-device copy against a fresh export
/// of the intended active source before planned erase. No erase is performed.
pub fn verify_readback(
    current_export: &[u8],
    reread        : &[u8],
    limits        : &Limits,
) -> Result<Origin, Error> {
    if current_export != reread {
        return Err(Error::Readback);
    }

    Ok(import(reread, limits)?.origin)
}

/// Recover settings for the original controller after erase. V1 files may
/// still be imported portably but have no defined source derivation.
pub fn import_same_controller<'a>(
    bytes    : &'a [u8],
    uid_words: [u32; 3],
    limits   : &Limits,
) -> Result<Imported<'a>, Error> {
    let imported = import(bytes, limits)?;

    if bytes[4..6]                != 2u16.to_le_bytes() {
        return Err(Error::UnknownSource);
    }

    if imported.origin.controller != checked_backup_id(uid_words).ok_or(Error::UnknownSource)? {
        return Err(Error::DifferentController);
    }

    Ok(imported)
}

/// M1 short-name adapter for a selected set of files on a committed FAT
/// checkpoint. The caller owns the selection and supplies the exact spelling
/// used in CONFIG.INI. No long-name alias inference or automatic activation.
#[derive(Debug, PartialEq, Eq)]
pub enum StagedError {
    Store(crate::diagnostic_store::Error),
    Directory(crate::diagnostic_fat::Error),
    Revision,
    ProfileName,
    Bundle(Error),
}

/// Use only distinct idle buffers. A successful candidate borrows only
/// `assembled`. Require a separate explicit decision and active-generation
/// check before replacement. A numbered bank alone does not prove intent.
pub fn from_staging<'a>(
    banks        : [&crate::diagnostic_store::Bank; 2],
    expected     : u32,
    profile_stems: &[&str],
    limits       : &Limits,
    workspace    : &mut crate::diagnostic_fat::Workspace,
    files        : &mut [u8],
    assembled    : &'a mut [u8],
) -> Result<Candidate<'a>, StagedError> {
    use crate::{diagnostic_fat::Volume, diagnostic_store};
    const STEM_BYTES: usize = 8;

    if profile_stems.len() > MAX_PROFILES {
        return Err(StagedError::Bundle(Error::Size));
    }

    let mut volume     = Volume::new(b"", b"", workspace).map_err(StagedError::Directory)?;
    let     generation = diagnostic_store::restore(&mut volume, banks).map_err(StagedError::Store)?;

    if generation != Some(expected) {
        return Err(StagedError::Revision);
    }

    let     revision               =  u64::from(expected);
    let     capacity               =  files.len().min(MAX_PAYLOAD);
    let     files                  = &mut files[..capacity];
    let     size                   =  volume.candidate(files).map_err(StagedError::Directory)?;
    let     (bytes, mut remaining) =  files.split_at_mut(size);
    let     config                 =  File { revision, bytes };
    let mut profiles               =  [ProfileFile {
        name: "",
        file: config,
    }; MAX_PROFILES];

    for (entry, &name) in profiles.iter_mut().zip(profile_stems) {
        if name.len() > STEM_BYTES
            || settings::identifier(name).is_err()
            || ["ACTIVE", "CONFIG", "COMMAND"]
                .iter()
                .any(|reserved| reserved.eq_ignore_ascii_case(name))
        {
            return Err(StagedError::ProfileName);
        }

        let mut short = *b"        INI";
        short[..name.len()].copy_from_slice(name.as_bytes());
        let length        = volume
                                .staged_file(&short, remaining)
                                .map_err(StagedError::Directory)?;
        let (bytes, rest) = remaining.split_at_mut(length);
        *entry = ProfileFile {
            name,
            file: File { revision, bytes },
        };
        remaining = rest;
    }

    assemble(
        revision,
        config,
        &profiles[..profile_stems.len()],
        assembled,
        limits,
    )
    .map_err(StagedError::Bundle)
}
