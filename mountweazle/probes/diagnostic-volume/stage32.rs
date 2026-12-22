// SPDX-License-Identifier: MIT
//! Volatile 32-entry FAT12 staging for the synthetic diagnostic disk.
//! The immutable disk generator supplies aligned packets. No settings activation.
pub const SECTOR_BYTES     : usize = 512;
pub const PACKET_BYTES     : usize =  64;
pub const ROOT_ENTRIES     : usize =  32;
pub const STATIC_START     : usize =  43;
pub const PARTITION_SECTORS: usize =  52;
pub const PAGES            : usize =  27;
pub const ASSET_ATTRIBUTES : u8    = 0x01 | 0x02 | 0x04; // read-only, hidden, system
    const ROOT             : usize =  2;
    const ENTRY_BYTES      : usize = 32;
    const ATTRIBUTE        : usize = 11;
    const VOLUME           : u8    =  8;
    const LONG_NAME        : u8    = 15;
    const REPORTS          : usize = 17;
    const PACKETS          : usize = SECTOR_BYTES / PACKET_BYTES;
pub type  Packet                   = [u8; PACKET_BYTES];
    type  Page                     = [Packet; PACKETS];
    type  Bank                     = [Page; PAGES];

fn slot(sector: usize) -> Option<usize> {
    match sector {
        1..=3   => Some(sector - 1),
        9..=16  => Some(sector - 6),
        27..=42 => Some(sector - 16),
        _       => None,
    }
}

// Preserve the shared nibble at each edge of clusters 7–14 and 25–40.
fn fat_mask(offset: usize) -> u8 {
    match offset {
        10 | 37           => 0xf0,
        11..=21 | 38..=60 => 0xff,
        22 | 61           => 0x0f,
        _                 => 0,
    }
}

fn accepts(sector: usize, offset: usize, current: &Packet, incoming: &mut Packet) -> bool {
    if sector == 1 {
        return current
            .iter()
            .zip(incoming)
            .enumerate()
            .all(|(index, (old, new))| (old ^ *new) & !fat_mask(offset + index) == 0);
    }

    if matches!(sector, ROOT | 3 | REPORTS) {
        for (index, (old, new)) in current
            .chunks_exact(ENTRY_BYTES)
            .zip(incoming.chunks_exact_mut(ENTRY_BYTES))
            .enumerate()
        {
            let entry = offset / ENTRY_BYTES + index;

            if sector == REPORTS || (sector == ROOT && matches!(entry, 0..=3 | 7..=8)) {
                // Some hosts coalesce last-access dates with unrelated edits.
                if old[ATTRIBUTE] & 1 != 0 {
                    new[18..20].copy_from_slice(&old[18..20]);
                }

                if old                != new {
                    return false;
                }
            } else if (new[ATTRIBUTE] & VOLUME != 0 && new[ATTRIBUTE] != LONG_NAME)
                || (sector == ROOT && entry < 7 && new[0] == 0)
            {
                return false;
            }
        }

        return true;
    }

    slot(sector).is_some() || current == incoming
}

#[repr(C)]
pub struct Stage {
    active : Bank,
    pending: Bank,
    first  : u32,
    cursor : u32,
    end    : u32,
}

impl Stage {
    pub const fn empty() -> Self {
        Self {
            active : [[[0; PACKET_BYTES]; PACKETS]; PAGES],
            pending: [[[0; PACKET_BYTES]; PACKETS]; PAGES],
            first  : 0,
            cursor : 0,
            end    : 0,
        }
    }

    pub fn seed(&mut self, sector: usize, packet: usize, data: &Packet) {
        if let Some(page) = slot(sector) {
            self.active[page][packet] = *data;
        }
    }

    pub fn read(&self, sector: usize, packet: usize) -> Option<&Packet> {
        self.active[slot(sector)?].get(packet)
    }

    pub fn cancel(&mut self) {
        self.end = 0;
    }

    pub fn begin(&mut self, sector: usize, count: usize) -> bool {
        self.cancel();

        if sector >= PARTITION_SECTORS || count == 0 || count > PARTITION_SECTORS - sector {
            return false;
        }

        self.first  = (sector * SECTOR_BYTES) as u32;
        self.cursor = self.first;
        self.end    = ((sector + count) * SECTOR_BYTES) as u32;
        true
    }

    /// One foreground owner. USB reset cancels before another CBW is processed.
    /// Only the last consecutive packet publishes a validated WRITE(10).
    pub fn push(&mut self, position: u32, generated: &Packet, data: &mut Packet) -> bool {
        if position != self.cursor || position >= self.end {
            self.cancel();
            return false;
        }

        let sector  = position as usize / SECTOR_BYTES;
        let offset  = position as usize % SECTOR_BYTES;
        let packet  = offset / PACKET_BYTES;
        let current = self.read(sector, packet).unwrap_or(generated);

        if !accepts(sector, offset, current, data) {
            self.cancel();
            return false;
        }

        if let Some(page) = slot(sector) {
            self.pending[page][packet] = *data;
        }

        self.cursor += PACKET_BYTES as u32;

        if self.cursor == self.end {
            for number in self.first as usize / SECTOR_BYTES..self.end as usize / SECTOR_BYTES {
                if let Some(page) = slot(number) {
                    self.active[page] = self.pending[page];
                }
            }

            self.cancel();
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry() {
        let pages: Vec<_> = (0..PARTITION_SECTORS).filter_map(slot).collect();
        assert_eq!(pages,              (0..PAGES).collect::<Vec<_>>());
        assert_eq!(size_of::<Stage>(), 27660);

        for cluster in 0..=50 {
            let writable = matches!(cluster, 7..=14 | 25..=40);

            for bit in cluster * 12..(cluster + 1) * 12 {
                assert_eq!(fat_mask(bit / 8) & (1 << (bit % 8)) != 0, writable);
            }
        }
    }

    #[test]
    fn interrupted_or_invalid_transfer_never_publishes() {
        let mut stage = Stage::empty();
        assert!(!stage.begin(1, usize::MAX));
        assert!(!stage.begin(52, 1));
        assert!(!stage.begin(0, 0));

        for cut in 0..16 {
            assert!(stage.begin(41, 2));

            for packet in 0..cut {
                assert!(stage.push(41 * 512 + packet * 64, &[0; 64], &mut [9; 64]));
            }

            stage.cancel();
            assert!(!stage.push(41 * 512 + cut * 64, &[0; 64], &mut [9; 64]));
            assert_eq!(stage.read(41, 0), Some(&[0; 64]));
        }

        assert!(stage.begin(42, 2));

        for packet in 0..8 {
            assert!(stage.push(42 * 512 + packet * 64, &[0; 64], &mut [1; 64]));
        }

        assert!(!stage.push(43 * 512, &[0; 64], &mut [1; 64]));
        assert_eq!(stage.read(42, 0), Some(&[0; 64]));
        assert!(stage.begin(42, 1));
        assert!(!stage.push(42 * 512 + 64, &[0; 64], &mut [1; 64]));
        assert!(!stage.push(42 * 512, &[0; 64], &mut [1; 64]));
    }

    #[test]
    fn protected_assets_and_second_root() {
        let mut stage = Stage::empty();
        assert_eq!(ASSET_ATTRIBUTES, 7);
        assert_eq!(ROOT_ENTRIES,     32);
        assert_eq!(STATIC_START,     43);

        for entry in [7, 8] {
            let mut original = [0; 64];
            original[0] = b'A'; // The adjacent BENCH entry precedes the icon.
            let start = (entry % 2) * 32;
            original[start + ATTRIBUTE] = ASSET_ATTRIBUTES;

            for field in 0..32 {
                let mut changed = original;
                changed[start + field] ^= 1;
                assert_eq!(
                    accepts(ROOT, entry / 2 * 64, &original, &mut changed),
                    matches!(field, 18 | 19)
                );
            }
        }

        stage.seed(3, 0, &[0; 64]);
        assert!(stage.begin(3, 1));

        for packet in 0..8 {
            assert!(stage.push(3 * 512 + 64 * packet, &[0; 64], &mut [1; 64]));
        }

        assert_eq!(stage.read(3, 7), Some(&[1; 64]));
        assert!(!accepts(3, 0, &[0; 64], &mut [8; 64]));
    }
}
