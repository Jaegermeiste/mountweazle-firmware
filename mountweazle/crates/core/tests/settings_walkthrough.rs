// SPDX-License-Identifier: MIT
//! T-CFG-02 and T-DIAG-05. Reconstruct a mount after each synthetic program cut.
use mountweazle_core::{
    diagnostic_fat::{Reports, Volume, Workspace},
    persistence,
    record::{self, MARKER_BYTES, PAGE_BYTES},
    settings::{self, Limits, Presentation},
    snapshot::{self, File, ProfileFile},
};

const LIMITS    : Limits   = [Some(8..=20), None];
const CONTROLLER: [u32; 3] = [1, 2, 3];
const CONFIG: &[u8] = b"[system]\nschema_version=2\n[drive_a]\nphysical_unit=0\ninstance_id=left\nprofile=bench\npresentation=Generic\n";
const PROFILE: &[u8] = b"head_settle_ms=12";
const VERSION: &[u8] = b"synthetic build";
type  Slot           = [u8; PAGE_BYTES];

fn read(volume: &Volume<'_>, sector: u32) -> [u8; 512] {
    let mut data = [0; 512];
    volume.read(sector, &mut data).unwrap();
    data
}

// These short fixture files each occupy at most one cluster.
fn file(volume: &Volume<'_>, directory: &[u8], name: &[u8; 11]) -> Vec<u8> {
    let entry = directory
                    .as_chunks::<32>()
                    .0
                    .iter()
                    .find(|entry| &entry[..11] == name)
                    .unwrap();
    let size  = u32::from_le_bytes(entry[28..32].try_into().unwrap()) as usize;

    if size == 0 {
        return Vec::new();
    }

    let cluster = u16::from_le_bytes([entry[26], entry[27]]);
    read(volume, 1 + u32::from(cluster))[..size].to_vec()
}

fn check_mount(slots: [&Slot; 2], expected: u32, boot: u32) {
    let (generation, active) = settings::recover(slots[0], slots[1], &LIMITS)
                                   .unwrap()
                                   .unwrap();
    assert_eq!(generation, expected);

    let presentation = if expected == 2 {
        Presentation::Floppy
    } else {
        Presentation::Generic
    };

    assert_eq!(
        active.drives()[0].as_ref().unwrap().presentation,
        presentation
    );
    let mut buffer   = [0; PAGE_BYTES + 32];
    let     backup   =
        snapshot::export([slots[0], slots[1]], CONTROLLER, &LIMITS, &mut buffer).unwrap();
    let     imported = snapshot::import_same_controller(backup, CONTROLLER, &LIMITS).unwrap();
    assert_eq!(imported.origin.generation, expected);
    assert_eq!(imported.candidate,         active);

    let     selected = record::latest_settings(slots[0], slots[1])
                           .unwrap()
                           .unwrap();
    let mut reports  = Reports {
        boot_id: boot,
        generation,
        ..Reports::default()
    };
    reports.files[7] = VERSION;
    reports.set_config_result(Ok(&active));
    let mut workspace = Workspace::empty();
    let mut volume    =
        Volume::with_reports(b"fixture", selected.payload, reports, &mut workspace).unwrap();
    let mut stamp     = b"MWS1".to_vec();
    stamp.extend(boot.to_le_bytes());
    stamp.extend(expected.to_le_bytes());

    for _ in 0..2 {
        let root  = read(&volume, 2);
        let bytes = file(&volume, &root, b"ACTIVE  INI");
        assert_eq!( bytes,                                        selected.payload);
        assert_eq!( settings::validate(&bytes, &LIMITS).unwrap(), active);
        assert_eq!(&root[64..75],                                 b"REPORTS    ");
        let reports = read(
                          &volume,
                          1 + u32::from(u16::from_le_bytes([root[90], root[91]])),
                      );
        assert_eq!(file(&volume, &reports, b"SNAPSHOTBIN"), stamp);
        assert_eq!(file(&volume, &reports, b"VERSION TXT"), VERSION);
        assert!(file(&volume, &reports, b"CONFIG  ERR").is_empty());
        volume.regenerate();
    }
}

#[test]
fn edit_and_restore_publish_one_generation_at_every_halfword_boundary() {
    let mut scratch = [0; PAGE_BYTES];
    let     config  = File {
        revision: 1,
        bytes   : CONFIG,
    };
    let profile = ProfileFile {
        name: "bench",
        file: File {
            revision: 1,
            bytes   : PROFILE,
        },
    };
    let     initial = snapshot::assemble(1, config, &[profile], &mut scratch, &LIMITS).unwrap();
    let mut slots   = [[0xff; PAGE_BYTES]; 2];
    initial.prepare(&mut slots[0], 1).unwrap();
    slots[0][PAGE_BYTES - MARKER_BYTES..].fill(0);
    let mut buffer    = [0; PAGE_BYTES + 32];
    let     saved     =
        snapshot::export([&slots[0], &slots[1]], CONTROLLER, &LIMITS, &mut buffer).unwrap();
    let     restored  = snapshot::import_same_controller(saved, CONTROLLER, &LIMITS).unwrap();
    let     edit      = std::str::from_utf8(CONFIG)
                            .unwrap()
                            .replace("Generic", "Floppy");
    let mut assembled = [0; PAGE_BYTES];
    let     edited    = snapshot::assemble(
                            2,
                            File {
                                revision: 2,
                                bytes   : edit.as_bytes(),
                            },
                            &[ProfileFile {
                                name: "bench",
                                file: File {
                                    revision: 2,
                                    bytes   : PROFILE,
                                },
                            }],
                            &mut assembled,
                            &LIMITS,
                        )
                        .unwrap();

    for (prior, candidate) in [(1, edited), (2, restored.candidate)] {
        let mut image = [0; PAGE_BYTES];
        let     plan  = persistence::replacement(
                            [&slots[0], &slots[1]],
                            Some(prior),
                            &candidate,
                            &LIMITS,
                            &mut image,
                        )
                        .unwrap();
        assert_eq!(plan.index, prior as usize % 2);
        slots[plan.index].fill(0xff);

        for end in (0..=PAGE_BYTES - MARKER_BYTES).step_by(2) {
            slots[plan.index][..end].copy_from_slice(&plan.prepared()[..end]);
            check_mount([&slots[0], &slots[1]], prior, end as u32 + 7);
        }

        plan.verify_before_marker(&slots[plan.index]).unwrap();
        slots[plan.index][PAGE_BYTES - MARKER_BYTES..].fill(0);
        plan.verify_after_marker(&slots[plan.index]).unwrap();
        check_mount([&slots[0], &slots[1]], prior + 1, PAGE_BYTES as u32 + 7);
    }
}

#[path = "support/diagnostic_root.rs"]
pub mod diagnostic_root;
#[path = "support/editor.rs"]
mod editor;

/// The ARM harness supplies exactly one simulated store, with no retained RAM.
/// Verify the host FAT renderer against actual Thumb output on both profiles.
#[test]
#[ignore = "requires the temporary store from the ARM board replay"]
fn mount_after_board_rollback() {
    use mountweazle_core::{
        composite::Composite, diagnostic_disk::DISK_SECTORS, diagnostic_fat::Error, events,
        flash_layout::STORE_PAGES, retained,
    };
    let path  = std::env::var_os("MW_BOARD_STORE").unwrap();
    let store = std::fs::read(path).unwrap();
    assert_eq!(store.len(), STORE_PAGES * PAGE_BYTES);
    let pages                = store.as_chunks::<PAGE_BYTES>().0;
    let limits               = [Some(8..=20), Some(8..=20)];
    let (generation, active) = settings::recover(&pages[0], &pages[1], &limits)
                                   .unwrap()
                                   .unwrap();
    assert_eq!(generation,               3);
    assert_eq!(active.floppy_subclass(), settings::FloppySubclass::Scsi);
    assert_eq!(active.diagnostics,       settings::Diagnostics::Letterless);
    let attachment = Composite::default()
                         .plan_diagnostics([&pages[0], &pages[1]], &limits, [1; 16], [2; 16])
                         .unwrap();
    let layout     = attachment.layout().unwrap();
    let selected   = record::latest_settings(&pages[0], &pages[1])
                         .unwrap()
                         .unwrap();
    assert_eq!(
        selected.payload,
        record::inspect(&pages[0], record::Store::Settings)
            .unwrap()
            .unwrap()
            .payload
    );
    let mut buffer   = [0; PAGE_BYTES + 32];
    let     backup   =
        snapshot::export([&pages[0], &pages[1]], CONTROLLER, &limits, &mut buffer).unwrap();
    let     restored = snapshot::import_same_controller(backup, CONTROLLER, &limits).unwrap();
    assert_eq!(restored.origin.generation, generation);
    assert_eq!(restored.candidate,         active);

    // The archive precedes the latest critical event. Do not substitute
    // an event for a crash report or synthesize a new fault at cold boot.
    let crash = retained::archived(&pages[9]).unwrap().unwrap();
    assert_eq!(crash, b"CRITICAL Rust panic fixture\r\nsynthetic fault\r\n");
    assert_eq!(retained::archived(&pages[10]).unwrap(), None);

    for (page, header, kind) in [(10, "00000003", "0003"), (13, "00000002", "0002")] {
        let mut output   = [0; 512];
        let     snapshot = events::page_report(&pages[page], &mut output).unwrap();
        let     text     = std::str::from_utf8(snapshot).unwrap();
        assert!(text.starts_with(&format!("MWLOG1 gen={header} omitted=00000000")));
        assert!(
            text.lines()
                .nth(2)
                .unwrap()
                .starts_with(&format!("{kind},"))
        );
        let mut reports = Reports {
            boot_id: 1,
            generation,
            ..Reports::default()
        };
        reports.set_crash(crash);
        reports.files[5] = snapshot;
        reports.set_config_result(Ok(&active));
        let mut workspace = Workspace::empty();
        let mut volume    =
            Volume::with_reports(b"fixture", selected.payload, reports, &mut workspace).unwrap();

        for _ in 0..2 {
            // Check the no-letter policy on both GPT copies from recovered settings.
            for header in [1, DISK_SECTORS - 1] {
                let mut sector = [0; 512];
                layout.read(&volume, header, &mut sector).unwrap();
                let table = u32::from_le_bytes(sector[72..76].try_into().unwrap());
                layout.read(&volume, table, &mut sector).unwrap();
                assert_eq!(sector[16..32], [2; 16]);
                assert_eq!(
                    u64::from_le_bytes(sector[48..56].try_into().unwrap()),
                    1 << 63
                );
            }

            let root      = read(&volume, 2);
            let directory = read(
                                &volume,
                                1 + u32::from(u16::from_le_bytes([root[90], root[91]])),
                            );
            assert_eq!(file(&volume, &root, b"ACTIVE  INI"),      selected.payload);
            assert_eq!(file(&volume, &directory, b"EVENTS  LOG"), snapshot);
            assert_eq!(file(&volume, &directory, b"CRASH   TXT"), crash);
            assert_eq!(
                file(&volume, &directory, b"SNAPSHOTBIN"),
                b"MWS1\x01\0\0\0\x03\0\0\0"
            );
            // Reject a self-linked two-sector candidate and a protected write.
            let mut damaged = root;
            editor::file(
                &mut damaged[diagnostic_root::CONFIG_ENTRY..],
                b"CONFIG  INI",
                7,
                513,
            );
            volume.write(2, &damaged).unwrap();
            let mut fat = read(&volume, 1);
            editor::fat12(&mut fat, 7, 7);
            volume.write(1, &fat).unwrap();
            assert_eq!(volume.candidate(&mut [0; 1024]), Err(Error::Corrupt));
            assert_eq!(volume.write(4, &[0; 512]),       Err(Error::Protected));
            volume.regenerate();
            assert_eq!(volume.candidate(&mut []), Ok(0));
        }
    }
}
