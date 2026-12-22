// SPDX-License-Identifier: MIT
use mountweazle_core::flash_layout::{Plan, Region::*};
use std::collections::BTreeSet;

#[path = "support/receipt.rs"]
mod receipt;

#[test]
fn every_cct7_split_has_disjoint_whole_pages() {
    for critical in 0..=56 {
        for routine in 0..=56 {
            let result = Plan::checked(7, 256, 2048, 0x0802_4800, critical, routine);
            assert_eq!(
                result.is_some(),
                critical >= 2 && routine >= 2 && critical + routine <= 45
            );
            let     Some(plan) = result else { continue };
            let mut pages      = BTreeSet::new();
            // Exercise each region directly. Materializing a heterogeneous
            // array also copies inactive enum payloads in optimized builds.
            let mut check_region = |region, page_count| {
                for i in 0..page_count {
                    let addr = plan.page(region, i).unwrap();
                    assert!((0x0802_4800..=0x0803_f800).contains(&addr));
                    assert_eq!(addr % 2048, 0);
                    assert!(pages.insert(addr));
                }

                assert_eq!(plan.page(region, page_count), None);
                assert_eq!(plan.page(region, usize::MAX), None);
            };
            check_region(Settings,   2);
            check_region(Staging(0), 3);
            check_region(Staging(1), 3);
            check_region(Critical,   critical);
            check_region(Routine,    routine);
            check_region(Receipt,    2);
            assert_eq!(plan.page(Staging(2), 0),          None);
            assert_eq!(plan.page(Staging(usize::MAX), 0), None);
            assert_eq!(pages.len(),                       10 + critical + routine);
            assert_eq!(plan.page(Receipt, 0),             Some(0x0803_f000));
            assert_eq!(plan.page(Receipt, 1),             Some(0x0803_f800));

            if critical + routine == 45 {
                assert_eq!(pages.last(), Some(&0x0803_f800));
            }
        }
    }
}

#[test]
fn reject_unknown_geometry_previous_bases_and_overflow() {
    for (series, density, page, base) in [
        (0, 256, 2048, 0x0802_4800),
        (7,   0, 2048, 0x0802_4800),
        (7, 512, 2048, 0x0802_4800),
        (7, 256, 1024, 0x0802_4800),
        (7, 256, 2048, 0x0801_0800),
        (7, 256, 2048, 0x0801_4800),
        (7, 256, 2048, 0x0802_4000),
        (7, 256, 2048, 0x0802_4801),
    ] {
        assert!(Plan::checked(series, density, page, base, 2, 4).is_none());
    }

    for (critical_pages, routine_pages) in [(usize::MAX, 2), (2, usize::MAX)] {
        assert!(Plan::checked(7, 256, 2048, 0x0802_4800, critical_pages, routine_pages).is_none());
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
    const BASE  : usize  = 0x0800_0000;
    const KIB   : usize  = 1024;
    const LIMITS: Limits = [Some(2..=8), None];
    const CFG   : &[u8]  = b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=p\n[profile.p]\nhead_settle_ms=4\n";
    let     plan                      =
        Plan::checked(7, 256, PAGE_BYTES, 0x0802_4800, 2, 43).unwrap();
    let     slot                      =
        |region, index| (plan.page(region, index).unwrap() - BASE) / PAGE_BYTES;
    let mut flash         : Vec<Page> = vec![[0xff; PAGE_BYTES]; 256 * KIB / PAGE_BYTES];
    let     settings_slots            =
        |pages: &[Page]| [pages[slot(Settings, 0)], pages[slot(Settings, 1)]];
    let     banks                     = |pages: &[Page]| -> [Bank; 2] {
        core::array::from_fn(|byte| core::array::from_fn(|i| pages[slot(Staging(byte), i)]))
    };
    let mut workspace                 = Workspace::empty();
    let mut volume                    = Volume::new(b"active", CFG, &mut workspace).unwrap();
    let     candidate                 = settings::validate(CFG, &LIMITS).unwrap();

    for previous in [None, Some(1)] {
        let     pair   =  settings_slots(&flash);
        let mut image  =  [0; PAGE_BYTES];
        let     write  =  replacement(
                              [&pair[0], &pair[1]],
                              previous,
                              &candidate,
                              &LIMITS,
                              &mut image,
                          )
                          .unwrap();
        let     target = &mut flash[slot(Settings, write.index)];
        target.copy_from_slice(write.prepared());
        write.verify_before_marker(target).unwrap();
        target[PAGE_BYTES - MARKER_BYTES..].fill(0);
        write.verify_after_marker(target).unwrap();

        volume
            .write(8, &[if previous.is_none() { 0x34 } else { 0x56 }; 512])
            .unwrap();
        let     old             = banks(&flash);
        let mut bank            = [[0; PAGE_BYTES]; 3];
        let     (bank_index, _) =
            diagnostic_store::prepare(&volume, [&old[0], &old[1]], previous, &mut bank).unwrap();

        for (i, page) in bank.iter().enumerate() {
            flash[slot(Staging(bank_index), i)] = *page;
        }

        diagnostic_store::verify(&bank, &banks(&flash)[bank_index], false).unwrap();
        flash[slot(Staging(bank_index), bank.len() - 1)][PAGE_BYTES - MARKER_BYTES..].fill(0);
        diagnostic_store::verify(&bank, &banks(&flash)[bank_index], true).unwrap();
    }

    use mountweazle_core::status_submission::{Error, prepare_receipt};
    let request = receipt::REQUEST;
    let seeded  = receipt::provision::<PAGE_BYTES>(
                      [&flash[slot(Receipt, 0)], &flash[slot(Receipt, 1)]],
                      receipt::INITIAL,
                  );

    for (index, page) in seeded.into_iter().enumerate() {
        flash[slot(Receipt, index)] = page;
    }

    let mut scratch = [0; PAGE_BYTES];

    for id in [1, 2] {
        let submit = receipt::submit(1, id, 2, receipt::INITIAL);
        let dest   = prepare_receipt(
                         request,
                         &submit,
                         1,
                         2,
                         [&flash[slot(Receipt, 0)], &flash[slot(Receipt, 1)]],
                         &mut scratch,
                     )
                     .unwrap();
        assert_eq!(dest, id as usize - 1);
        scratch[PAGE_BYTES - MARKER_BYTES..].fill(0);
        flash[slot(Receipt, dest)] = scratch;
    }

    let first    = slot(Settings, 0);
    let snapshot = flash[first..].to_vec();
    let start    = 16 * KIB / PAGE_BYTES;
    flash[..start].fill([0x5a; PAGE_BYTES]);

    for raw in [128 * KIB, 65_524, 48 * KIB, 16_216] {
        let transfer = raw + 8;
        let end      = start + transfer.div_ceil(PAGE_BYTES);

        for page in start..end {
            flash[page].fill(0xff);
            assert_eq!(&flash[first..], snapshot);
        }

        flash[start..end].as_flattened_mut()[..transfer].fill(0x33);
        assert_eq!(&flash[first..], snapshot);
        assert!(
            flash[..start]
                .as_flattened()
                .iter()
                .all(|&byte| byte == 0x5a)
        );
        let submit = receipt::submit(2, 2, 2, receipt::INITIAL);
        assert_eq!(
            prepare_receipt(
                request,
                &submit,
                2,
                2,
                [&flash[slot(Receipt, 0)], &flash[slot(Receipt, 1)]],
                &mut scratch
            ),
            Err(Error::Replay)
        );
        let pair                    = settings_slots(&flash);
        let (generation, recovered) = settings::recover(&pair[0], &pair[1], &LIMITS)
                                          .unwrap()
                                          .unwrap();
        assert_eq!(generation, 2);
        assert_eq!(recovered,  candidate);
        let     old            = banks(&flash);
        let mut cold_workspace = Workspace::empty();
        let mut cold           = Volume::new(b"reboot", CFG, &mut cold_workspace).unwrap();
        assert_eq!(
            diagnostic_store::restore(&mut cold, [&old[0], &old[1]]),
            Ok(Some(2))
        );
        let mut sector = [0; 512];
        cold.read(8, &mut sector).unwrap();
        assert_eq!(sector, [0x56; 512]);
    }
}

#[test]
fn damaged_receipt_cannot_roll_back_the_accepted_id() {
    use mountweazle_core::{
        record::{self, MARKER_BYTES, Store},
        status_submission::{Error, prepare_receipt},
    };
    const SLOT_BYTES: usize = 64;
    let     request = receipt::REQUEST;
    let     submit  = receipt::submit(1, 2, 2, receipt::INITIAL);
    let mut pages   = [[0xff; SLOT_BYTES]; 2];

    for (i, page) in pages.iter_mut().enumerate() {
        let     id      = i as u32 + 1;
        let mut payload = receipt::submit(1, id, 2, receipt::INITIAL).to_vec();
        payload.extend((id - 1).to_le_bytes());
        record::prepare(page, Store::StatusReceipt, id, &payload).unwrap();
        page[SLOT_BYTES - MARKER_BYTES..].fill(0);
    }

    let check = |page: &[u8]| {
        for pair in [[&pages[0][..], page], [page, &pages[0][..]]] {
            let mut output = [0x55; SLOT_BYTES];
            assert_eq!(
                prepare_receipt(request, &submit, 1, 2, pair, &mut output),
                Err(Error::Unrecoverable)
            );
            assert_eq!(output, [0x55; SLOT_BYTES]);
        }
    };

    for cut in 0..SLOT_BYTES {
        let mut damaged = [0xff; SLOT_BYTES];
        damaged[..cut].copy_from_slice(&pages[1][..cut]);
        check(&damaged);
    }

    for bit in 0..SLOT_BYTES * 8 {
        let mut damaged = pages[1];
        damaged[bit / 8] ^= 1 << (bit % 8);
        check(&damaged);
    }

    let mut bad = submit.to_vec();
    bad.extend(1u32.to_le_bytes());
    bad[20] ^= 1;
    let mut damaged = [0; SLOT_BYTES];
    record::prepare(&mut damaged, Store::StatusReceipt, 2, &bad).unwrap();
    damaged[SLOT_BYTES - MARKER_BYTES..].fill(0);
    check(&damaged);
}

#[test]
fn recovery_cuts_leave_committed_settings_and_critical_fault_readable() {
    use mountweazle_core::{
        events::{Event, Kind, Queue, page_report},
        flash_layout::{JOURNAL_LIMIT, STORE_BASE, STORE_PAGES},
        persistence::journal_batch,
        record::{MARKER_BYTES, PAGE_BYTES},
        settings,
        status_submission::{History, history},
    };
    const BLANK: [u8; PAGE_BYTES] = [0xff; PAGE_BYTES];
    const CFG:&[u8]=b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=test\nprofile=p\n[profile.p]\nhead_settle_ms=12\n";
    let     limits    = [Some(8..=20), None];
    let     plan      =
        Plan::checked(7, 256, PAGE_BYTES, STORE_BASE, 2, JOURNAL_LIMIT - 2).unwrap();
    let     page      =
        |region, index| (plan.page(region, index).unwrap() - STORE_BASE) / PAGE_BYTES;
    let mut store     = vec![BLANK; STORE_PAGES];
    let     active    = page(Settings, 0);
    let     fault     = page(Critical, 0);
    let     marker    = PAGE_BYTES - MARKER_BYTES;
    let     candidate = settings::validate(CFG, &limits).unwrap();
    candidate.prepare(&mut store[active], 17).unwrap();
    store[active][marker..].fill(0);
    let mut queue = Queue::<2>::default();
    assert!(queue.push(Event {
        kind: Kind::UsbControllerFault,
        boot_id: 9,
        sequence: 1,
        uptime_us: 413
    }));
    let mut scratch        = BLANK;
    let     (write, count) =
        journal_batch(&[&BLANK, &BLANK], &queue, &mut scratch, &mut store[fault]).unwrap();
    assert_eq!((write.index, count), (0, 1));
    store[fault][marker..].fill(0);
    let report      = page_report(&store[fault], &mut [0; 512]).unwrap().to_vec();
    let first_page  = page(Receipt, 0);
    let second_page = page(Receipt, 1);
    let prior       = store[..first_page].to_vec();
    let pair        = receipt::provision::<PAGE_BYTES>([&BLANK, &BLANK], receipt::INITIAL);

    for (target, prepared) in [first_page, second_page].into_iter().zip(pair) {
        for cut in 0..PAGE_BYTES {
            store[target][..cut].copy_from_slice(&prepared[..cut]);
            assert_eq!(
                history([&store[first_page], &store[second_page]]),
                History::RecoveryRequired
            );
        }

        store[target] = prepared;
        assert_eq!(&store[..first_page], prior);
        let (generation, recovered) =
            settings::recover(&store[active], &store[page(Settings, 1)], &limits)
                .unwrap()
                .unwrap();
        assert_eq!(generation,                                         17);
        assert_eq!(recovered,                                          candidate);
        assert_eq!(page_report(&store[fault], &mut [0; 512]).unwrap(), report);
    }

    assert_eq!(
        history([&store[first_page], &store[second_page]]),
        History::Ready {
            context: receipt::INITIAL,
            last: 0,
            replace: 0
        }
    );
}
