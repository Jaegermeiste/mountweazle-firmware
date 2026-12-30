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
