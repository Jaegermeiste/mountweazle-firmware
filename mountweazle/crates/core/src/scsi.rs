// SPDX-License-Identifier: MIT
//! M1 transparent SCSI planner. All media are synthetic in this milestone.
#[path = "opcode.rs"]
mod opcode;
use crate::bot::HostTransfer;
use opcode::*;

/// UFI mode header and all four pages, table 14.
pub const REPLY_BYTES: usize = 8 + 12 + 32 + 12 + 8;
pub const BLOCK      : usize = crate::SECTOR_BYTES;

#[derive(Clone, Copy)]
pub enum Medium {
    Scratch,
    Diagnostic,
    Synthetic1440,
    Synthetic720,
    #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
    Synthetic360,
    #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
    Synthetic1200,
    #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
    Synthetic2880,
}

/// Read-only FAT12 probe parameters. No drive timing or write capability.
struct FloppyLayout {
    cylinders       : u16,
    track_sectors   : u8,
    cluster_sectors : u8,
    fat_sectors     : u8,
    root_entries    : u8,
    media_descriptor: u8,
    serial          : u8,
}

impl FloppyLayout {
    const HEADS  : u8   = 2;
    const PC_1440: Self = Self {
        cylinders       : 80,
        track_sectors   : 18,
        cluster_sectors : 1,
        fat_sectors     : 9,
        root_entries    : 224,
        media_descriptor: 0xf0,
        serial          : 1,
    };
    const PC_720: Self = Self {
        cylinders       : 80,
        track_sectors   : 9,
        cluster_sectors : 2,
        fat_sectors     : 3,
        root_entries    : 112,
        media_descriptor: 0xf9,
        serial          : 2,
    };

    const fn tracks(&self) -> u16 {
        self.cylinders * Self::HEADS as u16
    }

    const fn blocks(&self) -> u16 {
        self.tracks() * self.track_sectors as u16
    }
}

/// Only the two validated command fixtures have a flexible disk mode page.
/// Other layouts are read-only experiments and cannot enter the RAM writer.
struct CommandProfile {
    layout     : FloppyLayout,
    medium_type: u8,
    rate_kbps  : u16,
}

impl CommandProfile {
    // Each approved profile must fit the static format map.
    const MAX_TRACKS: usize = 160;
    const PC_1440   : Self  = Self {
        layout     : FloppyLayout::PC_1440,
        medium_type: 0x94,
        rate_kbps  : 500,
    };
    const PC_720: Self = Self {
        layout     : FloppyLayout::PC_720,
        medium_type: 0x1e,
        rate_kbps  : 250,
    };
}

const _: () = {
    let     profiles = [CommandProfile::PC_1440, CommandProfile::PC_720];
    let mut index    = 0;

    while index < profiles.len() {
        let layout = &profiles[index].layout;
        assert!(layout.tracks() > 0 && layout.tracks() as usize <= CommandProfile::MAX_TRACKS);
        assert!(layout.track_sectors > 0);
        index += 1;
    }
};

impl Medium {
    fn command_profile(self) -> Result<CommandProfile, Sense> {
        match self {
            Self::Synthetic1440 => Ok(CommandProfile::PC_1440),
            Self::Synthetic720  => Ok(CommandProfile::PC_720),
            _                   => Err(Sense::BAD_FIELD),
        }
    }

    const fn layout(self) -> Option<FloppyLayout> {
        Some(match self {
            Self::Scratch | Self::Diagnostic => return None,
            Self::Synthetic1440              => FloppyLayout::PC_1440,
            Self::Synthetic720               => FloppyLayout::PC_720,

            #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
            Self::Synthetic360 => FloppyLayout {
                cylinders       : 40,
                track_sectors   : 9,
                cluster_sectors : 2,
                fat_sectors     : 2,
                root_entries    : 112,
                media_descriptor: 0xfd,
                serial          : 3,
            },

            #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
            Self::Synthetic1200 => FloppyLayout {
                cylinders       : 80,
                track_sectors   : 15,
                cluster_sectors : 1,
                fat_sectors     : 7,
                root_entries    : 224,
                media_descriptor: 0xf9,
                serial          : 4,
            },

            #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
            Self::Synthetic2880 => FloppyLayout {
                cylinders       : 80,
                track_sectors   : 36,
                cluster_sectors : 2,
                fat_sectors     : 9,
                root_entries    : 240,
                media_descriptor: 0xf0,
                serial          : 5,
            },
        })
    }

    pub const fn blocks(self) -> u32 {
        match self.layout() {
            Some(layout)                             => layout.blocks() as u32,
            None if matches!(self, Self::Diagnostic) => crate::diagnostic_disk::DISK_SECTORS,
            None                                     => 2,
        }
    }

    pub const fn floppy(self) -> bool {
        !matches!(self, Self::Scratch | Self::Diagnostic)
    }

    /// Generate one sector of an empty, write-protected IBM PC FAT12 fixture.
    pub fn synthetic_sector(self, lba: u32, out: &mut [u8; BLOCK]) -> Result<(), Sense> {
        let layout = self.layout().ok_or(Sense::BAD_ADDRESS)?;

        if lba >= u32::from(layout.blocks()) {
            return Err(Sense::BAD_ADDRESS);
        }

        out.fill(0);

        if lba == 0 {
            out[..3]   .copy_from_slice(&[0xeb, 0x3c, 0x90]);
            out[3..11] .copy_from_slice(b"MW TEST ");
            out[11..13].copy_from_slice(&(BLOCK as u16).to_le_bytes());
            out[13] = layout.cluster_sectors;
            out[14] = 1;
            out[16] = 2;
            out[17] = layout.root_entries;
            out[19..21].copy_from_slice(&layout.blocks().to_le_bytes());
            out[21] = layout.media_descriptor;
            out[22] = layout.fat_sectors;
            out[24] = layout.track_sectors;
            out[26] = FloppyLayout::HEADS;
            out[38] = 0x29;
            out[39] = layout.serial;
            out[43..54].copy_from_slice(b"MW RAM TEST");
            out[54..62].copy_from_slice(b"FAT12   ");
            out[510..] .copy_from_slice(&[0x55, 0xaa]);
        } else if lba == 1 || lba == 1 + u32::from(layout.fat_sectors) {
            out[..3].copy_from_slice(&[layout.media_descriptor, 0xff, 0xff]);
        }

        Ok(())
    }
}

// Existing integrations import scsi::Sense.
pub use crate::sense::Sense;

pub enum Operation {
    Ready,
    Reply(usize),
    Sense(usize),
    Read { start: usize, bytes: usize },
    Write { start: usize, bytes: usize },
}

impl Operation {
    /// Apply only on successful status delivery to the originating LUN.
    /// INQUIRY and zero-length sense retrieval preserve a pending error.
    pub fn retires_sense(&self, opcode: u8) -> bool {
        opcode != INQUIRY && !matches!(self, Self::Sense(0))
    }

    pub fn transfer(&self) -> HostTransfer {
        match *self {
            Self::Ready => HostTransfer::None,

            Self::Reply(transfer_bytes)
            | Self::Sense(transfer_bytes)
            | Self::Read {
                bytes: transfer_bytes,
                ..
            } => HostTransfer::In(transfer_bytes as u32),

            Self::Write { bytes, .. } => HostTransfer::Out(bytes as u32),
        }
    }
}

/// Both lengths are in blocks. Check the complete 32-bit range before
/// scaling or narrowing, including on a 32-bit target.
fn block_operation(medium: Medium, lba: u32, count: u32, write: bool) -> Result<Operation, Sense> {
    let blocks = medium.blocks();

    if count == 0 {
        return Ok(Operation::Ready);
    }

    if lba >= blocks || count > blocks - lba {
        return Err(Sense::BAD_ADDRESS);
    }

    if write && medium.floppy() {
        return Err(Sense::PROTECTED);
    }

    let start = lba as usize * BLOCK;
    let bytes = count as usize * BLOCK;
    Ok(if !write {
        Operation::Read { start, bytes }
    } else {
        Operation::Write { start, bytes }
    })
}

/// Split synthetic storage has no write sink. Advertise write protection
/// for current settings and refuse data OUT before the transport arms it.
pub(crate) fn prepare_read_only(
    cdb   : &[u8],
    sense : Sense,
    medium: Medium,
    reply : &mut [u8; REPLY_BYTES],
) -> Result<Operation, Sense> {
    const WRITE_PROTECTED: u8 = 0x80;
    reply.fill(0);

    match cdb {
        [MODE_SENSE_6, 0 | 8, 0x3f, 0, allocation, 0] => {
            reply[0] = 3;
            reply[2] = WRITE_PROTECTED;
            Ok(Operation::Reply(4.min(usize::from(*allocation))))
        }

        [MODE_SENSE_10, 0 | 8, 0x3f, 0, 0, 0, 0, hi, lo, 0] => {
            reply[1] = 6;
            reply[3] = WRITE_PROTECTED;
            Ok(Operation::Reply(
                8.min(usize::from(u16::from_be_bytes([*hi, *lo]))),
            ))
        }

        _ => match prepare(cdb, sense, medium, reply)? {
            Operation::Write { .. } => Err(Sense::PROTECTED),
            operation               => Ok(operation),
        },
    }
}

/// Only accept supported CDB sizes and field values. All offsets are checked
/// against the synthetic medium before indexing. Allocation lengths truncate replies.
pub fn prepare(
    cdb   : &[u8],
    sense : Sense,
    medium: Medium,
    reply : &mut [u8; REPLY_BYTES],
) -> Result<Operation, Sense> {
    let blocks = medium.blocks();
    reply.fill(0);

    match cdb {
        [TEST_UNIT_READY, 0, 0, 0, 0, 0] => Ok(Operation::Ready),

        [INQUIRY, 0, 0, hi, lo, 0] => {
            reply[..5]  .copy_from_slice(&[0, 0, 5, 2, 31]);
            reply[8..16].copy_from_slice(b"MW TEST ");

            if medium.floppy() {
                reply[1] = 0x80;
            }

            reply[16..32].copy_from_slice(match medium {
                Medium::Diagnostic    => b"DIAGNOSTIC RAM  ",
                Medium::Scratch       => b"RAM SCRATCH     ",
                Medium::Synthetic1440 => b"SYNTHETIC 1.44M ",
                Medium::Synthetic720  => b"SYNTHETIC 720K  ",

                #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
                Medium::Synthetic360 => b"SYNTHETIC 360K  ",

                #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
                Medium::Synthetic1200 => b"SYNTHETIC 1.2M  ",

                #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
                Medium::Synthetic2880 => b"SYNTHETIC 2.88M ",
            });
            reply[32..36].copy_from_slice(b"0001");
            Ok(Operation::Reply(
                usize::from(u16::from_be_bytes([*hi, *lo])).min(36),
            ))
        }

        [REQUEST_SENSE, 0, 0, 0, alloc, 0] => {
            let fixed = sense.fixed();
            reply[..fixed.len()].copy_from_slice(&fixed);
            Ok(Operation::Sense(usize::from(*alloc).min(fixed.len())))
        }

        [READ_CAPACITY_10, 0, 0, 0, 0, 0, 0, 0, 0, 0] => {
            reply[..4] .copy_from_slice(&(blocks - 1).to_be_bytes());
            reply[4..8].copy_from_slice(&(BLOCK as u32).to_be_bytes());
            Ok(Operation::Reply(8))
        }

        [
            op @ (READ_10 | WRITE_10),
            0,
            lba_msb,
            lba_mid_high,
            lba_mid_low,
            lba_lsb,
            0,
            count_msb,
            count_lsb,
            0,
        ] => {
            let lba   = u32::from_be_bytes([*lba_msb, *lba_mid_high, *lba_mid_low, *lba_lsb]);
            let count = u32::from(u16::from_be_bytes([*count_msb, *count_lsb]));
            block_operation(medium, lba, count, *op == WRITE_10)
        }

        [
            TEST_UNIT_READY | INQUIRY | REQUEST_SENSE | READ_CAPACITY_10 | READ_10 | WRITE_10,
            ..,
        ] => Err(Sense::BAD_FIELD),

        _ => Err(Sense::BAD_OPCODE),
    }
}

/// UFI 1.0 §§4.4–4.5, tables 12–23. The fixed synthetic mechanism has
/// no adjustable parameters, format progress or system-boot capability.
fn mode_sense(
    medium    : Medium,
    selector  : u8,
    allocation: u16,
    reply     : &mut [u8; REPLY_BYTES],
) -> Result<Operation, Sense> {
    const ALL         : u8               = 0x3f;
    const RECOVERY    : u8               = 0x01;
    const FLEXIBLE    : u8               = 0x05;
    const CAPABILITIES: u8               = 0x1b;
    const TIMER       : u8               = 0x1c;
    const PAGES       : [(u8, usize); 4] = [
        (RECOVERY,     12),
        (FLEXIBLE,     32),
        (CAPABILITIES, 12),
        (TIMER,         8),
    ];
    const HEADER         : usize = 8;
    const WRITE_PROTECTED: u8    = 0x80;
    const MASK           : u8    = 1;
    const SAVED          : u8    = 3;
    let control = selector >> 6;
    let wanted  = selector & ALL;

    if control == SAVED {
        return Err(Sense::NO_SAVED_PARAMETERS);
    }

    let CommandProfile {
        layout,
        medium_type,
        rate_kbps,
    } = medium.command_profile()?;
    let mut used = HEADER;

    for (code, size) in PAGES {
        if wanted != ALL && wanted != code {
            continue;
        }

        let page = &mut reply[used..used + size];
        used += size;
        page[0] = code;
        page[1] = (size - 2) as u8;

        if control == MASK {
            continue;
        }

        match code {
            FLEXIBLE => {
                const RPM             : u16 = 300;
                const MOTOR_ON_TENTHS : u8  =   5;
                const MOTOR_OFF_TENTHS: u8  =  30;
                page[2..4].copy_from_slice(&rate_kbps.to_be_bytes());
                page[4] = FloppyLayout::HEADS;
                page[5] = layout.track_sectors;
                page[6..8] .copy_from_slice(&(BLOCK as u16).to_be_bytes());
                page[8..10].copy_from_slice(&layout.cylinders.to_be_bytes());
                page[19] = MOTOR_ON_TENTHS;
                page[20] = MOTOR_OFF_TENTHS;
                page[28..30].copy_from_slice(&RPM.to_be_bytes());
            }

            CAPABILITIES => page[3] = 1, // TLUN, single-LUN UFI fixture
            TIMER        => page[3] = 5,        // fixed inactivity multiplier
            _            => {}                      // no retries on generated RAM sectors
        }
    }

    if used == HEADER {
        return Err(Sense::BAD_FIELD);
    }

    reply[..2].copy_from_slice(&((used - 2) as u16).to_be_bytes());
    reply[2] = medium_type;
    reply[3] = WRITE_PROTECTED;
    Ok(Operation::Reply(used.min(usize::from(allocation))))
}

/// UFI §3.5 failure state belongs to the attached LUN. The raw
/// planner remains usable for stateless command validation.
pub(crate) fn prepare_attached_ufi(
    cdb   : &[u8],
    sense : Sense,
    medium: Medium,
    reply : &mut [u8; REPLY_BYTES],
) -> Result<Operation, Sense> {
    if sense != Sense::default() && !matches!(cdb.first(), Some(&INQUIRY | &REQUEST_SENSE)) {
        return Err(sense);
    }

    prepare_ufi_read(cdb, sense, medium, reply)
}

/// Isolated UFI 1.0 identity, sense and read experiment for a single synthetic LUN.
/// Dispatch by subclass, never by guessing from the CDB length. No formatting,
/// alternate geometries, or writable media. See §§4.2, 4.4–5, 4.7–11, 4.16, 4.18–19 and §5.
pub fn prepare_ufi_read(
    cdb   : &[u8],
    sense : Sense,
    medium: Medium,
    reply : &mut [u8; REPLY_BYTES],
) -> Result<Operation, Sense> {
    reply.fill(0);

    if medium.command_profile().is_err() || cdb.len() != UFI_BYTES {
        return Err(Sense::BAD_FIELD);
    }

    // A valid zero-block write has no data phase. Every nonempty write
    // fails before data acceptance on these write-protected fixtures.
    match cdb {
        [
            op @ (READ_12 | WRITE_12),
            0,
            lba_msb,
            lba_mid_high,
            lba_mid_low,
            lba_lsb,
            count_msb,
            count_mid_high,
            count_mid_low,
            count_lsb,
            0,
            0,
        ] => block_operation(
            medium,
            u32::from_be_bytes([*lba_msb, *lba_mid_high, *lba_mid_low, *lba_lsb]),
            u32::from_be_bytes([*count_msb, *count_mid_high, *count_mid_low, *count_lsb]),
            *op == WRITE_12,
        ),

        [TEST_UNIT_READY, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] => Ok(Operation::Ready),

        [INQUIRY, 0, 0, 0, allocation_bytes, 0, 0, 0, 0, 0, 0, 0] => {
            // UFI has its own version and response format, even when
            // sharing the fixture's vendor and product text.
            let op = prepare(
                         &[INQUIRY, 0, 0, 0, *allocation_bytes, 0],
                         sense,
                         medium,
                         reply,
                     )?;
            reply[2..4]  .copy_from_slice(&[0, 1]);
            reply[32..36].copy_from_slice(b"0.01");
            Ok(op)
        }

        [REQUEST_SENSE, 0, 0, 0, _, 0, 0, 0, 0, 0, 0, 0] => {
            prepare(&cdb[..CDB_6], sense, medium, reply)
        }

        [MODE_SENSE_10, 0, selector, 0, 0, 0, 0, hi, lo, 0, 0, 0] => {
            mode_sense(medium, *selector, u16::from_be_bytes([*hi, *lo]), reply)
        }

        [READ_FORMAT_CAPACITIES, 0, 0, 0, 0, 0, 0, hi, lo, 0, 0, 0] => {
            format_capacities(medium, [*hi, *lo], reply)
        }

        [READ_CAPACITY_10 | READ_10 | WRITE_10, .., 0, 0] => {
            prepare(&cdb[..CDB_10], Sense::default(), medium, reply)
        }

        [
              TEST_UNIT_READY
            | REQUEST_SENSE
            | INQUIRY
            | READ_FORMAT_CAPACITIES
            | READ_CAPACITY_10
            | READ_10
            | MODE_SENSE_10
            | READ_12
            | WRITE_10
            | WRITE_12,
            ..,
        ] => Err(Sense::BAD_FIELD),

        _ => Err(Sense::BAD_OPCODE),
    }
}

/// Synthetic transparent-SCSI VPD experiment only. Bind identities once per
/// board and logical role, never to media geometry or a transient LUN index.
/// UFI 1.0 §4.2 requires EVPD zero and does not dispatch here.
pub struct UnitSerial([u8; 12]);

impl UnitSerial {
    pub fn new(role: crate::backup_identity::Role, uid: [u32; 3]) -> Option<Self> {
        crate::backup_identity::lun_id(role, uid).map(Self)
    }

    pub fn inquiry(&self, cdb: &[u8], reply: &mut [u8; REPLY_BYTES]) -> Result<Operation, Sense> {
        const SUPPORTED: u8        = 0;
        const SERIAL   : u8        = 0x80;
        const HEX      : &[u8; 16] = b"0123456789abcdef";
        const HEADER   : usize     = 4;
        reply.fill(0);
        let &[INQUIRY, 1, page, hi, lo, 0] = cdb else {
            return Err(Sense::BAD_FIELD);
        };

        let len = match page {
            SUPPORTED => {
                reply[HEADER..HEADER + 2].copy_from_slice(&[SUPPORTED, SERIAL]);
                2
            }

            SERIAL => {
                for (pair, byte) in reply[HEADER..]
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .zip(self.0)
                {
                    pair[0] = HEX[usize::from(byte >> 4)];
                    pair[1] = HEX[usize::from(byte & 0xf)];
                }

                self.0.len() * 2
            }

            _ => return Err(Sense::BAD_FIELD),
        };

        reply[1] = page;
        reply[3] = len as u8;
        Ok(Operation::Reply(
            (HEADER + len).min(usize::from(u16::from_be_bytes([hi, lo]))),
        ))
    }
}

/// Windows sfloppy can echo the addressed LUN in READ CAPACITY(10)
/// (UFI 1.0 §4.9). Select the medium using the validated BOT wrapper
/// first. Leave every other encoding to the strict command planner.
pub fn floppy_capacity_cdb<'a>(command: &crate::bot::Command<'a>, medium: Medium) -> &'a [u8] {
    const LEGACY_LUN_SHIFT: u32          = 5;
    const CAPACITY        : [u8; CDB_10] = [READ_CAPACITY_10, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    match command.cdb {
        [READ_CAPACITY_10, field, 0, 0, 0, 0, 0, 0, 0, 0]
            if medium.floppy()
                && u16::from(*field) == u16::from(command.lun) << LEGACY_LUN_SHIFT =>
        {
            &CAPACITY
        }

        _ => command.cdb,
    }
}

fn format_capacities(
    medium    : Medium,
    allocation: [u8; 2],
    reply     : &mut [u8; REPLY_BYTES],
) -> Result<Operation, Sense> {
    reply[3] = 8;
    reply[4..8].copy_from_slice(&medium.blocks().to_be_bytes());
    reply[8] = 2; // current formatted medium
    reply[10..12].copy_from_slice(&(BLOCK as u16).to_be_bytes());
    Ok(Operation::Reply(
        usize::from(u16::from_be_bytes(allocation)).min(12),
    ))
}

/// One logical synthetic drive on transparent SCSI. Retain across media
/// changes. Rebuild only on fresh attachment from the active settings.
#[derive(Clone, Copy)]
pub struct DriveAttachment {
    report_formats: bool,
}

/// Transparent read-only compatibility. A host may declare a larger fixed
/// envelope. Preserve meaningful fields, including the control byte. Never
/// shorten an unknown opcode, a write, a variable command or nonzero padding.
/// Allocation length and BOT phase checks remain with their respective owners.
pub(crate) fn transparent_cdb(cdb: &[u8]) -> &[u8] {
    let width = match cdb.first() {
        Some(&TEST_UNIT_READY | &REQUEST_SENSE | &INQUIRY | &MODE_SENSE_6)            => CDB_6,
        Some(&READ_FORMAT_CAPACITIES | &READ_CAPACITY_10 | &READ_10 | &MODE_SENSE_10) => CDB_10,
        _                                                                             => return cdb,
    };

    if     matches!(cdb.len(), CDB_10 | CDB_12 | CDB_16)
        && cdb.len() > width
        && cdb[width..].iter().all(|&byte| byte == 0)
    {
        &cdb[..width]
    } else {
        cdb
    }
}

impl DriveAttachment {
    pub fn attach(drive: &crate::settings::Drive<'_>, initial: Option<Medium>) -> Option<Self> {
        use crate::settings::Presentation;

        if initial.is_some_and(|medium| !medium.floppy()) {
            return None;
        }

        let report_formats = match drive.presentation {
            Presentation::Floppy  => true,
            Presentation::Generic => false,

            Presentation::Auto => match initial {
                #[cfg(any(not(target_os = "none"), feature = "geometry-probes"))]
                Some(Medium::Synthetic360 | Medium::Synthetic2880) => false,

                _ => true,
            },
        };

        Some(Self { report_formats })
    }

    /// The caller selects by logical role and handles absent media separately.
    /// Generic declines the optional query. Capacity and write policy are unchanged.
    pub fn prepare(
        &self,
        command: &crate::bot::Command<'_>,
        sense  : Sense,
        medium : Medium,
        reply  : &mut [u8; REPLY_BYTES],
    ) -> Result<Operation, Sense> {
        reply.fill(0);

        if !medium.floppy() {
            return Err(Sense::BAD_FIELD);
        }

        match floppy_capacity_cdb(command, medium) {
            [READ_FORMAT_CAPACITIES, ..] if !self.report_formats => Err(Sense::BAD_OPCODE),

            [READ_FORMAT_CAPACITIES, 0, 0, 0, 0, 0, 0, hi, lo, 0] => {
                format_capacities(medium, [*hi, *lo], reply)
            }

            [READ_FORMAT_CAPACITIES, ..] => Err(Sense::BAD_FIELD),
            cdb                          => prepare_read_only(cdb, sense, medium, reply),
        }
    }
}

#[path = "floppy_commands.rs"]
pub mod floppy;
