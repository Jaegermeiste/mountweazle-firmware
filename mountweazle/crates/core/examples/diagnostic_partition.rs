// SPDX-License-Identifier: MIT
//! Emit one synthetic GPT disk to stdout. No device APIs.
use mountweazle_core::{
    diagnostic_disk::{DISK_SECTORS, Layout},
    diagnostic_fat::{Reports, Sector, Volume, Workspace},
    diagnostic_store::{self, Bank, Mount},
    events::{Kind, page_report},
    record::{MARKER_BYTES, MAX_PAYLOAD, PAGE_BYTES},
    settings, snapshot,
};
use std::{
    env,
    io::{self, Write},
};
fn wire_guid(arg: Option<String>) -> Result<[u8; 16], String> {
    let arg = arg.ok_or("missing GPT identifier")?;
    let mut bytes = [0; 16];
    if !arg.is_ascii() || arg.len() != 32 {
        return Err("expected 16 hex bytes".into());
    }
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte =
            u8::from_str_radix(&arg[i * 2..i * 2 + 2], 16).map_err(|error| error.to_string())?;
    }
    Ok(bytes)
}
const ACTIVE: &[u8] = b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=fixture\nprofile=old\n[profile.old]\nhead_settle_ms=3\n";
const CANDIDATE: &[u8] =
    b"[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\ninstance_id=fixture\nprofile=bench\n";
const STAGING_GENERATION: u32 = 1;
const EMPTY: Bank = [[0xff; PAGE_BYTES]; 3];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Valid,
    Rejected,
    BrokenChain,
    LostSeal,
}

// Model three single-cluster saves. The STATUS draft has no SUBMIT.BIN.
// A restored file is never a request to execute work.
// Use the real checkpoint and validator before exposing a new mount.
fn saved_files(scenario: Scenario) -> Bank {
    const FAT_LBA: u32 = 1;
    const ROOT_LBA: u32 = 2;
    const FIRST_DATA_LBA: u32 = 3;
    const ENTRY_BYTES: usize = 32;
    const CONFIG_SLOT: usize = 4;
    const COMMAND_SLOT: usize = CONFIG_SLOT + 1;
    const PROFILE_SLOT: usize = COMMAND_SLOT + 1;
    const FIRST_CLUSTER: u32 = 2;
    const END_OF_CHAIN: u16 = 0x0fff;
    const CONFIG_CLUSTER: u16 = 7;
    const PROFILE_CLUSTER: u16 = 8;
    const COMMAND_CLUSTER: u16 = 9;
    const DRAFT: &[u8] = b"[command]\noperation=status\n";
    let profile = if scenario == Scenario::Rejected {
        b"head_settle_ms=9\n"
    } else {
        b"head_settle_ms=4\n"
    };
    let mut memory = Workspace::empty();
    let mut volume = Volume::new(b"", ACTIVE, &mut memory).unwrap();
    let mut root = [0; size_of::<Sector>()];
    let mut fat = [0; size_of::<Sector>()];
    volume.read(ROOT_LBA, &mut root).unwrap();
    volume.read(FAT_LBA, &mut fat).unwrap();
    for (slot, name, cluster, content) in [
        (CONFIG_SLOT, b"CONFIG  INI", CONFIG_CLUSTER, CANDIDATE),
        (COMMAND_SLOT, b"COMMAND INI", COMMAND_CLUSTER, DRAFT),
        (
            PROFILE_SLOT,
            b"BENCH   INI",
            PROFILE_CLUSTER,
            profile.as_slice(),
        ),
    ] {
        let entry = &mut root[slot * ENTRY_BYTES..][..ENTRY_BYTES];
        entry[..11].copy_from_slice(name);
        entry[11] = 0x20;
        entry[26..28].copy_from_slice(&cluster.to_le_bytes());
        entry[28..].copy_from_slice(&(content.len() as u32).to_le_bytes());
        let offset = usize::from(cluster) * 3 / 2;
        // An interrupted editor save left the profile without a FAT link.
        // Commit the actual directory bytes with an otherwise valid seal.
        if scenario == Scenario::BrokenChain && cluster == PROFILE_CLUSTER {
            continue;
        }
        let end_of_chain = END_OF_CHAIN << (4 * (cluster % 2));
        for (byte, mask) in fat[offset..].iter_mut().zip(end_of_chain.to_le_bytes()) {
            *byte |= mask;
        }
        let mut data = [0; size_of::<Sector>()];
        data[..content.len()].copy_from_slice(content);
        volume
            .write(FIRST_DATA_LBA + u32::from(cluster) - FIRST_CLUSTER, &data)
            .unwrap();
    }
    volume.write(FAT_LBA, &fat).unwrap();
    volume.write(ROOT_LBA, &root).unwrap();
    let mut image = EMPTY;
    let plan = diagnostic_store::replacement(&volume, [&EMPTY; 2], None, &mut image).unwrap();
    assert_eq!(plan.generation, STAGING_GENERATION);
    let mut committed = EMPTY;
    committed
        .as_flattened_mut()
        .copy_from_slice(plan.prepared());
    plan.verify_before_marker(committed.as_flattened()).unwrap();
    committed.as_flattened_mut()[size_of::<Bank>() - MARKER_BYTES..].fill(0);
    plan.verify_after_marker(committed.as_flattened()).unwrap();
    if scenario == Scenario::LostSeal {
        // Simulate a cold read with an incomplete marker and no prior bank.
        committed.as_flattened_mut()[size_of::<Bank>() - MARKER_BYTES..].fill(0xff);
    }
    committed
}

#[path = "../tests/support/journal_nor.rs"]
mod journal_nor;

// Freeze both reports from one simulated boot. Saturate routine history
// before a critical fault arrives, then allow both batches to commit.
fn journal_reports<'a>(stats: &'a mut Sector, log: &'a mut Sector) -> (&'a [u8], &'a [u8]) {
    use journal_nor::{FILTER, Nor, event, pools};
    const ROUTINE_ARRIVALS: u32 = 9;
    const MAX_POLLS: u64 = 32;
    let mut owner = pools();
    let mut nor = Nor::default();
    for sequence in 1..=ROUTINE_ARRIVALS {
        owner.enqueue(event(Kind::BotReset, sequence), &FILTER);
    }
    assert_eq!(
        owner.enqueue(
            event(Kind::UsbControllerFault, ROUTINE_ARRIVALS + 1),
            &FILTER
        ),
        Some(true)
    );
    let mut scratch = [0; PAGE_BYTES];
    for tick in 0..MAX_POLLS {
        if owner
            .poll(tick, true, &mut nor, &mut scratch)
            .unwrap()
            .is_none()
        {
            let critical = nor.pages.first().unwrap();
            return (owner.stats(stats), page_report(critical, log).unwrap());
        }
    }
    panic!("synthetic journal did not drain");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let disk = wire_guid(args.next())?;
    let partition = wire_guid(args.next())?;
    let auto = match args.next().as_deref() {
        Some("auto") => true,
        Some("letterless") => false,
        _ => return Err("unknown policy".into()),
    };
    let layout = Layout::new(disk, partition, auto).map_err(|_| "invalid GPT IDs")?;
    let mut workspace = Workspace::empty();
    let scenario = match args.next().as_deref() {
        None | Some("valid") => Scenario::Valid,
        Some("rejected") => Scenario::Rejected,
        Some("broken-chain") => Scenario::BrokenChain,
        Some("lost-seal") => Scenario::LostSeal,
        _ => return Err("unknown validation scenario".into()),
    };
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let limits = [Some(2..=8), None];
    settings::validate(ACTIVE, &limits).unwrap();
    let mut controller_log =
        mountweazle_core::telemetry::ControllerLog::new(1, journal_nor::pools());
    let bank = saved_files(scenario);
    let banks = [&bank, &EMPTY];
    let mut stats_buffer = [0; size_of::<Sector>()];
    let mut log_buffer = [0; size_of::<Sector>()];
    let (stats, critical_log) = journal_reports(&mut stats_buffer, &mut log_buffer);
    let mut reports = Reports {
        boot_id: 1,
        generation: 1,
        files: [
            b"RAM-only test fixture\r\n",
            b"",
            b"",
            stats,
            b"no media\r\n",
            critical_log,
            b"",
            b"fixture v1\r\n",
        ],
    };
    let expected = match scenario {
        Scenario::Valid | Scenario::Rejected => Mount::Restored(STAGING_GENERATION),
        Scenario::BrokenChain => Mount::RebuiltDirectory(STAGING_GENERATION),
        Scenario::LostSeal => Mount::RebuiltAfterLoss,
    };
    let status: &[u8] = match expected {
        Mount::RebuiltDirectory(_) => b"fixture=RAM\r\nsnapshot=1\r\nrecovery=directory\r\n",
        Mount::RebuiltAfterLoss => b"fixture=RAM\r\nsnapshot=1\r\nrecovery=staging\r\n",
        _ => {
            let mut assembled = [0; MAX_PAYLOAD];
            let validation = snapshot::from_staging(
                banks,
                STAGING_GENERATION,
                &["bench"],
                &limits,
                &mut workspace,
                &mut [0; MAX_PAYLOAD],
                &mut assembled,
            );
            if scenario == Scenario::Rejected {
                assert!(matches!(
                    validation,
                    Err(snapshot::StagedError::Bundle(snapshot::Error::Invalid(
                        settings::Invalid {
                            problem: settings::Problem::OutsideEnvelope,
                            ..
                        }
                    )))
                ));
            } else {
                assert_eq!(
                    validation.as_ref().unwrap().drives()[0]
                        .unwrap()
                        .head_settle_ms,
                    4
                );
            }
            controller_log.validation(validation.as_ref());
            reports.set_config_result(validation.as_ref());
            b"fixture=RAM\r\nsnapshot=1\r\n"
        }
    };
    let mut volume = Volume::with_reports(status, ACTIVE, reports, &mut workspace).unwrap();
    // Never export a recovery claim unless the cold attach returns that outcome.
    assert_eq!(controller_log.mount(&mut volume, banks), Ok(expected));
    assert_eq!(
        volume.staged_file(b"SUBMIT  BIN", &mut []),
        Err(mountweazle_core::diagnostic_fat::Error::Missing)
    );
    let mut sector = [0; size_of::<Sector>()];
    let mut stream = io::stdout().lock();
    for lba in 0..DISK_SECTORS {
        layout.read(&volume, lba, &mut sector).unwrap();
        stream.write_all(&sector)?;
    }
    Ok(())
}
