// SPDX-License-Identifier: MIT
use mountweazle_core::{
    events::{Event, Kind, Queue},
    persistence::*,
    record::{self, Store},
    settings::{self, Limits},
};
const LIMIT: Limits = [Some(2..=8), None];
const CFG:&[u8]=b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=p\n[profile.p]\nhead_settle_ms=4\n";

#[test]
fn stale_duplicate_and_torn_settings_updates() {
    let     candidate = settings::validate(CFG, &LIMIT).unwrap();
    let     erased    = [0xff; 160];
    let mut first     = erased;
    let mut scratch   = erased;
    let     initial   =
        replacement([&erased, &erased], None, &candidate, &LIMIT, &mut scratch).unwrap();
    assert_eq!((initial.index, initial.generation), (0, 1));
    first.copy_from_slice(initial.prepared());
    initial.verify_before_marker(&first).unwrap();
    first[158..].fill(0);
    initial.verify_after_marker(&first).unwrap();
    assert!(matches!(
        replacement([&first, &erased], None, &candidate, &LIMIT, &mut scratch),
        Err(Error::Stale)
    ));
    let next = replacement([&first, &erased], Some(1), &candidate, &LIMIT, &mut scratch).unwrap();
    assert_eq!((next.index, next.generation), (1, 2));
    let mut new = erased;
    new.copy_from_slice(next.prepared());
    new[158..].fill(0);

    for cut in 0..=160 {
        let mut torn = erased;
        torn[..cut].copy_from_slice(&new[..cut]);
        assert_eq!(next.verify_after_marker(&torn).is_ok(), cut == 160);
        assert_eq!(
            settings::recover(&first, &torn, &LIMIT).unwrap().unwrap().0,
            if cut == 160 { 2 } else { 1 }
        );
    }

    new[0] ^= 1;
    assert!(next.verify_before_marker(&new).is_err());
    assert!(matches!(
        replacement([&new, &erased], None, &candidate, &LIMIT, &mut scratch),
        Err(Error::Damaged)
    ));
}

#[test]
fn balanced_wrap_and_power_cut_keep_last_committed_batch() {
    let mut pages  = [[0xff; 64]; 4];
    let mut writes = [0; 4];
    let mut queue  = Queue::<3>::default();
    let mut body   = [0; 64];
    let mut image  = [0; 64];

    for seq in 1..=64 {
        assert!(queue.push(Event {
            boot_id: 1,
            sequence: seq,
            uptime_us: 100,
            kind: Kind::BotReset
        }));
        let (plan, count) = journal_batch(
                                &pages.each_ref().map(|page| page.as_slice()),
                                &queue,
                                &mut body,
                                &mut image,
                            )
                            .unwrap();
        assert_eq!((plan.generation, count), (seq, 1));
        let mut new = [0; 64];
        new.copy_from_slice(plan.prepared());
        new[62..].fill(0);

        for cut in 0..=64 {
            let mut torn = [0xff; 64];
            torn[..cut].copy_from_slice(&new[..cut]);
            let mut snapshot = pages;
            snapshot[plan.index] = torn;
            let newest = snapshot
                             .iter()
                             .filter_map(|slot| record::inspect(slot, Store::Events).unwrap())
                             .map(|record| record.generation)
                             .max();

            let expected = if cut == 64 {
                Some(seq)
            } else {
                seq.checked_sub(1).filter(|generation| *generation > 0)
            };

            assert_eq!(newest, expected);
        }

        pages[plan.index] = new;
        plan.verify_after_marker(&new).unwrap();
        writes[plan.index] += 1;
        queue.pop().unwrap();
    }

    assert_eq!(writes, [16; 4]);
}

fn event_page(generation: u32) -> [u8; 64] {
    let mut image = [0xff; 64];
    record::prepare(&mut image, Store::Events, generation, &[0; 18]).unwrap();
    image[62..].fill(0);
    image
}

#[test]
fn journal_limit_is_independent_of_the_oldest_slot() {
    fn scan(pages: &[[u8; 64]]) -> Result<(usize, u32), Error> {
        destination(pages.iter().map(|page| page.as_slice()), 64)
    }

    // The detached ARM entry returns a single refusal code. Check the
    // precise planner reason at every rotation of both fixture rings.
    for count in [4usize, 41] {
        let     oldest         = u32::MAX - count as u32;
        let mut pages : Vec<_> = (oldest..u32::MAX).map(event_page).collect();

        for slot in 0..count {
            assert_eq!(scan(&pages), Ok((slot, u32::MAX)));

            // A complete epoch older has the right slot but an impossible age.
            pages[slot] = event_page(oldest - count as u32);
            assert_eq!(scan(&pages), Err(Error::Damaged));
            pages[slot] = pages[(slot + 1) % count];
            assert_eq!(scan(&pages), Err(Error::Damaged));

            // An erased oldest page is reusable. A committed MAX is terminal
            // even when the oldest remaining record subsequently disappears.
            pages[slot] = [0xff; 64];
            assert_eq!(scan(&pages), Ok((slot, u32::MAX)));
            pages[slot] = event_page(u32::MAX);
            assert_eq!(scan(&pages), Err(Error::FullGeneration));
            let next = (slot + 1) % count;
            pages[next] = [0xff; 64];
            assert_eq!(scan(&pages), Err(Error::FullGeneration));

            pages[next] = event_page(oldest + 1);
            pages[slot] = event_page(oldest);
            pages.rotate_right(1);
        }
    }
}

#[test]
fn ring_rejects_duplicate_epochs_and_exhaustion_before_any_write() {
    let mut queue = Queue::<2>::default();
    assert!(queue.push(Event {
        boot_id: 1,
        sequence: 1,
        uptime_us: 1,
        kind: Kind::UsbControllerFault
    }));
    let mut scratch = [0x55; 64];
    let mut payload = [0; 64];
    let     older   = event_page(2);
    let     newer   = event_page(3);

    for layout in [[&older[..], &newer, &older], [&newer, &older, &older]] {
        assert!(matches!(
            journal_batch(&layout, &queue, &mut payload, &mut scratch),
            Err(Error::Damaged)
        ));
    }

    assert!(matches!(
        journal_batch(
            &[&event_page(u32::MAX), &[0xff; 64]],
            &queue,
            &mut payload,
            &mut scratch
        ),
        Err(Error::FullGeneration)
    ));
    assert_eq!(scratch, [0x55; 64]);
    assert!(queue.peek(0).is_some());
}

#[test]
fn uncertain_completion_retains_prefix_and_concurrent_arrivals() {
    let mut writer  = JournalWriter::<4, 64>::default();
    let mut pages   = [[0xff; 64]; 2];
    let mut scratch = [0; 64];
    let     event   = |sequence, kind| Event {
        boot_id: 1,
        sequence,
        uptime_us: 100,
        kind,
    };

    for sequence in 1..=2 {
        assert!(writer.enqueue(event(sequence, Kind::BotReset)));
    }

    writer
        .begin(&pages.each_ref().map(|page| page.as_slice()), &mut scratch)
        .unwrap();
    let mut first = [0; 64];
    first.copy_from_slice(writer.pending().unwrap().prepared());
    assert!(writer.enqueue(event(3, Kind::UsbConfigured)));
    assert!(writer.enqueue(event(4, Kind::UsbControllerFault)));
    assert!(!writer.enqueue(event(5, Kind::UsbControllerFault)));
    assert_eq!(writer.dropped(),                1);
    assert_eq!(writer.begin(&[], &mut scratch), Err(Error::Busy));
    assert_eq!(writer.acknowledge(0, &first),   Err(Error::Readback));
    let mut committed = first;
    committed[62..].fill(0);

    for bit in 0..512 {
        let mut corrupt = committed;
        corrupt[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(writer.acknowledge(0, &corrupt), Err(Error::Readback));
    }

    assert_eq!(writer.acknowledge(1, &committed),    Err(Error::Stale));
    assert_eq!(writer.pending().unwrap().prepared(), first);
    pages[0] = committed;
    assert_eq!(writer.acknowledge(0, &pages[0]), Ok(2));
    assert_eq!(writer.acknowledge(0, &pages[0]), Err(Error::Stale));
    writer
        .begin(&pages.each_ref().map(|page| page.as_slice()), &mut scratch)
        .unwrap();
    assert_eq!(writer.acknowledge(0, &pages[0]), Err(Error::Stale));
    assert_eq!(writer.acknowledge(1, &pages[0]), Err(Error::Readback));
    let next = writer.pending().unwrap();
    assert_eq!((next.index, next.generation), (1, 2));
    pages[1].copy_from_slice(next.prepared());
    pages[1][62..].fill(0);
    let records = record::inspect(&pages[1], Store::Events)
        .unwrap()
        .unwrap()
        .payload;
    assert_eq!(&records[6..10],                   &3u32.to_le_bytes());
    assert_eq!(&records[24..28],                  &4u32.to_le_bytes());
    assert_eq!( writer.acknowledge(1, &pages[1]),  Ok(2));
    assert_eq!(
        writer.begin(&pages.each_ref().map(|page| page.as_slice()), &mut scratch),
        Err(Error::Empty)
    );
}

#[test]
fn page_batch_capacity_and_fault_history_under_routine_rotation() {
    let mut routine = [[0xff; 2048]; 4];
    let mut faults  = [[0xff; 2048]; 2];
    let mut payload = [0; 2048];
    let mut image   = [0; 2048];

    for (batch, kind) in core::iter::once((0, Kind::UsbControllerFault))
        .chain((1..=32).map(|batch| (batch, Kind::BotReset)))
    {
        let mut queue    = Queue::<8>::default();
        let mut admitted = 0;

        for i in 0..8 {
            if queue.push(Event {
                kind,
                boot_id  : 1,
                sequence : batch * 8 + i,
                uptime_us: 1,
            }) {
                admitted += 1;
            }
        }

        let pages: &mut [[u8; 2048]] = if batch == 0 {
            &mut faults
        } else {
            &mut routine
        };

        let views        : Vec<&[u8]> = pages.iter().map(|page| page.as_slice()).collect();
        let (plan, count)             =
            journal_batch(&views, &queue, &mut payload, &mut image).unwrap();
        assert_eq!(admitted, if batch == 0 { 8 } else { 7 });
        assert_eq!(admitted, count);
        let slot = &mut pages[plan.index];
        slot.copy_from_slice(plan.prepared());
        slot[2046..].fill(0);
        plan.verify_after_marker(slot).unwrap();
    }

    let fault = record::inspect(&faults[0], Store::Events).unwrap().unwrap();
    assert_eq!((fault.generation, fault.payload.len()), (1, 8 * 18));
    assert!(faults[1].iter().all(|&byte| byte == 0xff));

    for (i, page) in routine.iter().enumerate() {
        let entry = record::inspect(page, Store::Events).unwrap().unwrap();
        assert_eq!(
            (entry.generation, entry.payload.len()),
            (29 + i as u32, 7 * 18)
        );
    }
}

#[test]
fn wrong_replacement_size_never_touches_scratch() {
    let     candidate = settings::validate(CFG, &LIMIT).unwrap();
    let     erased    = [0xff; 160];
    let mut short     = [0x55; 159];
    assert!(matches!(
        replacement([&erased, &erased], None, &candidate, &LIMIT, &mut short),
        Err(Error::Size)
    ));
    assert_eq!(short, [0x55; 159]);
}

/// One flash owner serializes the two commits. After a cold restart,
/// neither generation is evidence that the other commit completed.
#[test]
fn settings_activation_and_journal_rotation_survive_either_commit_order() {
    use record::{MARKER_BYTES, PAGE_BYTES};
    type  Page          = [u8; PAGE_BYTES];
    const MARKER: usize = PAGE_BYTES - MARKER_BYTES;

    fn seal(plan: &Write<'_>) -> Page {
        let mut page: Page = plan.prepared().try_into().unwrap();
        plan.verify_before_marker(&page).unwrap();
        page[MARKER..].fill(0);
        plan.verify_after_marker(&page).unwrap();
        page
    }

    let     original = settings::validate(CFG, &LIMIT).unwrap();
    let mut updated  = CFG.to_vec();
    let     index    = updated.iter().rposition(|byte| *byte == b'4').unwrap();
    updated[index] = b'7';
    let     changed        = settings::validate(&updated, &LIMIT).unwrap();
    let mut settings_pages = [[0xff; PAGE_BYTES]; 2];
    let mut journal_pages  = settings_pages;
    let mut scratch        = [0; PAGE_BYTES];
    let mut payload        = [0; PAGE_BYTES];
    let mut queue          = Queue::<3>::default();

    // Fill both pairs before reusing a previously committed page.
    for generation in 1..=3 {
        let candidate    = if generation == 3 { &changed } else { &original };
        let config       = replacement(
                               settings_pages.each_ref().map(Page::as_slice),
                               (generation > 1).then_some(generation - 1),
                               candidate,
                               &LIMIT,
                               &mut scratch,
                           )
                           .unwrap();
        let config_index = config.index;
        let new_config   = seal(&config);
        assert!(queue.push(Event {
            boot_id: 7,
            sequence: generation,
            uptime_us: 50,
            kind: Kind::SettingsValidated,
        }));
        let (batch, count) = journal_batch(
                                 &journal_pages.each_ref().map(Page::as_slice),
                                 &queue,
                                 &mut payload,
                                 &mut scratch,
                             )
                             .unwrap();
        assert_eq!((count, batch.generation), (1, generation));
        let new_batch = seal(&batch);
        queue.pop().unwrap();

        if generation < 3 {
            settings_pages[config_index] = new_config;
            journal_pages[batch.index]   = new_batch;
            continue;
        }

        // Prefix erasure is a simulation. Also split the marker itself
        // to exercise rejection of either incomplete halfword.
        for journal_first in [false, true] {
            for step in 0..=2 * PAGE_BYTES {
                let mut config_pair  = settings_pages;
                let mut journal_pair = journal_pages;

                let (target, image) = if journal_first {
                    journal_pair[batch.index] = new_batch;
                    (&mut config_pair[config_index], &new_config)
                } else {
                    config_pair[config_index] = new_config;
                    (&mut journal_pair[batch.index], &new_batch)
                };

                let erased     = step.min(PAGE_BYTES);
                let programmed = step.saturating_sub(PAGE_BYTES);
                target[..erased].fill(0xff);
                target[..programmed].copy_from_slice(&image[..programmed]);

                let complete  = programmed == PAGE_BYTES;
                let recovered = settings::recover(&config_pair[0], &config_pair[1], &LIMIT)
                                    .unwrap()
                                    .unwrap();

                if !journal_first || complete {
                    assert_eq!((recovered.0, &recovered.1), (3, &changed));
                } else {
                    assert_eq!((recovered.0, &recovered.1), (2, &original));
                }

                let newest = journal_pair
                                 .iter()
                                 .filter_map(|page| record::inspect(page, Store::Events).unwrap())
                                 .map(|record| record.generation)
                                 .max();
                assert_eq!(newest, Some(if journal_first || complete { 3 } else { 2 }));
            }
        }
    }
}

#[test]
fn publish_only_verified_current_settings_and_restore_as_a_new_generation() {
    use mountweazle_core::{
        snapshot,
        split_usb::{Attachment, SPLIT_PMA_BYTES},
    };
    const PAGE  : usize      = record::PAGE_BYTES;
    const MARKER: usize      = PAGE - record::MARKER_BYTES;
    const UID   : [u32; 3]   = [1, 2, 3];
    const ERASED: [u8; PAGE] = [0xff; PAGE];
    let     original = settings::validate(CFG, &LIMIT).unwrap();
    let mut first    = ERASED;
    original.prepare(&mut first, 1).unwrap();
    first[MARKER..].fill(0);
    let mut backup = [0; PAGE];
    let     bytes  = snapshot::export([&first, &ERASED], UID, &LIMIT, &mut backup).unwrap();
    let     reread = bytes.to_vec();
    snapshot::verify_readback(bytes, &reread, &LIMIT).unwrap();

    let     edited    = [CFG, b"[diagnostics]\nenabled=false\n"].concat();
    let     candidate = settings::validate(&edited, &LIMIT).unwrap();
    let mut scratch   = ERASED;
    let mut save      =
        replacement([&first, &ERASED], Some(1), &candidate, &LIMIT, &mut scratch).unwrap();
    let mut second    = ERASED;
    second.copy_from_slice(save.prepared());
    save.verify_before_marker(&second).unwrap();
    assert_eq!(
        save.verified_settings([&first, &second], &LIMIT),
        Err(Error::Readback)
    );
    second[MARKER..].fill(0);
    let pair   = [first.as_slice(), second.as_slice()];
    let active = save.verified_settings(pair, &LIMIT).unwrap();
    let attach = |set: &settings::Candidate<'_>| {
        Attachment::plan(set, [None; 2], [1; 16], [2; 16], false, SPLIT_PMA_BYTES).unwrap()
    };
    let frozen = attach(&active);
    assert!(frozen.layout().is_none());
    assert!(matches!(
        save.verified_settings(pair, &[None, None]),
        Err(Error::Recovery(_))
    ));
    save.index = 2;
    assert_eq!(save.verified_settings(pair, &LIMIT), Err(Error::Readback));
    save.index      = 1;
    save.generation = 3;
    assert_eq!(save.verified_settings(pair, &LIMIT), Err(Error::Readback));
    save.generation = 2;

    let     imported      = snapshot::import_same_controller(&reread, UID, &LIMIT).unwrap();
    let mut restore_image = ERASED;
    let     restore       = replacement(
                                pair,
                                Some(2),
                                &imported.candidate,
                                &LIMIT,
                                &mut restore_image,
                            )
                            .unwrap();
    assert_eq!((restore.index, restore.generation), (0, 3));
    first.copy_from_slice(restore.prepared());
    restore.verify_before_marker(&first).unwrap();
    first[MARKER..].fill(0);
    let pair = [first.as_slice(), second.as_slice()];
    assert_eq!(save.verified_settings(pair, &LIMIT), Err(Error::Stale));
    let restored = restore.verified_settings(pair, &LIMIT).unwrap();
    assert_eq!(restored, original);
    assert!(attach(&restored).layout().is_some());
    assert!(frozen.layout().is_none());
}

#[test]
fn published_settings_are_independent_of_flash_and_reject_stale_replacements() {
    use record::{MARKER_BYTES, PAGE_BYTES};

    fn pair(pages: &[[u8; PAGE_BYTES]; 2]) -> [&[u8]; 2] {
        pages.each_ref().map(|page| page.as_slice())
    }

    let mut slots     = [[0xff; PAGE_BYTES]; 2];
    let mut image     = [0; PAGE_BYTES];
    let mut ram       = [0xa5; PAGE_BYTES];
    let     candidate = settings::validate(CFG, &LIMIT).unwrap();
    let     plan      = replacement(pair(&slots), None, &candidate, &LIMIT, &mut image).unwrap();
    slots[0].copy_from_slice(plan.prepared());
    assert_eq!(
        plan.freeze_settings(pair(&slots), &LIMIT, &mut ram),
        Err(Error::Readback)
    );
    slots[0][PAGE_BYTES - MARKER_BYTES..].fill(0);
    assert_eq!(
        plan.freeze_settings(pair(&slots), &LIMIT, &mut ram[..CFG.len() - 1]),
        Err(Error::Size)
    );
    assert_eq!(ram, [0xa5; PAGE_BYTES]);
    let (generation, frozen) = plan
                                   .freeze_settings(pair(&slots), &LIMIT, &mut ram)
                                   .unwrap();
    let saved                = slots[0];
    slots[0].fill(0);
    assert_eq!(generation,                                 1);
    assert_eq!(frozen,                                     candidate);
    assert_eq!(frozen.drives()[0].unwrap().head_settle_ms, 4);
    assert!(ram[CFG.len()..].iter().all(|&byte| byte == 0xa5));
    slots[0] = saved;
    candidate.prepare(&mut slots[1], 2).unwrap();
    slots[1][PAGE_BYTES - MARKER_BYTES..].fill(0);
    let before = ram;
    assert_eq!(
        plan.freeze_settings(pair(&slots), &LIMIT, &mut ram),
        Err(Error::Stale)
    );
    assert_eq!(before, ram);
}
