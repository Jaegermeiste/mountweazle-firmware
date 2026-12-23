// SPDX-License-Identifier: MIT
//! Small RAM-only FAT12 diagnostic partition fixture. Its sector API has no
//! address path into executable flash, active settings, or the event journal.
//! Keep the supplied status/active slices immutable throughout a mount.
use crate::SECTOR_BYTES;

pub type  Sector                           = [u8; SECTOR_BYTES];

    const FIRST_DATA           : u32       = 3;
    const FIRST_WRITABLE       : usize     = 7; // status plus up to four active settings sectors
    const STAGING_LBA          : u32       = FIRST_DATA + FIRST_WRITABLE as u32 - 2;
    const STAGING              : usize     = 8;
    const LAST                 : usize     = FIRST_WRITABLE + STAGING - 1;
    const REPORT_DIR           : usize     = LAST + 1;
    const REPORT_LBA           : u32       = FIRST_DATA + REPORT_DIR as u32 - 2;
    const DIRECTORY_ENTRY_BYTES: usize     = 32;
    const VOLUME_LABEL         : &[u8; 11] = b"MOUNTWEAZLE";
    const VOLUME_ATTRIBUTE     : u8        = 0x08;
    const LONG_NAME_ATTRIBUTE  : u8        = 0x0f;

// Preserve the checkpoint format: three protected entries precede saved files.
// Only the mounted directory has an additional protected label.
    const SAVED_FILES          : usize     = 3 * DIRECTORY_ENTRY_BYTES;
    const FIXED_ROOT           : usize     = SAVED_FILES + DIRECTORY_ENTRY_BYTES;
    const SAVED_END            : usize     = size_of::<Sector>() - DIRECTORY_ENTRY_BYTES;

fn has_extra_label(entries: &[u8]) -> bool {
    entries
        .as_chunks::<DIRECTORY_ENTRY_BYTES>()
        .0
        .iter()
        .any(|entry| {
            !matches!(entry[0], 0 | 0xe5)
                && entry[11] != LONG_NAME_ATTRIBUTE
                && entry[11] & VOLUME_ATTRIBUTE != 0
        })
}

// Refuse a full older root or a second label before importing any sectors.
pub(crate) fn compatible_saved_root(root: &Sector) -> bool {
    matches!(root[SAVED_END], 0 | 0xe5) && !has_extra_label(&root[SAVED_FILES..])
}

pub const SECTORS     : u32            =
    REPORT_LBA + 2 + 8; // directory, generation record, eight files
    const REPORT_NAMES: [&[u8; 11]; 8] = [
    b"README  TXT",
    b"CONFIG  ERR",
    b"RESULT  TXT",
    b"STATS   TXT",
    b"MEDIA   TXT",
    b"EVENTS  LOG",
    b"CRASH   TXT",
    b"VERSION TXT",
];

/// Immutable, producer-supplied observations for one mount. Empty files
/// explicitly carry no observations. Each has a bounded single-sector slot.
#[derive(Clone, Copy, Default)]
pub struct Reports<'a> {
    pub boot_id   : u32,
    pub generation: u32,
    pub files     : [&'a [u8]; 8],
}

impl<'a> Reports<'a> {
    /// A frozen first-fault report from the independent critical ring.
    pub fn set_crash(&mut self, snapshot: &'a [u8]) {
        const CRASH_SLOT: usize = 6;
        self.files[CRASH_SLOT] = snapshot;
    }

    /// Freeze the outcome of a staged settings check for the next mount.
    /// Keep the previous mount immutable. An empty report makes no claim
    /// about activation. Never echo host-controlled text or identifiers.
    pub fn set_config_result(
        &mut self,
        result: Result<&crate::settings::Candidate<'_>, &crate::snapshot::StagedError>,
    ) {
        use crate::settings::Problem;
        use crate::snapshot::{Error as Bundle, StagedError};
        const CONFIG_ERROR_SLOT: usize = 1;

        self.files[CONFIG_ERROR_SLOT] = match result {
            Ok(_)                                       => b"",
            Err(StagedError::Store(_))                  => b"Restore failed.\r\n",
            Err(StagedError::Revision)                  => b"Stale or missing save.\r\n",
            Err(StagedError::ProfileName)               => b"Invalid profile name.\r\n",
            Err(StagedError::Directory(Error::Missing)) => b"Missing INI file.\r\n",

            Err(StagedError::Directory(Error::Size) | StagedError::Bundle(Bundle::Size)) => {
                b"Settings too large.\r\n"
            }

            Err(StagedError::Directory(_)) => b"Invalid FAT data.\r\n",

            Err(StagedError::Bundle(Bundle::Invalid(reason))) => match reason.problem {
                Problem::OutsideEnvelope  => b"Outside drive limits.\r\n",
                Problem::MissingProfile   => b"Missing profile.\r\n",
                Problem::UnitConflict     => b"Drive unit conflict.\r\n",
                Problem::InstanceConflict => b"Duplicate drive ID.\r\n",
                Problem::ProfileLimit     => b"Too many profiles.\r\n",
                Problem::Unsupported      => b"Unsupported key/schema.\r\n",
                Problem::Missing          => b"Missing setting.\r\n",
                Problem::Duplicate        => b"Duplicate setting.\r\n",
                Problem::InvalidValue     => b"Invalid value.\r\n",
                Problem::Syntax           => b"Invalid INI syntax.\r\n",
                Problem::TooLarge         => b"Settings too large.\r\n",
            },

            Err(StagedError::Bundle(_)) => b"Invalid settings.\r\n",
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Address,
    Protected,
    Corrupt,
    Missing,
    Size,
}

pub struct Volume<'a> {
    status : &'a [u8],
    active : &'a [u8],
    reports: Reports<'a>,
    memory : &'a mut Workspace,
}

/// Place in static storage on target; mount initializes the entire volume in place.
pub struct Workspace {
    fat    : Sector,
    root   : Sector,
    staging: [Sector; STAGING],
}

impl Workspace {
    pub const fn empty() -> Self {
        Self {
            fat    : [0; SECTOR_BYTES],
            root   : [0; SECTOR_BYTES],
            staging: [[0; SECTOR_BYTES]; STAGING],
        }
    }
}

fn put16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

// Share FAT12 decoding across protected-chain checks in the size-limited ARM image.
#[inline(never)]
fn link(table: &Sector, cluster: usize) -> usize {
    let raw = usize::from(word(table, cluster + cluster / 2));

    if cluster.is_multiple_of(2) {
        raw & 0xfff
    } else {
        raw >> 4
    }
}

/// Two FAT12 entries share a byte. Preserve the neighboring cluster’s nibble.
fn set_link(table: &mut Sector, cluster: usize, value: u16) {
    let offset       = cluster + cluster / 2;
    let packed_links = word(table, offset);
    put16(
        table,
        offset,
        if cluster.is_multiple_of(2) {
            packed_links & 0xf000 | value
        } else {
            packed_links & 0xf | value << 4
        },
    );
}

// All callers supply fixed-size directory slots. Keep those bounds visible
// when regenerating the report directory on the last USB packet.
#[inline(always)]
fn entry(
    directory_entry: &mut [u8],
    name           : &[u8; 11],
    attributes     : u8,
    cluster        : u16,
    file_bytes     : usize,
) {
    directory_entry[..11].copy_from_slice(name);
    directory_entry[11] = attributes;
    put16(directory_entry, 26, cluster);
    directory_entry[28..32].copy_from_slice(&(file_bytes as u32).to_le_bytes());
}

// FAT short entries carry a two-byte DIR_LstAccDate. Windows can coalesce
// read timestamps and an editor save in the same sector. Accept and discard
// those timestamps only for existing generated regular files.
fn generated_matches(
    expected: &mut [u8; DIRECTORY_ENTRY_BYTES],
    proposed: &[u8; DIRECTORY_ENTRY_BYTES],
) -> bool {
    const ACCESS_DATE   : usize = 18;
    const READ_ONLY_FILE: u8    =  1;

    // Normalize only the access date in the scratch copy of each entry.
    // Word loads use byte arrays so callers need no alignment guarantee.

    if expected[11] == READ_ONLY_FILE {
        expected[ACCESS_DATE..ACCESS_DATE + 2]
            .copy_from_slice(&proposed[ACCESS_DATE..ACCESS_DATE + 2]);
    }

    expected
        .as_chunks::<4>()
        .0
        .iter()
        .zip(proposed.as_chunks::<4>().0)
        .all(|(left, right)| u32::from_le_bytes(*left) == u32::from_le_bytes(*right))
}

impl<'a> Volume<'a> {
    pub fn new(
        status: &'a [u8],
        active: &'a [u8],
        memory: &'a mut Workspace,
    ) -> Result<Self, Error> {
        Self::with_reports(status, active, Reports::default(), memory)
    }

    pub fn with_reports(
        status : &'a [u8],
        active : &'a [u8],
        reports: Reports<'a>,
        memory : &'a mut Workspace,
    ) -> Result<Self, Error> {
        if     reports.files.iter().any(|bytes| bytes.len() > SECTOR_BYTES)
            || status.len() > SECTOR_BYTES
            || active.len() > crate::settings::MAX_PAYLOAD
        {
            return Err(Error::Size);
        }

        memory.root.fill(0);
        let mut volume = Self {
            status,
            reports,
            active,
            memory,
        };
        entry(
            &mut volume.memory.root,
            b"STATUS  TXT",
            1,
            if status.is_empty() { 0 } else { 2 },
            status.len(),
        );
        entry(
            &mut volume.memory.root[32..],
            b"ACTIVE  INI",
            1,
            if active.is_empty() { 0 } else { 3 },
            active.len(),
        );
        entry(
            &mut volume.memory.root[64..],
            b"REPORTS    ",
            0x11,
            REPORT_DIR as u16,
            0,
        );
        entry(
            &mut volume.memory.root[SAVED_FILES..],
            VOLUME_LABEL,
            VOLUME_ATTRIBUTE,
            0,
            0,
        );
        volume.regenerate();
        Ok(volume)
    }

    fn report_entry(&self, index: usize, out: &mut [u8]) {
        const FIRST_REPORT: usize = 3;

        match index {
            0 => entry(out, b".          ", 0x10, REPORT_DIR as u16, 0),
            1 => entry(out, b"..         ", 0x10, 0, 0),
            2 => entry(out, b"SNAPSHOTBIN", 1, (REPORT_DIR + 1) as u16, 12),

            _ => {
                let slot = index - FIRST_REPORT;

                if let Some(bytes) = self.reports.files.get(slot) {
                    let cluster = if bytes.is_empty() {
                        0
                    } else {
                        (REPORT_DIR + 2 + slot) as u16
                    };

                    entry(out, REPORT_NAMES[slot], 1, cluster, bytes.len());
                }
            }
        }
    }

    pub fn read(&self, lba: u32, out: &mut Sector) -> Result<(), Error> {
        out.fill(0);

        match lba {
            0 => {
                out[..3]  .copy_from_slice(&[0xeb, 0x3c, 0x90]);
                out[3..11].copy_from_slice(b"MWTEST  ");
                put16(out, 11, SECTOR_BYTES as u16);
                out[13] = 1;
                put16(out, 14, 1);
                out[16] = 1;
                put16(out, 17, 16);
                put16(out, 19, SECTORS as u16);
                out[21] = 0xf8;
                put16(out, 22, 1);
                put16(out, 24, 1);
                put16(out, 26, 1);
                out[38] = 0x29;
                out[43..54].copy_from_slice(VOLUME_LABEL);
                out[54..62].copy_from_slice(b"FAT12   ");
                out[510..] .copy_from_slice(&[0x55, 0xaa]);
            }

            1 => *out = self.memory.fat,
            2 => *out = self.memory.root,
            3 => out[..self.status.len()].copy_from_slice(self.status),

            sector_lba if (4..STAGING_LBA).contains(&sector_lba) => {
                let start = (sector_lba - 4) as usize * SECTOR_BYTES;

                if let Some(bytes) = self.active.get(start..) {
                    let len = bytes.len().min(SECTOR_BYTES);
                    out[..len].copy_from_slice(&bytes[..len]);
                }
            }

            sector_lba if (STAGING_LBA..REPORT_LBA).contains(&sector_lba) => {
                *out = self.memory.staging[(sector_lba - STAGING_LBA) as usize]
            }

            REPORT_LBA => {
                for (index, dst) in out
                    .as_chunks_mut::<DIRECTORY_ENTRY_BYTES>()
                    .0
                    .iter_mut()
                    .enumerate()
                {
                    self.report_entry(index, dst);
                }
            }

            sector_lba if sector_lba == REPORT_LBA + 1 => {
                out[..4]  .copy_from_slice(b"MWS1");
                out[4..8] .copy_from_slice(&self.reports.boot_id.to_le_bytes());
                out[8..12].copy_from_slice(&self.reports.generation.to_le_bytes());
            }

            sector_lba if (REPORT_LBA + 2..SECTORS).contains(&sector_lba) => {
                let bytes = self.reports.files[(sector_lba - REPORT_LBA - 2) as usize];
                out[..bytes.len()].copy_from_slice(bytes);
            }

            _ => return Err(Error::Address),
        }

        Ok(())
    }

    /// Acknowledgement here denotes a RAM write only. Production must connect
    /// durable staging before reporting persisted host writes.
    pub fn check_write(&self, lba: u32, input: &Sector) -> Result<(), Error> {
        match lba {
            1 => {
                if input[..3] != self.memory.fat[..3]
                    || (REPORT_DIR..REPORT_DIR + 10)
                        .any(|cluster| link(input, cluster) != link(&self.memory.fat, cluster))
                    || (2..FIRST_WRITABLE)
                        .any(|cluster| link(input, cluster) != link(&self.memory.fat, cluster))
                {
                    return Err(Error::Protected);
                }
            }

            2 => {
                if !self.memory.root[..FIXED_ROOT]
                    .as_chunks::<DIRECTORY_ENTRY_BYTES>()
                    .0
                    .iter()
                    .zip(input.as_chunks::<DIRECTORY_ENTRY_BYTES>().0.iter())
                    .all(|(expected, proposed)| {
                        let mut copy = *expected;
                        generated_matches(&mut copy, proposed)
                    })
                    || has_extra_label(&input[FIXED_ROOT..])
                {
                    return Err(Error::Protected);
                }
            }

            REPORT_LBA => {
                for (index, proposed) in input
                    .as_chunks::<DIRECTORY_ENTRY_BYTES>()
                    .0
                    .iter()
                    .enumerate()
                {
                    let mut expected = [0; DIRECTORY_ENTRY_BYTES];
                    self.report_entry(index, &mut expected);

                    if !generated_matches(&mut expected, proposed) {
                        return Err(Error::Protected);
                    }
                }
            }

            sector_lba if (STAGING_LBA..REPORT_LBA).contains(&sector_lba) => {}
            sector_lba if sector_lba < SECTORS => return Err(Error::Protected),
            _ => return Err(Error::Address),
        }

        Ok(())
    }

    pub fn write(&mut self, lba: u32, input: &Sector) -> Result<(), Error> {
        self.write_batch(lba, core::slice::from_ref(input))
    }

    /// Validate the entire batch under one exclusive borrow. A protected
    /// tail rejects the request before any copy. Rebuilding and comparing
    /// the generated directory twice would exceed the USB service budget.
    pub(crate) fn write_batch(&mut self, first: u32, sectors: &[Sector]) -> Result<(), Error> {
        for (index, sector) in sectors.iter().enumerate() {
            self.check_write(first + index as u32, sector)?;
        }

        for (index, input) in sectors.iter().enumerate() {
            let lba = first + index as u32;

            match lba {
                1          => self.memory.fat = *input,
                2          => self.memory.root[FIXED_ROOT..].copy_from_slice(&input[FIXED_ROOT..]),
                REPORT_LBA => {} // No host metadata is retained for generated files.
                _          => self.memory.staging[(lba - STAGING_LBA) as usize] = *input,
            }
        }

        Ok(())
    }

    /// Freeze the directory by borrowing the entire volume. Validate all
    /// visible short-file chains before exposing any candidate bytes.
    pub fn candidate(&self, out: &mut [u8]) -> Result<usize, Error> {
        self.staged_file(b"CONFIG  INI", out)
    }

    /// Access one canonical short name in the same frozen root view.
    pub fn staged_file(&self, name: &[u8; 11], out: &mut [u8]) -> Result<usize, Error> {
        let (mut cluster, size) = self.lookup(name)?.ok_or(Error::Missing)?;
        let dest                = out.get_mut(..size).ok_or(Error::Size)?;

        for chunk in dest.chunks_mut(SECTOR_BYTES) {
            chunk.copy_from_slice(&self.memory.staging[cluster - FIRST_WRITABLE][..chunk.len()]);
            cluster = link(&self.memory.fat, cluster);
        }

        Ok(size)
    }

    pub(crate) fn validate_directory(&self) -> Result<(), Error> {
        self.lookup(b"CONFIG  INI").map(|_| ())
    }

    fn lookup(&self, name: &[u8; 11]) -> Result<Option<(usize, usize)>, Error> {
        let mut claimed = 0u16;
        let mut found   = None;

        for (slot, entry) in self.memory.root[FIXED_ROOT..]
            .as_chunks::<32>()
            .0
            .iter()
            .enumerate()
        {
            if entry[0] == 0 {
                break;
            }

            if entry[0] == 0xe5 || entry[11] == 0x0f {
                continue;
            }

            let duplicate = self.memory.root[FIXED_ROOT..FIXED_ROOT + 32 * slot]
                                .as_chunks::<32>()
                                .0
                                .iter()
                                .any(|prior_entry| {
                                    prior_entry[0] != 0xe5
                                        && prior_entry[11] != 0x0f
                                        && prior_entry[..11].eq_ignore_ascii_case(&entry[..11])
                                });

            if duplicate
                || entry[11] & 0xd8 != 0
                || word(entry, 20) != 0
                || (entry[..11].eq_ignore_ascii_case(b"REPORTS    ")
                    || entry[..11].eq_ignore_ascii_case(b"ACTIVE  INI")
                    || entry[..11].eq_ignore_ascii_case(b"STATUS  TXT"))
            {
                return Err(Error::Corrupt);
            }

            let     size    = u32::from_le_bytes(entry[28..32].try_into().unwrap()) as usize;
            let mut cluster = usize::from(word(entry, 26));

            if size > STAGING * SECTOR_BYTES || (size == 0 && cluster != 0) {
                return Err(Error::Corrupt);
            }

            if entry[..11].eq_ignore_ascii_case(name) && found.replace((cluster, size)).is_some() {
                return Err(Error::Corrupt);
            }

            for i in 0..size.div_ceil(SECTOR_BYTES) {
                if !(FIRST_WRITABLE..=LAST).contains(&cluster) || claimed & (1 << cluster) != 0 {
                    return Err(Error::Corrupt);
                }

                claimed |= 1 << cluster;
                cluster = link(&self.memory.fat, cluster);

                if i + 1 == size.div_ceil(SECTOR_BYTES) && cluster < 0xff8 {
                    return Err(Error::Corrupt);
                }
            }
        }

        // A frozen snapshot with orphaned allocations is incomplete or damaged.
        // The caller may take another snapshot after the editor finishes.
        if (FIRST_WRITABLE..=LAST)
            .any(|cluster| claimed & (1 << cluster) == 0 && link(&self.memory.fat, cluster) != 0)
        {
            return Err(Error::Corrupt);
        }

        Ok(found)
    }

    /// Reconstruct only firmware-owned FAT12 links while the host is quiescent.
    /// A USB reset can interrupt an editor between directory and FAT writes.
    /// Never infer staging loss from a temporary mismatch. Return true on repair.
    pub fn repair_generated_fat(&mut self) -> bool {
        let     header   = [0xf8, 0xff, 0xff];
        let mut repaired = self.memory.fat[..3] != header;
        self.memory.fat[..3].copy_from_slice(&header);
        let mut restore = |cluster: usize, expected: u16| {
            if link(&self.memory.fat, cluster) != usize::from(expected) {
                set_link(&mut self.memory.fat, cluster, expected);
                repaired = true;
            }
        };
        restore(2, if self.status.is_empty() { 0xff7 } else { 0xfff });
        let used = self.active.len().div_ceil(SECTOR_BYTES);

        for cluster_index in 0..4 {
            let next = if cluster_index >= used {
                0xff7
            } else if cluster_index + 1 == used {
                0xfff
            } else {
                4 + cluster_index as u16
            };

            restore(3 + cluster_index, next);
        }

        restore(REPORT_DIR,     0xfff);
        restore(REPORT_DIR + 1, 0xfff);

        for (i, file) in self.reports.files.iter().enumerate() {
            restore(
                REPORT_DIR + 2 + i,
                if file.is_empty() { 0xff7 } else { 0xfff },
            );
        }

        repaired
    }

    /// Rebuild from independent snapshots after detected damage. Discards RAM
    /// staging. A caller must report this loss and invalidate pending imports.
    pub fn regenerate(&mut self) {
        self.memory.fat.fill(0);
        self.memory.root[FIXED_ROOT..].fill(0);
        self.repair_generated_fat();
        entry(
            &mut self.memory.root[FIXED_ROOT..],
            b"CONFIG  INI",
            0x20,
            0,
            0,
        );
        entry(
            &mut self.memory.root[FIXED_ROOT + 32..],
            b"COMMAND INI",
            0x20,
            0,
            0,
        );
        self.memory.staging.fill([0; SECTOR_BYTES]);
    }
}

// Only staging metadata and writable clusters enter a durable checkpoint.
// Canonicalize protected bytes so a different generated snapshot on reboot
// cannot reactivate stale file entries or change reserved cluster ownership.
           const SAVED_FAT             : usize = 0;
pub(crate) const SAVED_ROOT            : usize = 1;
           const SAVED_METADATA_SECTORS: usize = SAVED_ROOT + 1;
pub(crate) const STAGED_SECTORS        : usize = STAGING + SAVED_METADATA_SECTORS;

impl Volume<'_> {
    /// Export only writable metadata and staged data, in checkpoint order.
    pub(crate) fn export_stage(&self, sector_index: usize, out: &mut Sector) {
        match sector_index {
            SAVED_FAT => {
                out.fill(0);

                for cluster in FIRST_WRITABLE..=LAST {
                    set_link(out, cluster, link(&self.memory.fat, cluster) as u16);
                }
            }

            SAVED_ROOT => {
                out.fill(0);
                out[SAVED_FILES..SAVED_END].copy_from_slice(&self.memory.root[FIXED_ROOT..]);
            }

            _ => *out = self.memory.staging[sector_index - SAVED_METADATA_SECTORS],
        }
    }

    /// Overlay one validated checkpoint sector without replacing generated files.
    pub(crate) fn import_stage(&mut self, sector_index: usize, bytes: &Sector) {
        match sector_index {
            SAVED_FAT => {
                for cluster in FIRST_WRITABLE..=LAST {
                    set_link(&mut self.memory.fat, cluster, link(bytes, cluster) as u16);
                }
            }

            SAVED_ROOT => {
                self.memory.root[FIXED_ROOT..].copy_from_slice(&bytes[SAVED_FILES..SAVED_END])
            }

            _ => self.memory.staging[sector_index - SAVED_METADATA_SECTORS] = *bytes,
        }
    }
}

// Windows 11 created exactly two long entries before each observed short
// alias. Match the complete UTF-16 name, padding, order and alias checksum.
// No general directory traversal or decoding of host file contents.
fn windows_name(entries: &[u8], name: &[u8], alias: &[u8; 11], attributes: u8, size: u32) -> bool {
    const POSITIONS: [usize; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
    let checksum =  alias
                        .iter()
                        .fold(0u8, |sum, byte| sum.rotate_right(1).wrapping_add(*byte));
    let short    = &entries[2 * DIRECTORY_ENTRY_BYTES..];
    short[..11] == *alias
        && short[11] == attributes
        && word(short, 20) == 0
        && short[28..32] == size.to_le_bytes()
        && [0x42, 1].into_iter().enumerate().all(|(slot, ordinal)| {
            let entry = &entries[slot * DIRECTORY_ENTRY_BYTES..];
            entry[0] == ordinal
                && entry[11..14] == [LONG_NAME_ATTRIBUTE, 0, checksum]
                && word(entry, 26) == 0
                && POSITIONS.iter().enumerate().all(|(index, &offset)| {
                    let name_index = (1 - slot) * POSITIONS.len() + index;

                    let expected = if name_index == name.len() {
                        0
                    } else {
                        name.get(name_index).copied().map_or(u16::MAX, u16::from)
                    };

                    word(entry, offset) == expected
                })
        })
}

impl Volume<'_> {
    /// On an isolated, frozen editor snapshot only. Discard the observed
    /// Windows indexing directory before sealing. Never edit a mounted FAT.
    /// Reject unfamiliar layouts and preserve the snapshot on error.
    /// The caller supplies the permitted short names for this workflow.
    pub fn normalize_editor_stage(&mut self, permitted: &[&[u8; 11]]) -> Result<bool, Error> {
        let removed = self.remove_index(permitted)?;
        // The validated chains are disjoint and bounded. Omit deleted names,
        // unused directory slots, abandoned clusters and the last sector tail.
        let mut ended = false;

        for entry in self.memory.root[FIXED_ROOT..]
            .as_chunks_mut::<DIRECTORY_ENTRY_BYTES>()
            .0
        {
            ended |= entry[0] == 0;

            if ended {
                entry.fill(0);
            } else if entry[0] == 0xe5 {
                entry[1..].fill(0);
            } else {
                let length = u32::from_le_bytes(entry[28..32].try_into().unwrap()) as usize;
                let used   = length % size_of::<Sector>();

                if used != 0 {
                    let mut last = usize::from(word(entry, 26));

                    for _ in 0..length / size_of::<Sector>() {
                        last = link(&self.memory.fat, last);
                    }

                    self.memory.staging[last - FIRST_WRITABLE][used..].fill(0);
                }
            }
        }

        for cluster in FIRST_WRITABLE..=LAST {
            if link(&self.memory.fat, cluster) == 0 {
                self.memory.staging[cluster - FIRST_WRITABLE].fill(0);
            }
        }

        Ok(removed)
    }

    fn check_editor_entries(&self, permitted: &[&[u8; 11]]) -> Result<(), Error> {
        self.validate_directory()?;

        for entry in self.memory.root[FIXED_ROOT..]
            .as_chunks::<DIRECTORY_ENTRY_BYTES>()
            .0
        {
            if entry[0] == 0 {
                break;
            }

            if entry[0] != 0xe5
                && (entry[11] == LONG_NAME_ATTRIBUTE
                    || !permitted
                        .iter()
                        .any(|name| entry[..11].eq_ignore_ascii_case(*name)))
            {
                return Err(Error::Corrupt);
            }
        }

        Ok(())
    }

    fn remove_index(&mut self, permitted: &[&[u8; 11]]) -> Result<bool, Error> {
        const ENTRY                  : usize = DIRECTORY_ENTRY_BYTES;
        const DIRECTORY              : u8    = 0x10;
        const HIDDEN_SYSTEM_DIRECTORY: u8    = 0x16;
        const ARCHIVE                : u8    = 0x20;
        let root       = &self.memory.root;
        let Some(slot) =  root
            .as_chunks::<ENTRY>()
            .0
            .iter()
            .skip(FIXED_ROOT / ENTRY)
            .take_while(|entry| entry[0] != 0)
            .position(|entry| entry[0] != 0xe5 && entry[11] & DIRECTORY != 0)
        else {
            self.check_editor_entries(permitted)?;
            return Ok(false);
        };
        let short = FIXED_ROOT + slot * ENTRY;

        if slot < 2
            || root[short + ENTRY..].iter().any(|&byte| byte != 0)
            || !windows_name(
                &root[short - 2 * ENTRY..],
                b"System Volume Information",
                b"SYSTEM~1   ",
                HIDDEN_SYSTEM_DIRECTORY,
                0,
            )
        {
            return Err(Error::Corrupt);
        }

        let directory = usize::from(word(root, short + 26));

        if !(FIRST_WRITABLE..=LAST).contains(&directory) {
            return Err(Error::Corrupt);
        }

        let contents = &self.memory.staging[directory - FIRST_WRITABLE];

        for (entry, name, cluster) in [
            (&contents[..], b".          ", directory),
            (&contents[ENTRY..], b"..         ", 0),
        ] {
            if     entry[..11]                  != *name
                || entry[11]                    !=  DIRECTORY
                || word(entry, 20)              != 0
                || usize::from(word(entry, 26)) != cluster
                || entry[28..32]                != [0; 4]
            {
                return Err(Error::Corrupt);
            }
        }

        // Windows creates these children in either order. The first alias
        // only selects the layout. Validate both complete records before
        // changing the root or FAT, and require exactly one of each.
        let first          = &contents[2 * ENTRY..];
        let second         = &contents[5 * ENTRY..];
        let settings_alias =  b"WPSETT~1DAT";

        let (indexer, settings) = if first[2 * ENTRY..][..11] == *settings_alias {
            (second, first)
        } else {
            (first, second)
        };

        if     !windows_name(indexer, b"IndexerVolumeGuid", b"INDEXE~1   ", ARCHIVE, 76)
            || !windows_name(settings, b"WPSettings.dat", settings_alias, ARCHIVE, 12)
            ||  contents[8 * ENTRY..].iter().any(|&byte| byte != 0)
        {
            return Err(Error::Corrupt);
        }

        let clusters = [
            directory,
            usize::from(word(contents, 4 * ENTRY + 26)),
            usize::from(word(contents, 7 * ENTRY + 26)),
        ];

        for (index, &cluster) in clusters.iter().enumerate() {
            if     !(FIRST_WRITABLE..=LAST).contains(&cluster)
                ||  clusters[..index].contains(&cluster)
                ||  link(&self.memory.fat, cluster) != 0xfff
            {
                return Err(Error::Corrupt);
            }
        }

        // Temporarily hide only these three allocations. Existing validation
        // must still account for every other link, including cross-links.
        let start = short - 2 * ENTRY;
        self.memory.root[start] = 0;

        for cluster in clusters {
            set_link(&mut self.memory.fat, cluster, 0);
        }

        if let Err(error) = self.check_editor_entries(permitted) {
            self.memory.root[start] = 0x42;

            for cluster in clusters {
                set_link(&mut self.memory.fat, cluster, 0xfff);
            }

            return Err(error);
        }

        self.memory.root[start..].fill(0);

        Ok(true)
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;

    #[test]
    fn reset_repairs_protected_links_without_discarding_partial_editor_writes() {
        let mut memory = Workspace::empty();
        let     active = [0x51; SECTOR_BYTES + 1];
        let mut volume = Volume::new(b"ready", &active, &mut memory).unwrap();
        assert!(!volume.repair_generated_fat());

        // Both edges share FAT12 bytes with generated entries.
        set_link(&mut volume.memory.fat, FIRST_WRITABLE, 0xabc);
        set_link(&mut volume.memory.fat, LAST,           0xdef);
        volume.memory.staging[0].fill(0x55);
        let expected = volume.memory.fat;
        let root     = volume.memory.root;

        for cluster in (0..FIRST_WRITABLE).chain(REPORT_DIR..REPORT_DIR + 10) {
            for bit in 0..12 {
                let broken = link(&expected, cluster) as u16 ^ (1 << bit);
                set_link(&mut volume.memory.fat, cluster, broken);
                assert!(volume.repair_generated_fat());
                assert_eq!(volume.memory.fat, expected);
                assert!(!volume.repair_generated_fat());
            }
        }

        assert_eq!(volume.memory.root,       root);
        assert_eq!(volume.memory.staging[0], [0x55; SECTOR_BYTES]);
        assert_eq!(volume.active,            active);
    }
}
