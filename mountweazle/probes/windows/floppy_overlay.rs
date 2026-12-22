// SPDX-License-Identifier: MIT
//! One volatile 1.44 MB test LUN. No flash, drive or physical-media backend.
//! Start in zeroed storage. Publish only complete sectors, serially.
//! Reset discards the caller's partial packet assembly, not completed sectors.

pub const BLOCK   : usize =  512;
pub const SECTORS : usize = 2880;
    const SLOTS   : usize =   48;
    const PRISTINE: u16   =    0;
    const FILL    : u16   =    1;
    const STORED  : u16   = FILL + 256;
    type  Sector          = [u8; BLOCK];

#[repr(C)]
pub struct Overlay {
    map      : [u16; SECTORS],
    allocated: [u8; SLOTS],
    storage  : [Sector; SLOTS],
}

impl Overlay {
    /// Apply to an independently generated pristine sector.
    pub fn read(&self, lba: usize, sector: &mut Sector) -> bool {
        match self.map.get(lba).copied() {
            Some(PRISTINE)            => (),
            Some(tag) if tag < STORED => sector.fill((tag - FILL) as u8),

            Some(tag) => {
                let slot = usize::from(tag - STORED);

                if self.allocated.get(slot) != Some(&1) {
                    return false;
                }

                *sector = self.storage[slot];
            }

            None => return false,
        }

        true
    }

    /// A full pool must preserve the previous sector and report failure.
    pub fn write(&mut self, lba: usize, sector: &Sector) -> bool {
        let Some(tag) = self.map.get_mut(lba) else {
            return false;
        };
        let current   = tag.checked_sub(STORED).map(usize::from);

        if let Some(slot) = current
            && self.allocated.get(slot) != Some(&1)
        {
            return false;
        }

        if sector.iter().all(|byte| *byte == sector[0]) {
            if let Some(slot) = current {
                self.allocated[slot] = 0;
            }

            *tag = FILL + u16::from(sector[0]);
            return true;
        }

        let Some(slot) = current.or_else(|| self.allocated.iter().position(|flag| *flag == 0))
        else {
            return false;
        };
        self.storage[slot]   = *sector;
        self.allocated[slot] = 1;
        *tag                 = STORED + slot as u16;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_bounds_full_overwrite_and_reuse() {
        let mut disk = Overlay {
            map      : [0; SECTORS],
            allocated: [0; SLOTS],
            storage  : [[0; BLOCK]; SLOTS],
        };
        let mut sector = [0x55; BLOCK];
        assert!(disk.read(0, &mut sector));
        assert_eq!(sector, [0x55; BLOCK]);
        assert!(!disk.read(SECTORS, &mut sector));
        assert!(!disk.write(usize::MAX, &sector));

        for lba in 0..SECTORS {
            assert!(disk.write(lba, &[lba as u8; BLOCK]));
        }

        for lba in 0..SECTORS {
            assert!(disk.read(lba, &mut sector));
            assert_eq!(sector, [lba as u8; BLOCK]);
        }

        for lba in 0..SLOTS {
            sector[0] = lba as u8;
            assert!(disk.write(lba, &sector));
        }

        assert!(!disk.write(SLOTS, &sector));
        assert!(disk.write(0, &sector));
        let mut check = [0; BLOCK];
        assert!(disk.read(SLOTS, &mut check));
        assert_eq!(check, [SLOTS as u8; BLOCK]);
        assert!(disk.write(1, &[0; BLOCK]));
        assert!(disk.write(SECTORS - 1, &sector));
        assert!(disk.read(0, &mut check));
        assert_eq!(check, sector);
        assert!(disk.read(1, &mut check));
        assert_eq!(check, [0; BLOCK]);
        disk.map[2] = u16::MAX;
        assert!(!disk.read(2, &mut check));
        assert!(!disk.write(2, &sector));
    }
}

// USB-IF UFI 1.0 §4.1, tables 5–8. Deliberately narrow test subset.
// No physical backend, implicit geometry, immediate completion or certification.
    const HEADS                 : usize   =  2;
    const TRACK_SECTORS         : usize   = 18;
    const CYLINDERS             : usize   = SECTORS / (HEADS * TRACK_SECTORS);
    const ERASED                : u8      = 0xf6;
    const FORMAT_WITH_DESCRIPTOR: u8      = 0x17;
    const OPTIONS_NO_CERTIFY    : u8      = 0xa0;
    const SINGLE_TRACK          : u8      = 0x10;
    const SIDE                  : u8      =  1;
pub const LIST_BYTES            : usize   = 12;
pub const DESCRIPTOR            : [u8; 8] = {
    let [a, b, c, d] = (SECTORS as u32).to_be_bytes();
    let [high, low]  = (BLOCK as u16).to_be_bytes();
    [a, b, c, d, 0, 0, high, low]
};

#[derive(Debug, PartialEq)]
pub enum FormatError {
    Command,
    Parameters,
    Storage,
}

impl Overlay {
    /// Call only after receiving the entire scoped OUT transfer. The caller
    /// serializes resets and must defer CSW until this operation returns.
    pub fn format_unit(&mut self, command: &[u8], parameters: &[u8]) -> Result<(), FormatError> {
        let &[
            0x04,
            FORMAT_WITH_DESCRIPTOR,
            cylinder,
            0,
            0..=1,
            0,
            0,
            0,
            length,
            0,
            0,
            0,
        ] = command
        else {
            return Err(FormatError::Command);
        };

        if usize::from(length) != LIST_BYTES || usize::from(cylinder) >= CYLINDERS {
            return Err(FormatError::Command);
        }

        let &[0, options, 0, 8, ref descriptor @ ..] = parameters else {
            return Err(FormatError::Parameters);
        };

        if descriptor != DESCRIPTOR {
            return Err(FormatError::Parameters);
        }

        let range = if options == OPTIONS_NO_CERTIFY && cylinder == 0 {
            0..SECTORS
        } else if options & !SIDE == OPTIONS_NO_CERTIFY | SINGLE_TRACK {
            let first =
                (usize::from(cylinder) * HEADS + usize::from(options & SIDE)) * TRACK_SECTORS;
            first..first + TRACK_SECTORS
        } else {
            return Err(FormatError::Parameters);
        };

        // Check every affected slot before recycling any. Formatting needs
        // no free slots and cannot exhaust the non-uniform sector pool.
        for &tag in &self.map[range.clone()] {
            if tag >= STORED && self.allocated.get(usize::from(tag - STORED)) != Some(&1) {
                return Err(FormatError::Storage);
            }
        }

        for tag in &mut self.map[range] {
            if *tag >= STORED {
                self.allocated[usize::from(*tag - STORED)] = 0;
            }

            *tag = FILL + u16::from(ERASED);
        }

        Ok(())
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;
    const COMMAND: [u8; 12] = [4, 0x17, 0, 0, 1, 0, 0, 0, 12, 0, 0, 0];
    const LIST   : [u8; 12] = [0, 0xa0, 0, 8, 0, 0, 0x0b, 0x40, 0, 0, 2, 0];
    fn fresh() -> Overlay {
        Overlay {
            map      : [0; SECTORS],
            allocated: [0; SLOTS],
            storage  : [[0; BLOCK]; SLOTS],
        }
    }

    #[test]
    fn every_side_and_cylinder_preserves_neighbors() {
        for track in 0..CYLINDERS * HEADS {
            let mut disk    = fresh();
            let mut command = COMMAND;
            command[2] = (track / HEADS) as u8;
            let mut list = LIST;
            list[1] |= SINGLE_TRACK | (track % HEADS) as u8;
            disk.format_unit(&command, &list).unwrap();

            for (lba, tag) in disk.map.iter().enumerate() {
                assert_eq!(
                    *tag,
                    if lba / TRACK_SECTORS == track {
                        FILL + u16::from(ERASED)
                    } else {
                        PRISTINE
                    }
                );
            }
        }
    }

    #[test]
    fn whole_format_recycles_exhausted_pool() {
        let mut disk    = fresh();
        let mut pattern = [0; BLOCK];
        pattern[1] = 1;

        for lba in 0..SLOTS {
            assert!(disk.write(lba, &pattern));
        }

        assert!(!disk.write(SLOTS, &pattern));
        disk.format_unit(&COMMAND, &LIST).unwrap();

        for lba in 0..SECTORS {
            let mut sector = [0; BLOCK];
            assert!(disk.read(lba, &mut sector));
            assert_eq!(sector, [ERASED; BLOCK]);
        }

        for lba in 0..SLOTS {
            assert!(disk.write(lba, &pattern));
        }
    }

    #[test]
    fn invalid_inputs_cannot_partially_format() {
        let mut disk = fresh();

        for end in 0..LIST_BYTES {
            assert!(disk.format_unit(&COMMAND, &LIST[..end]).is_err());
            assert!(disk.format_unit(&COMMAND[..end], &LIST).is_err());
            let mut bad = LIST;
            bad[end] ^= 0x40;
            assert!(disk.format_unit(&COMMAND, &bad).is_err());
        }

        for flags in [0xa2, 0xa1, 0, 0x80, 0xff] {
            let mut list = LIST;
            list[1] = flags;
            assert!(disk.format_unit(&COMMAND, &list).is_err());
        }

        assert_eq!(disk.map, [PRISTINE; SECTORS]);
        disk.map[SECTORS - 1] = u16::MAX;
        let before = disk.map;
        assert_eq!(disk.format_unit(&COMMAND, &LIST), Err(FormatError::Storage));
        assert_eq!(disk.map,                          before);
    }
}
