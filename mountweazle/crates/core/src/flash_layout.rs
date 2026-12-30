// SPDX-License-Identifier: MIT
//! V4.1 CCT7 page budget. Pure arithmetic only, never a flash driver.
//! The caller must establish board identity, layout provenance and exclusive
//! ownership before using a plan. Image length never selects store placement.
use crate::{arena::AT32F403A_SERIES, diagnostic_store::Bank, record::PAGE_BYTES};

           const KIB           : usize = 1024;
           const FLASH_BASE    : usize = 0x0800_0000;
           const DENSITY_KIB   : usize = 256;
           const BOOT_BYTES    : usize = 16 * KIB;
pub        const APP_BYTES     : usize = 128 * KIB;
pub        const APP_BASE      : usize = FLASH_BASE + BOOT_BYTES;
pub        const GUARD_BASE    : usize = APP_BASE + APP_BYTES;
pub        const STORE_BASE    : usize = GUARD_BASE + PAGE_BYTES;
pub        const FLASH_END     : usize = FLASH_BASE + DENSITY_KIB * KIB;
pub        const STORE_PAGES   : usize = (FLASH_END - STORE_BASE) / PAGE_BYTES;
           const COPIES        : usize = 2;
           const SETTINGS_PAGES: usize = COPIES;
           const BANK_PAGES    : usize = size_of::<Bank>() / PAGE_BYTES;
           const STAGING_PAGES : usize = COPIES * BANK_PAGES;
           const RECEIPT_PAGES : usize = COPIES;
pub        const JOURNAL_LIMIT : usize =
    STORE_PAGES - SETTINGS_PAGES - STAGING_PAGES - RECEIPT_PAGES;
pub(crate) const MIN_RING      : usize = 2;

const _: () = assert!(
    STORE_BASE.is_multiple_of(PAGE_BYTES)
        && FLASH_END.is_multiple_of(PAGE_BYTES)
        && size_of::<Bank>().is_multiple_of(PAGE_BYTES)
);

/// Experimental packing inside the approved envelope. No persistent format
/// or default ring sizes are selected. All unused pages remain inaccessible.
pub struct Plan {
    pub(crate) critical: usize,
    pub(crate) routine : usize,
}

#[derive(Clone, Copy)]
pub enum Region {
    Settings,
    Staging(usize),
    Critical,
    Routine,
    Receipt,
}

impl Plan {
    /// Reject mismatched silicon, erase geometry or ring budgets before deriving addresses.
    pub fn checked(
        series     : u8,
        density_kib: usize,
        page_bytes : usize,
        store_base : usize,
        critical   : usize,
        routine    : usize,
    ) -> Option<Self> {
        if      series      != AT32F403A_SERIES
            ||  density_kib != DENSITY_KIB
            ||  page_bytes  != PAGE_BYTES
            ||  store_base  != STORE_BASE
            || !rings_fit(critical, routine)
        {
            return None;
        }

        Some(Self { critical, routine })
    }

    /// Return the start of exactly one whole page within the selected region.
    pub fn page(&self, region: Region, index: usize) -> Option<usize> {
        let journal = SETTINGS_PAGES + STAGING_PAGES;

        let (offset, count) = match region {
            Region::Settings => (0, SETTINGS_PAGES),

            Region::Staging(bank) if bank < COPIES => {
                (SETTINGS_PAGES + bank * BANK_PAGES, BANK_PAGES)
            }

            Region::Staging(_) => return None,
            Region::Critical   => (journal, self.critical),
            Region::Routine    => (journal + self.critical, self.routine),
            Region::Receipt    => (STORE_PAGES - RECEIPT_PAGES, RECEIPT_PAGES),
        };

        // Both lengths were bounded at construction. Reject before arithmetic.
        (index < count).then(|| STORE_BASE + (offset + index) * PAGE_BYTES)
    }
}

pub(crate) fn rings_fit(critical: usize, routine: usize) -> bool {
    critical >= MIN_RING
        && routine >= MIN_RING
        && critical
            .checked_add(routine)
            .is_some_and(|total_pages| total_pages <= JOURNAL_LIMIT)
}
