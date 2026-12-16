// SPDX-License-Identifier: MIT
use mountweazle_core::flash_layout::{Plan, Region::*};
use std::collections::BTreeSet;

#[test]
fn every_cct7_split_has_disjoint_whole_pages() {
    for critical in 0..=56 {
        for routine in 0..=56 {
            let result = Plan::checked(7, 256, 2048, 0x0802_4800, critical, routine);
            assert_eq!(
                result.is_some(),
                critical >= 2 && routine >= 2 && critical + routine <= 47
            );
            let Some(plan) = result else { continue };
            let mut pages = BTreeSet::new();
            for (region, n) in [
                (Settings, 2),
                (Staging(0), 3),
                (Staging(1), 3),
                (Critical, critical),
                (Routine, routine),
            ] {
                for i in 0..n {
                    let addr = plan.page(region, i).unwrap();
                    assert!((0x0802_4800..=0x0803_f800).contains(&addr));
                    assert_eq!(addr % 2048, 0);
                    assert!(pages.insert(addr));
                }
                assert_eq!(plan.page(region, n), None);
                assert_eq!(plan.page(region, usize::MAX), None);
            }
            assert_eq!(plan.page(Staging(2), 0), None);
            assert_eq!(plan.page(Staging(usize::MAX), 0), None);
            assert_eq!(pages.len(), 8 + critical + routine);
            if critical + routine == 47 {
                assert_eq!(pages.last(), Some(&0x0803_f800));
            }
        }
    }
}

#[test]
fn reject_unknown_geometry_previous_bases_and_overflow() {
    for (series, density, page, base) in [
        (0, 256, 2048, 0x0802_4800),
        (7, 0, 2048, 0x0802_4800),
        (7, 512, 2048, 0x0802_4800),
        (7, 256, 1024, 0x0802_4800),
        (7, 256, 2048, 0x0801_0800),
        (7, 256, 2048, 0x0801_4800),
        (7, 256, 2048, 0x0802_4000),
        (7, 256, 2048, 0x0802_4801),
    ] {
        assert!(Plan::checked(series, density, page, base, 2, 4).is_none());
    }
    for (c, r) in [(usize::MAX, 2), (2, usize::MAX)] {
        assert!(Plan::checked(7, 256, 2048, 0x0802_4800, c, r).is_none());
    }
}

#[test]
fn shorter_rollback_after_maximum_update_preserves_committed_stores() {
    use mountweazle_core::{
        diagnostic_fat::{Volume, Workspace},
        diagnostic_store::{self, Bank, Page},
        persistence::replacement,
        record::{MARKER_BYTES, PAGE_BYTES},
        settings::{self, Limits},
    };
    // Independent CCT7 flash fixture. Only RAM pages are changed.
    const BASE: usize = 0x0800_0000;
    const KIB: usize = 1024;
    const LIMITS: Limits = [Some(2..=8), None];
    const CFG: &[u8] = b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=p\n[profile.p]\nhead_settle_ms=4\n";
    let plan = Plan::checked(7, 256, PAGE_BYTES, 0x0802_4800, 2, 45).unwrap();
    let slot = |region, index| (plan.page(region, index).unwrap() - BASE) / PAGE_BYTES;
    let mut flash: Vec<Page> = vec![[0xff; PAGE_BYTES]; 256 * KIB / PAGE_BYTES];
    let settings_slots = |pages: &[Page]| [pages[slot(Settings, 0)], pages[slot(Settings, 1)]];
    let banks = |pages: &[Page]| -> [Bank; 2] {
        core::array::from_fn(|b| core::array::from_fn(|i| pages[slot(Staging(b), i)]))
    };
    let mut workspace = Workspace::empty();
    let mut volume = Volume::new(b"active", CFG, &mut workspace).unwrap();
    let candidate = settings::validate(CFG, &LIMITS).unwrap();
    for previous in [None, Some(1)] {
        let pair = settings_slots(&flash);
        let mut image = [0; PAGE_BYTES];
        let write = replacement(
            [&pair[0], &pair[1]],
            previous,
            &candidate,
            &LIMITS,
            &mut image,
        )
        .unwrap();
        let target = &mut flash[slot(Settings, write.index)];
        target.copy_from_slice(write.prepared());
        write.verify_before_marker(target).unwrap();
        target[PAGE_BYTES - MARKER_BYTES..].fill(0);
        write.verify_after_marker(target).unwrap();

        volume
            .write(8, &[if previous.is_none() { 0x34 } else { 0x56 }; 512])
            .unwrap();
        let old = banks(&flash);
        let mut bank = [[0; PAGE_BYTES]; 3];
        let (b, _) =
            diagnostic_store::prepare(&volume, [&old[0], &old[1]], previous, &mut bank).unwrap();
        for (i, page) in bank.iter().enumerate() {
            flash[slot(Staging(b), i)] = *page;
        }
        diagnostic_store::verify(&bank, &banks(&flash)[b], false).unwrap();
        flash[slot(Staging(b), bank.len() - 1)][PAGE_BYTES - MARKER_BYTES..].fill(0);
        diagnostic_store::verify(&bank, &banks(&flash)[b], true).unwrap();
    }
    let first = slot(Settings, 0);
    let snapshot = flash[first..].to_vec();
    let start = 16 * KIB / PAGE_BYTES;
    flash[..start].fill([0x5a; PAGE_BYTES]);
    for raw in [128 * KIB, 65_524, 48 * KIB, 16_216] {
        let transfer = raw + 8;
        let end = start + transfer.div_ceil(PAGE_BYTES);
        for page in start..end {
            flash[page].fill(0xff);
            assert_eq!(&flash[first..], snapshot);
        }
        flash[start..end].as_flattened_mut()[..transfer].fill(0x33);
        assert_eq!(&flash[first..], snapshot);
        assert!(flash[..start].as_flattened().iter().all(|&b| b == 0x5a));
        let pair = settings_slots(&flash);
        let (generation, recovered) = settings::recover(&pair[0], &pair[1], &LIMITS)
            .unwrap()
            .unwrap();
        assert_eq!(generation, 2);
        assert_eq!(recovered, candidate);
        let old = banks(&flash);
        let mut cold_workspace = Workspace::empty();
        let mut cold = Volume::new(b"reboot", CFG, &mut cold_workspace).unwrap();
        assert_eq!(
            diagnostic_store::restore(&mut cold, [&old[0], &old[1]]),
            Ok(Some(2))
        );
        let mut sector = [0; 512];
        cold.read(8, &mut sector).unwrap();
        assert_eq!(sector, [0x56; 512]);
    }
}
