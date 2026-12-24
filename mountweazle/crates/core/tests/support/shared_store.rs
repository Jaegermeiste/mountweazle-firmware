// SPDX-License-Identifier: MIT
//! One host NOR device for settings and both journal rings. Every command
//! uses the checked V4.1 page map. No USB, hardware or wall clock is involved.
use super::{FILTER, Ledger, Nor, event};
use mountweazle_core::{
    events::{EVENT_BYTES, Kind},
    flash_layout::{JOURNAL_LIMIT, Plan, Region, STORE_BASE, STORE_PAGES},
    flash_service::{Completion, Fault, Flash, Operation, State},
    journal_pools::{JournalFlash, JournalPools, Pool},
    persistence::{Commit, Controller, Progress, replacement},
    record::{self, MARKER_BYTES, PAGE_BYTES, Store},
    settings::{self, Limits},
    snapshot,
};
use std::num::NonZeroU32;

const LIMITS: Limits = [Some(2..=8), None];
const ORIGINAL: &[u8] = b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=p\n[profile.p]\nhead_settle_ms=4\n";
const MARKER: usize    = PAGE_BYTES - MARKER_BYTES;
const UID   : [u32; 3] = [1, 2, 3];

struct Device {
    nor     : Nor,
    layout  : Plan,
    critical: usize,
}

impl Device {
    fn new(critical: usize, routine: usize) -> Self {
        assert_eq!(critical + routine, JOURNAL_LIMIT);
        let mut device = Self {
            nor: Nor {
                pages: vec![[0xff; PAGE_BYTES]; STORE_PAGES],
                ..Nor::default()
            },
            layout: Plan::checked(7, 256, PAGE_BYTES, STORE_BASE, critical, routine).unwrap(),
            critical,
        };

        // Canary pages stand in for both staging banks and both receipts.
        for (region, count) in [
            (Region::Staging(0), 3),
            (Region::Staging(1), 3),
            (Region::Receipt,    2),
        ] {
            for offset in 0..count {
                let index = device.index(region, offset);
                device.nor.pages[index].fill(index as u8);
            }
        }

        device
    }

    fn index(&self, region: Region, offset: usize) -> usize {
        (self.layout.page(region, offset).unwrap() - STORE_BASE) / PAGE_BYTES
    }

    fn journal(&self, offset: usize) -> usize {
        if offset < self.critical {
            self.index(Region::Critical, offset)
        } else {
            self.index(Region::Routine, offset - self.critical)
        }
    }

    fn slots(&self) -> [&[u8]; 2] {
        [0, 1].map(|i| self.nor.page(self.index(Region::Settings, i)))
    }
}

impl Flash for Device {
    fn page(&self, index: usize) -> &[u8] {
        self.nor.page(self.journal(index))
    }

    fn start(&mut self, index: usize, op: Operation, data: &[u8]) -> Result<(), Fault> {
        self.nor.start(self.journal(index), op, data)
    }

    fn completion(&mut self) -> Completion {
        self.nor.completion()
    }
}

impl JournalFlash for Device {
    fn page_count(&self) -> usize {
        JOURNAL_LIMIT
    }
}

// Reconstruct only from the independent slots, including when the marker
// reached NOR but its callback never arrived. Check every byte prefix.
fn check_cuts(device: &Device, next: u32, previous: &[u8], expected: &[u8]) {
    let     (index, op, prepared) = device.nor.pending.as_ref().unwrap();
    let     other                 = device.nor.pages[1 - *index];
    let mut torn                  = device.nor.pages[*index];

    let (start, end) = match op {
        Operation::Erase         => (0, PAGE_BYTES),
        Operation::ProgramBody   => (0, MARKER),
        Operation::ProgramMarker => (MARKER, PAGE_BYTES),
    };

    let original = settings::validate(previous, &LIMITS).unwrap();
    let changed  = settings::validate(expected, &LIMITS).unwrap();

    for cut in start..=end {
        let pair = if *index == 0 {
            [&torn, &other]
        } else {
            [&other, &torn]
        };

        let (generation, set) = settings::recover(pair[0], pair[1], &LIMITS)
                                    .unwrap()
                                    .unwrap();

        if *op == Operation::ProgramMarker && cut == end {
            assert_eq!((generation, &set), (next, &changed));
        } else {
            assert_eq!((generation, &set), (next - 1, &original));
        }

        if cut < end {
            match op {
                Operation::Erase         => torn[cut] = 0xff,
                Operation::ProgramBody   => torn[cut] &= prepared[cut],
                Operation::ProgramMarker => torn[cut] = 0,
            }
        }
    }
}

fn run<const CRITICAL_PAGES: usize, const ROUTINE_PAGES: usize, const QUEUE_DEPTH: usize>(
    delay: u64,
    cuts : bool,
) -> [u32; 2] {
    let mut pools         =
        JournalPools::<CRITICAL_PAGES, ROUTINE_PAGES, QUEUE_DEPTH, PAGE_BYTES>::new(
        NonZeroU32::new(8).unwrap(),
        0,
    )
    .unwrap();
    let mut device        = Device::new(CRITICAL_PAGES, ROUTINE_PAGES);
    let mut ticket_source = Controller::default();
    let mut ledgers       = [Ledger::default(), Ledger::default()];
    let mut tick          = 0;
    let mut sequence      = 0;
    let mut scratch       = [0; PAGE_BYTES];
    let mut published     = [0; record::MAX_PAYLOAD];
    let mut backup        = [0; PAGE_BYTES];
    let     edited        = [ORIGINAL, b"[diagnostics]\nenabled=false\n"].concat();

    // Seed both slots, so each save must erase a previously valid copy.
    for slot in 0..2 {
        let index =  device.index(Region::Settings, slot);
        let page  = &mut device.nor.pages[index];
        settings::validate(ORIGINAL, &LIMITS)
            .unwrap()
            .prepare(page, slot as u32 + 1)
            .unwrap();
        page[MARKER..].fill(0);
    }

    let saved = snapshot::export(device.slots(), UID, &LIMITS, &mut backup).unwrap();

    for round in 0..96 {
        let mut enqueue = |kind,
                           idx: usize,
                           now,
                           owner: &mut JournalPools<
            CRITICAL_PAGES,
            ROUTINE_PAGES,
            QUEUE_DEPTH,
            PAGE_BYTES,
        >| {
            sequence += 1;
            let entry  =  event(kind, sequence);
            let ledger = &mut ledgers[idx];

            if owner.enqueue(entry, &FILTER).unwrap() {
                ledger.pending.push_back((entry, now));
            } else {
                ledger.dropped += 1;
            }
        };

        let saving = matches!(round, 24 | 72);

        if round % 8 == 0 && !saving {
            enqueue(Kind::UsbControllerFault, 0, tick, &mut pools);
        }

        enqueue(Kind::BotReset, 1, tick, &mut pools);

        if saving {
            let expected = if round == 24 { 2 } else { 3 };

            let set = if round == 24 {
                settings::validate(&edited, &LIMITS).unwrap()
            } else {
                snapshot::import_same_controller(saved, UID, &LIMITS)
                    .unwrap()
                    .candidate
            };

            let     plan               =
                replacement(device.slots(), Some(expected), &set, &LIMITS, &mut scratch).unwrap();
            let     slot               = plan.index;
            let     target             = device.index(Region::Settings, slot);
            let     (mut commit, body) = Commit::begin(&mut ticket_source, plan).unwrap();
            let mut ticket             = body;

            // One outstanding operation. Arrivals continue while the settings
            // owner holds the device from erase through final readback.
            for op in [
                Operation::Erase,
                Operation::ProgramBody,
                Operation::ProgramMarker,
            ] {
                device
                    .nor
                    .start(target, op, commit.plan().prepared())
                    .unwrap();

                // Inject immediately after submission so the first fault
                // cannot preempt an erase already in flight.
                if op == Operation::Erase {
                    enqueue(Kind::UsbControllerFault, 0, tick, &mut pools);
                }

                if cuts {
                    let (before, after) = if round == 24 {
                        (ORIGINAL, edited.as_slice())
                    } else {
                        (edited.as_slice(), ORIGINAL)
                    };

                    check_cuts(&device, expected + 1, before, after);
                }

                for _ in 0..delay {
                    tick += 1;
                    enqueue(Kind::BotReset, 1, tick, &mut pools);
                    assert_eq!(commit.observe(ticket, slot, None), Progress::Waiting);
                }

                assert!(matches!(device.nor.completion(), Completion::Done));

                if op == Operation::Erase {
                    continue;
                }

                let readback = device.nor.page(target);

                if op == Operation::ProgramBody {
                    let Progress::ProgramMarker(marker) =
                        commit.observe(body, slot, Some(Ok(readback)))
                    else {
                        panic!("verified body must issue a fresh marker ticket");
                    };
                    ticket = marker;
                } else {
                    assert_eq!(
                        commit.observe(body, slot, Some(Ok(readback))),
                        Progress::Waiting
                    );
                    assert_eq!(
                        commit.observe(ticket, slot, Some(Ok(readback))),
                        Progress::Verified
                    );
                }
            }

            let (revision, active) = commit
                                         .plan()
                                         .freeze_settings(device.slots(), &LIMITS, &mut published)
                                         .unwrap();
            assert_eq!(revision, expected + 1);
            assert_eq!(active,   set);
            assert_eq!(
                active == settings::validate(ORIGINAL, &LIMITS).unwrap(),
                round == 72
            );
        }

        // The fault queue must win the first grant after each save.
        for _ in 0..24 {
            tick += 1;
            let marker =
                device
                    .nor
                    .pending
                    .as_ref()
                    .and_then(|(i, op, _)| (*op == Operation::ProgramMarker).then_some(*i));
            let grant  = pools.poll(tick, true, &mut device, &mut scratch).unwrap();

            if !ledgers[0].pending.is_empty() {
                assert_eq!(grant.unwrap().0, Pool::Critical);
            }

            if let Some(index) = marker {
                let pool = usize::from(index >= device.journal(CRITICAL_PAGES));
                ledgers[pool].retire(&device.nor.pages[index], tick);
            }

            if pools.diagnostic_state() == State::Idle {
                break;
            }
        }

        assert_eq!(pools.diagnostic_state(), State::Idle);
        assert!(device.nor.pending.is_none());
    }

    verify(&device, &pools, &ledgers, delay)
}

fn verify<const CRITICAL_PAGES: usize, const ROUTINE_PAGES: usize, const QUEUE_DEPTH: usize>(
    device : &Device,
    pools  : &JournalPools<CRITICAL_PAGES, ROUTINE_PAGES, QUEUE_DEPTH, PAGE_BYTES>,
    ledgers: &[Ledger; 2],
    delay  : u64,
) -> [u32; 2] {
    let slots                = device.slots();
    let (generation, active) = settings::recover(slots[0], slots[1], &LIMITS)
                                   .unwrap()
                                   .unwrap();
    assert_eq!(
        (generation, active),
        (4, settings::validate(ORIGINAL, &LIMITS).unwrap())
    );

    let mut retained = [0; 2];

    for (i, pool, first, pages) in [
        (0, Pool::Critical, 0,              CRITICAL_PAGES),
        (1, Pool::Routine,  CRITICAL_PAGES, ROUTINE_PAGES),
    ] {
        let ledger = &ledgers[i];
        assert!(ledger.pending.is_empty());
        assert_eq!(pools.service(pool).dropped(), ledger.dropped);
        let mut generations = vec![];
        let mut erases      = vec![0; pages];

        for &(index, op) in &device.nor.starts {
            if     op == Operation::Erase
                && (device.journal(first)..=device.journal(first + pages - 1)).contains(&index)
            {
                erases[index - device.journal(first)] += 1;
            }
        }

        assert_eq!(erases.iter().sum::<u32>(), ledger.batches - pages as u32);
        assert!(erases.iter().max().unwrap() - erases.iter().min().unwrap() <= 1);

        for page in first..first + pages {
            let record = record::inspect(device.page(page), Store::Events)
                             .unwrap()
                             .unwrap();
            generations.push(record.generation);
            retained[i] += (record.payload.len() / EVENT_BYTES) as u32;
        }

        generations.sort_unstable();
        assert_eq!(
            generations,
            (ledger.batches - pages as u32 + 1..=ledger.batches).collect::<Vec<_>>()
        );
    }

    for (i, page) in device.nor.pages.iter().enumerate() {
        if (2..8).contains(&i) || i >= STORE_PAGES - 2 {
            assert_eq!(page, &[i as u8; PAGE_BYTES]);
        }
    }

    let losses = ledgers[1].dropped;
    assert_eq!(ledgers[0].committed,          12);
    assert_eq!(ledgers[1].committed + losses, 96 + 6 * delay as u32);
    println!(
        "pages={CRITICAL_PAGES}/{ROUTINE_PAGES} depth={QUEUE_DEPTH} delay={delay} lost={losses} retained={retained:?} fault_wait={}",
        ledgers[0].max_wait
    );
    assert_eq!(
        retained,
        [
            CRITICAL_PAGES as u32,
            ROUTINE_PAGES as u32 + (3 * delay as u32).min(QUEUE_DEPTH as u32 - 2)
        ]
    );
    assert_eq!(ledgers[0].max_wait, 6 + 3 * delay);
    assert_eq!(
        losses,
        2 * (1 + 3 * delay as u32).saturating_sub(QUEUE_DEPTH as u32 - 1)
    );
    [losses, ledgers[0].max_wait as u32]
}

#[test]
fn shared_controller_saves_restore_and_journal_pressure() {
    for delay in [1, 3, 6] {
        // Vary the flash split independently of queue depth.
        compare::<8>(delay);
        compare::<16>(delay);
        compare::<32>(delay);
    }
}

fn compare<const DEPTH: usize>(delay: u64) {
    let small  = run::<2, 43, DEPTH>(delay, false);
    let middle = run::<4, 41, DEPTH>(delay, DEPTH == 16 && delay == 3);
    let large  = run::<8, 37, DEPTH>(delay, false);
    assert_eq!(small, middle);
    assert_eq!(large, middle);
}

use mountweazle_core::{persistence::Error, settings_writer::Writer};

fn begin_save<'a>(image: &'a mut [u8; PAGE_BYTES], nor: &Nor) -> Writer<'a> {
    let mut writer    = Writer::new(image, NonZeroU32::new(3).unwrap());
    let     candidate = settings::validate(ORIGINAL, &LIMITS).unwrap();
    let     slots     = [nor.page(0), nor.page(1)];
    assert_eq!(
        writer.prepare(slots, Some(1), &candidate, &LIMITS),
        Err(Error::Stale)
    );
    writer.prepare(slots, None, &candidate, &LIMITS).unwrap();
    assert_eq!(
        writer.prepare(slots, None, &candidate, &LIMITS),
        Err(Error::Busy)
    );
    writer
}

#[test]
fn settings_turns_pause_between_commands_and_resume_after_readback() {
    let mut image  = [0; PAGE_BYTES];
    let mut flash  = FaultNor::default();
    let mut writer = begin_save(&mut image, &flash.nor);

    for tick in [0, 4, 8] {
        assert_eq!(writer.poll(&mut flash, tick, false, &LIMITS), Ok(None));
        assert!(flash.nor.pending.is_none());
        assert_eq!(writer.poll(&mut flash, tick + 1, true, &LIMITS), Ok(None));
        flash.nor.stuck = true;
        assert_eq!(writer.poll(&mut flash, tick + 2, false, &LIMITS), Ok(None));
        flash.nor.stuck = false;
        assert_eq!(
            writer.poll(&mut flash, tick + 3, false, &LIMITS),
            Ok((tick == 8).then_some(1))
        );
        assert!(flash.nor.pending.is_none());
    }

    assert!(!writer.reserved());
    assert_eq!(writer.poll(&mut flash, 12, true, &LIMITS), Ok(None));
    let slots                = [flash.page(0), flash.page(1)];
    let (generation, active) = settings::recover(slots[0], slots[1], &LIMITS)
                                   .unwrap()
                                   .unwrap();
    writer
        .prepare(slots, Some(generation), &active, &LIMITS)
        .unwrap();

    for tick in 13..18 {
        assert_eq!(writer.poll(&mut flash, tick, true, &LIMITS), Ok(None));
    }

    assert_eq!(writer.poll(&mut flash, 18, true, &LIMITS), Ok(Some(2)));
    assert_eq!(flash.nor.starts.len(),                     6);
}

#[derive(Default)]
struct FaultNor {
    short  : bool,
    nor    : Nor,
    refuse : bool,
    fail   : bool,
    corrupt: bool,
}

impl Flash for FaultNor {
    fn page(&self, index: usize) -> &[u8] {
        let bytes = self.nor.page(index);

        if self.short {
            &bytes[..PAGE_BYTES - 1]
        } else {
            bytes
        }
    }

    fn start(&mut self, index: usize, op: Operation, image: &[u8]) -> Result<(), Fault> {
        if self.refuse {
            return Err(Fault::Protection);
        }

        self.nor.start(index, op, image)
    }

    fn completion(&mut self) -> Completion {
        let result = self.nor.completion();

        if self.fail {
            return Completion::Failed(Fault::Program);
        }

        if self.corrupt {
            self.nor.pages[0][0] ^= 1;
        }

        result
    }
}

#[test]
fn settings_faults_hold_the_controller_until_external_recovery() {
    for phase in [0, 2, 4] {
        for case in 0..6 {
            let mut image  = [0; PAGE_BYTES];
            let mut flash  = FaultNor::default();
            let mut writer = begin_save(&mut image, &flash.nor);

            for tick in 0..phase {
                assert_eq!(writer.poll(&mut flash, 10 + tick, true, &LIMITS), Ok(None));
            }

            flash.short   = case == 5;
            flash.refuse  = case == 0;
            flash.fail    = case == 1;
            flash.corrupt = case == 2;
            let launch = 10 + phase;
            let result = writer.poll(&mut flash, launch, true, &LIMITS);

            if flash.refuse {
                assert_eq!(result, Err(Error::Unavailable));
            } else {
                assert_eq!(result, Ok(None));

                let observed = match case {
                    3 => launch + 3,
                    4 => launch - 1,
                    _ => launch + 1,
                };

                assert!(writer.poll(&mut flash, observed, true, &LIMITS).is_err());
            }

            assert!(writer.reserved());
            assert_eq!(
                writer.poll(&mut flash, 20, true, &LIMITS),
                Err(Error::Unavailable)
            );
        }
    }
}

#[path = "diagnostic_root.rs"]
pub mod diagnostic_root;
#[path = "editor.rs"]
mod editor;

use mountweazle_core::{
    diagnostic_fat::{Volume, Workspace},
    diagnostic_store::{self, Bank},
    settings_writer::{Change, ChangeError},
};

const EDITED: &[u8] = b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=p\n\n[profile.p]\nhead_settle_ms=5\n";

fn banks(device: &Device) -> [&Bank; 2] {
    [0, 1].map(|index| {
        let first = device.index(Region::Staging(index), 0);
        device.nor.pages[first..first + 3].try_into().unwrap()
    })
}

// Write the profile under a temporary name, then checkpoint the rename.
fn checkpoint_editor(device: &mut Device, profile: &[u8], previous: Option<u32>) {
    use diagnostic_root::{CONFIG_ENTRY, EXTRA_ENTRY};
    let     config    = &EDITED[..EDITED.windows(2).position(|pair| pair == b"\n\n").unwrap() + 1];
    let mut workspace =  Workspace::empty();
    let mut volume    =  Volume::new(b"", ORIGINAL, &mut workspace).unwrap();
    let mut root      =  [0; 512];
    let mut fat       =  [0; 512];
    volume.read(1, &mut fat).unwrap();
    volume.read(2, &mut root).unwrap();

    for (cluster, offset, name, data) in [
        (7, CONFIG_ENTRY, b"CONFIG  INI", config),
        (8, EXTRA_ENTRY,  b"EDIT    TMP", profile),
    ] {
        let mut sector = [0; 512];
        sector[..data.len()].copy_from_slice(data);
        volume.write(cluster + 1, &sector).unwrap();
        editor::fat12(&mut fat, cluster as usize, 0xfff);
        editor::file(&mut root[offset..], name, cluster as u16, data.len() as u32);
    }

    volume.write(1, &fat).unwrap();
    volume.write(2, &root).unwrap();
    root[EXTRA_ENTRY..EXTRA_ENTRY + 11].copy_from_slice(b"P       INI");
    volume.write(2, &root).unwrap();
    let mut image      = [[0xff; PAGE_BYTES]; 3];
    let     (index, _) =
        diagnostic_store::prepare(&volume, banks(device), previous, &mut image).unwrap();
    image[2][MARKER..].fill(0);
    let first = device.index(Region::Staging(index), 0);
    device.nor.pages[first..first + 3].copy_from_slice(&image);
}

fn request_edit(
    writer    : &mut Writer<'_>,
    device    : &Device,
    revision  : u32,
    generation: u32,
    profiles  : &[&str],
) -> Result<(), ChangeError> {
    // None of the editor's buffers survive the call.
    writer.prepare_change(
        device.slots(),
        generation,
        Change::Editor {
            banks: banks(device),
            revision,
            profiles,
            workspace: &mut Workspace::empty(),
            files    : &mut [0; record::MAX_PAYLOAD],
            assembled: &mut [0; record::MAX_PAYLOAD],
        },
        &LIMITS,
    )
}

fn complete_change(
    device: &mut Device,
    writer: &mut Writer<'_>,
    next  : u32,
    old   : &[u8],
    new   : &[u8],
) {
    let untouched = device.nor.pages[2..].to_vec();

    for tick in [0, 2, 4] {
        assert_eq!(writer.poll(&mut device.nor, tick, true, &LIMITS), Ok(None));
        check_cuts(device, next, old, new);
        let expected = if tick == 4 { Some(next) } else { None };
        assert_eq!(
            writer.poll(&mut device.nor, tick + 1, false, &LIMITS),
            Ok(expected)
        );
    }

    assert!(!writer.reserved());
    assert_eq!(device.nor.pages[2..], untouched);
    let [first, second] = device.slots();
    let recovered       = settings::recover(first, second, &LIMITS).unwrap().unwrap();
    assert_eq!(recovered, (next, settings::validate(new, &LIMITS).unwrap()));
}

#[test]
fn editor_and_rollback_survive_each_shared_controller_cut() {
    use snapshot::StagedError;
    let mut device = Device::new(4, 41);
    device.nor.pages[2..8].fill([0xff; PAGE_BYTES]);

    for (slot, generation) in [(0, 17), (1, 16)] {
        let page = &mut device.nor.pages[slot];
        settings::validate(ORIGINAL, &LIMITS)
            .unwrap()
            .prepare(page, generation)
            .unwrap();
        page[MARKER..].fill(0);
    }

    let mut copy     = [0; PAGE_BYTES];
    let     backup   = snapshot::export(device.slots(), UID, &LIMITS, &mut copy).unwrap();
    let mut image    = [0; PAGE_BYTES];
    let mut writer   = Writer::new(&mut image, NonZeroU32::new(3).unwrap());
    let     profiles = ["p"];
    checkpoint_editor(&mut device, b"malformed\n", None);
    assert!(matches!(
        request_edit(&mut writer, &device, 1, 17, &profiles),
        Err(ChangeError::Editor(StagedError::Bundle(_)))
    ));
    checkpoint_editor(&mut device, b"head_settle_ms=5\n", Some(1));
    // A partial seal leaves the older malformed directory visible. Never
    // silently substitute it for the explicitly requested second revision.
    let seal = device.index(Region::Staging(1), 2);

    for written in 0..MARKER_BYTES {
        device.nor.pages[seal][MARKER + written..].fill(0xff);
        assert_eq!(
            request_edit(&mut writer, &device, 2, 17, &profiles),
            Err(ChangeError::Editor(StagedError::Revision))
        );
        device.nor.pages[seal][MARKER..].fill(0);
    }

    assert_eq!(
        request_edit(&mut writer, &device, 1, 17, &profiles),
        Err(ChangeError::Editor(StagedError::Revision))
    );
    assert!(matches!(
        request_edit(&mut writer, &device, 2, 17, &[]),
        Err(ChangeError::Editor(StagedError::Bundle(
            snapshot::Error::Invalid(settings::Invalid {
                problem: settings::Problem::MissingProfile,
                ..
            })
        )))
    ));
    assert_eq!(
        request_edit(&mut writer, &device, 2, 16, &profiles),
        Err(ChangeError::Save(Error::Stale))
    );
    assert!(!writer.reserved());
    assert!(device.nor.starts.is_empty());
    request_edit(&mut writer, &device, 2, 17, &profiles).unwrap();
    assert_eq!(
        request_edit(&mut writer, &device, 2, 17, &profiles),
        Err(ChangeError::Save(Error::Busy))
    );
    complete_change(&mut device, &mut writer, 18, ORIGINAL, EDITED);

    let mut damaged = backup.to_vec();
    damaged[24] ^= 1;
    assert_eq!(
        writer.prepare_change(
            device.slots(),
            18,
            Change::Rollback {
                backup: &damaged,
                controller: UID
            },
            &LIMITS,
        ),
        Err(ChangeError::Backup(snapshot::Error::Integrity))
    );
    let restore = |controller| Change::Rollback { backup, controller };
    assert_eq!(
        writer.prepare_change(device.slots(), 18, restore([4, 5, 6]), &LIMITS),
        Err(ChangeError::Backup(snapshot::Error::DifferentController))
    );
    assert_eq!(
        writer.prepare_change(device.slots(), 17, restore(UID), &LIMITS),
        Err(ChangeError::Save(Error::Stale))
    );
    writer
        .prepare_change(device.slots(), 18, restore(UID), &LIMITS)
        .unwrap();
    complete_change(&mut device, &mut writer, 19, EDITED, ORIGINAL);
    assert_eq!(
        request_edit(&mut writer, &device, 2, 17, &profiles),
        Err(ChangeError::Save(Error::Stale))
    );
}

// Construct both backup envelopes without calling the current exporter.
fn portable_image(version: u16, payload: &[u8]) -> Vec<u8> {
    let mut bytes = b"MWBK".to_vec();
    bytes.extend(version.to_le_bytes());
    bytes.extend((payload.len() as u16).to_le_bytes());
    bytes.extend([0x5a; 12]);
    bytes.extend(42u32.to_le_bytes());
    bytes.extend(payload);
    bytes.extend(record::checksum(&bytes).to_le_bytes());
    bytes
}

#[test]
fn portable_upgrade_uses_local_generation_and_preserves_each_source() {
    for version in [1, 2] {
        let mut device =  Device::new(4, 41);
        let     page   = &mut device.nor.pages[0];
        settings::validate(ORIGINAL, &LIMITS)
            .unwrap()
            .prepare(page, 7)
            .unwrap();
        page[MARKER..].fill(0);
        let mut image        = [0; PAGE_BYTES];
        let mut writer       = Writer::new(&mut image, NonZeroU32::new(3).unwrap());
        let     source       = portable_image(version, EDITED);
        let     invalid      = portable_image(version, b"[system]\nschema_version=99\n");
        let     import_error = |problem| {
            ChangeError::Backup(snapshot::Error::Invalid(settings::Invalid {
                line: 2,
                problem,
            }))
        };
        assert_eq!(
            writer.prepare_portable(device.slots(), Some(7), &invalid, &LIMITS),
            Err(import_error(settings::Problem::Unsupported))
        );
        assert_eq!(
            writer.prepare_portable(device.slots(), Some(7), &portable_image(3, EDITED), &LIMITS),
            Err(ChangeError::Backup(snapshot::Error::Format))
        );
        assert!(matches!(
            writer.prepare_portable(device.slots(), Some(7), &source, &[Some(2..=4), None]),
            Err(ChangeError::Backup(snapshot::Error::Invalid(_)))
        ));
        assert_eq!(
            writer.prepare_portable(device.slots(), Some(42), &source, &LIMITS),
            Err(ChangeError::Save(Error::Stale))
        );
        assert!(!writer.reserved());
        let origin = writer
                         .prepare_portable(device.slots(), Some(7), &source, &LIMITS)
                         .unwrap();
        assert_eq!(
            origin,
            snapshot::Origin {
                controller: [0x5a; 12],
                generation: 42
            }
        );
        assert_eq!(
            writer.prepare_portable(device.slots(), Some(7), &source, &LIMITS),
            Err(ChangeError::Save(Error::Busy))
        );
        assert!(device.nor.starts.is_empty());
        complete_change(&mut device, &mut writer, 8, ORIGINAL, EDITED);
        assert_eq!(source, portable_image(version, EDITED));
        let mut fresh    = [0; PAGE_BYTES];
        let     exported = snapshot::export(device.slots(), UID, &LIMITS, &mut fresh).unwrap();
        assert_eq!(&exported[4..6], &2u16.to_le_bytes());
        let local = snapshot::import_same_controller(exported, UID, &LIMITS).unwrap();
        assert_eq!(local.origin.generation, 8);
        assert_eq!(
            local.candidate,
            settings::validate(EDITED, &LIMITS).unwrap()
        );
        assert!(snapshot::import_same_controller(&source, UID, &LIMITS).is_err());
    }
}

#[path = "schema_review.rs"]
mod schema_review;
