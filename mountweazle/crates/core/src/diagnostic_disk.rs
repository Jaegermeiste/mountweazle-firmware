// SPDX-License-Identifier: MIT
//! Sparse GPT wrapper for the M1 synthetic diagnostic partition. No disk APIs.
//! Identifiers are GPT wire-order bytes, supplied by the experiment owner.
use crate::{
    SECTOR_BYTES,
    diagnostic_fat::{Error, SECTORS, Sector, Volume},
    record,
};

pub const DISK_SECTORS : u32      = 8192;
pub const START        : u32      = 2048;
    const ENTRY_COUNT  : usize    =  128;
    const ENTRY_BYTES  : usize    =  128;
    const TABLE_SECTORS: u32      = (ENTRY_COUNT * ENTRY_BYTES).div_ceil(SECTOR_BYTES) as u32;
    const LAST         : u32      = DISK_SECTORS - 1;

    const BASIC_DATA   : [u8; 16] = [
    0xa2, 0xa0, 0xd0, 0xeb, 0xe5, 0xb9, 0x33, 0x44, 0x87, 0xc0, 0x68, 0xb6, 0xb7, 0x26, 0x99, 0xc7,
];

pub struct Layout {
    disk     : [u8; 16],
    entry    : [u8; ENTRY_BYTES],
    table_crc: u32,
}

impl Layout {
    /// Build once per attachment. Preserve access when an independent CDC
    /// recovery path cannot be provided, or the operator requested recovery.
    pub fn for_attach(
        disk         : [u8; 16],
        partition    : [u8; 16],
        policy       : crate::settings::Diagnostics,
        cdc_available: bool,
        recover      : bool,
    ) -> Result<Option<Self>, Error> {
        use crate::settings::Diagnostics;

        if policy == Diagnostics::Disabled && cdc_available && !recover {
            return Ok(None);
        }

        Self::new(
            disk,
            partition,
            !recover && policy == Diagnostics::AutoLetter,
        )
        .map(Some)
    }

    /// Build the GPT entry once per attachment. Suppressing a default letter
    /// sets a partition attribute. The host still controls letter assignment.
    pub fn new(disk: [u8; 16], partition: [u8; 16], auto_letter: bool) -> Result<Self, Error> {
        if disk == [0; 16] || partition == [0; 16] || disk == partition {
            return Err(Error::Corrupt);
        }

        let mut entry = [0; ENTRY_BYTES];
        entry[..16]  .copy_from_slice(&BASIC_DATA);
        entry[16..32].copy_from_slice(&partition);
        entry[32..40].copy_from_slice(&u64::from(START).to_le_bytes());
        entry[40..48].copy_from_slice(&u64::from(START + SECTORS - 1).to_le_bytes());

        if !auto_letter {
            entry[55] = 0x80;
        }

        for (word, ch) in entry[56..]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip("MountWeazle diagnostic".encode_utf16())
        {
            *word = ch.to_le_bytes();
        }

        let mut crc = record::crc32_update(!0, &entry);

        for _ in 1..ENTRY_COUNT {
            crc = record::crc32_update(crc, &[0; ENTRY_BYTES]);
        }

        Ok(Self {
            disk,
            entry,
            table_crc: !crc,
        })
    }

    pub fn read(&self, volume: &Volume<'_>, lba: u32, out: &mut Sector) -> Result<(), Error> {
        out.fill(0);

        match lba {
            0 => {
                // Protective MBR, single EE partition covering all remaining LBAs.
                out[447..450].copy_from_slice(&[0, 2, 0]);
                out[450] = 0xee;
                out[451..454].fill(0xff);
                out[454..458].copy_from_slice(&1u32.to_le_bytes());
                out[458..462].copy_from_slice(&LAST.to_le_bytes());
                out[510..]   .copy_from_slice(&[0x55, 0xaa]);
            }

            1 | LAST => {
                out[..8]   .copy_from_slice(b"EFI PART");
                out[8..12] .copy_from_slice(&0x10000u32.to_le_bytes());
                out[12..16].copy_from_slice(&92u32.to_le_bytes());

                for (at, field_value) in [
                    (24, lba),
                    (32, if lba == 1 { LAST } else { 1 }),
                    (40, 2 + TABLE_SECTORS),
                    (48, LAST - TABLE_SECTORS - 1),
                    (72, if lba == 1 { 2 } else { LAST - TABLE_SECTORS }),
                ] {
                    out[at..at + 8].copy_from_slice(&u64::from(field_value).to_le_bytes());
                }

                out[56..72].copy_from_slice(&self.disk);
                out[80..84].copy_from_slice(&(ENTRY_COUNT as u32).to_le_bytes());
                out[84..88].copy_from_slice(&(ENTRY_BYTES as u32).to_le_bytes());
                out[88..92].copy_from_slice(&self.table_crc.to_le_bytes());
                let crc = record::checksum(&out[..92]);
                out[16..20].copy_from_slice(&crc.to_le_bytes());
            }

            sector_lba if sector_lba == 2 || sector_lba == LAST - TABLE_SECTORS => {
                out[..ENTRY_BYTES].copy_from_slice(&self.entry)
            }

            sector_lba if (START..START + SECTORS).contains(&sector_lba) => {
                volume.read(sector_lba - START, out)?;

                if sector_lba == START {
                    out[28..32].copy_from_slice(&START.to_le_bytes());
                }
            }

            sector_lba if sector_lba >= DISK_SECTORS => return Err(Error::Address),
            _                                        => {}
        }

        Ok(())
    }

    /// Preflight a nonempty WRITE data phase in disk bytes before accepting OUT
    /// packets. Return the first FAT sector. Zero-block commands have no data phase.
    pub fn write_start(offset: usize, bytes: usize) -> Result<u32, Error> {
        if bytes == 0 || !offset.is_multiple_of(SECTOR_BYTES) || !bytes.is_multiple_of(SECTOR_BYTES)
        {
            return Err(Error::Size);
        }

        let last = offset.checked_add(bytes - 1).ok_or(Error::Address)?;

        if last / SECTOR_BYTES >= DISK_SECTORS as usize {
            return Err(Error::Address);
        }

        let first = Self::partition_lba((offset / SECTOR_BYTES) as u32)?;
        Self::partition_lba((last / SECTOR_BYTES) as u32)?;
        Ok(first)
    }

    /// Apply one fully received command to RAM. The exclusive borrow keeps the
    /// directory and FAT stable between validation and publication. The caller
    /// still owns durable commit and must discard incomplete transfers on reset.
    pub fn write_ram(volume: &mut Volume<'_>, offset: usize, data: &[u8]) -> Result<(), Error> {
        let first        = Self::write_start(offset, data.len())?;
        let (sectors, _) = data.as_chunks::<SECTOR_BYTES>();

        // A protected tail must reject the whole request before its first copy.
        for (index, sector) in sectors.iter().enumerate() {
            volume.check_write(first + index as u32, sector)?;
        }

        for (index, sector) in sectors.iter().enumerate() {
            volume.write(first + index as u32, sector)?;
        }

        Ok(())
    }

    /// Translate a disk LBA only inside the diagnostic partition, excluding GPT metadata.
    pub fn partition_lba(lba: u32) -> Result<u32, Error> {
        if lba >= DISK_SECTORS {
            return Err(Error::Address);
        }

        lba.checked_sub(START)
            .filter(|&sector_lba| sector_lba < SECTORS)
            .ok_or(Error::Protected)
    }
}
