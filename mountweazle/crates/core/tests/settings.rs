// SPDX-License-Identifier: MIT
use mountweazle_core::{
    record::{self, Store},
    settings::{self, Limits, Problem, RecoveryError, validate},
};
const ONE: &str = "[system]\nschema_version=1\n[drive_a]\nphysical_unit=0\nprofile=bench\ninstance_id=test-a\n[profile.bench]\nhead_settle_ms=12\n";
const TWO: &str = "[drive_b]\nphysical_unit=1\ninstance_id=test-b\nprofile=bench\n[drive_b.overrides]\nhead_settle_ms=16\n";
const LIMITS: Limits = [Some(8..=20), Some(10..=16)]; // synthetic board only
const SIZE  : usize  = 256;

fn sealed(text: &str, generation: u32) -> [u8; SIZE] {
    let mut slot = [0xff; SIZE];
    validate(text.as_bytes(), &LIMITS)
        .unwrap()
        .prepare(&mut slot, generation)
        .unwrap();
    slot[SIZE - 2..].fill(0);
    slot
}

#[test]
fn resolves_all_dependencies_before_exposing_an_active_view() {
    let text                           =
        format!("; snapshot\n{}{}", ONE, TWO).replace('\n', "\r\n");
    let set                            = validate(text.as_bytes(), &LIMITS).unwrap();
    let [Some(drive_a), Some(drive_b)] = set.drives() else {
        panic!("two configured units")
    };
    assert_eq!(
        (
            drive_a.unit,
            drive_a.instance,
            drive_a.profile,
            drive_a.head_settle_ms
        ),
        (0, "test-a", "bench", 12)
    );
    assert_eq!(
        (
            drive_b.unit,
            drive_b.instance,
            drive_b.profile,
            drive_b.head_settle_ms
        ),
        (1, "test-b", "bench", 16)
    );
}

#[test]
fn rejected_replacement_preserves_every_active_byte() {
    let active = sealed(ONE, 8);

    for (text, reason) in [
        (
            ONE.replace("profile=bench", "profile=missing"),
            Problem::MissingProfile,
        ),
        (ONE.replace("unit=0", "unit=300"), Problem::OutsideEnvelope),
        (ONE.replace("ms=12", "ms=65536"),  Problem::InvalidValue),
        (ONE.replace("ms=12", "ms=0"),      Problem::OutsideEnvelope),
        (
            ONE.replace("schema_version=1", "schema_version=3"),
            Problem::Unsupported,
        ),
        (ONE.replace("instance_id=test-a\n", ""), Problem::Missing),
        (
            ONE.replace("profile=bench", "profile=bench\nprofile=bench"),
            Problem::Duplicate,
        ),
        (ONE.replace("[system]", "[system"), Problem::Syntax),
        (format!("{ONE}[profile.extra]\n"),  Problem::Missing),
        (
            format!("{ONE}{}", TWO.replace("unit=1", "unit=0")),
            Problem::UnitConflict,
        ),
        (
            format!("{ONE}{}", TWO.replace("test-b", "test-a")),
            Problem::InstanceConflict,
        ),
        (
            format!("{ONE}{}", TWO.replace("ms=16", "ms=17")),
            Problem::OutsideEnvelope,
        ),
        (
            format!("{ONE}[drive_a.overrides]\nignore_wp=true"),
            Problem::Unsupported,
        ),
    ] {
        let mut spare = [0xff; SIZE];
        assert_eq!(
            validate(text.as_bytes(), &LIMITS)
                .map(|set| set.prepare(&mut spare, 9))
                .unwrap_err()
                .problem,
            reason
        );
        assert_eq!(spare, [0xff; SIZE]);
        let (generation, prior) = settings::recover(&active, &spare, &LIMITS)
                                      .unwrap()
                                      .unwrap();
        assert_eq!(generation, 8);
        assert_eq!(
            prior.drives(),
            validate(ONE.as_bytes(), &LIMITS).unwrap().drives()
        );
    }
}

#[test]
fn rejects_out_of_bounds_and_unavailable_units() {
    assert_eq!(
        validate(&[0xff], &LIMITS).unwrap_err().problem,
        Problem::Syntax
    );
    assert_eq!(
        validate(&[b' '; 2031], &LIMITS).unwrap_err().problem,
        Problem::TooLarge
    );
    assert_eq!(
        validate(ONE.as_bytes(), &[None, None]).unwrap_err().problem,
        Problem::OutsideEnvelope
    );
    let mut text = ONE.to_owned();

    for profile_index in 0..8 {
        text.push_str(&format!("[profile.p{profile_index}]\nhead_settle_ms=12\n"));
    }

    assert_eq!(
        validate(text.as_bytes(), &LIMITS).unwrap_err().problem,
        Problem::ProfileLimit
    );
}

#[test]
fn torn_updates_recover_exactly_one_semantically_validated_set() {
    let text = format!("{ONE}{TWO}");
    let old  = sealed(ONE, 1);
    let new  = sealed(&text, 2);

    for cut in 0..=SIZE {
        let mut interrupted = [0xff; SIZE];
        interrupted[..cut].copy_from_slice(&new[..cut]);
        let (generation, set) = settings::recover(&interrupted, &old, &LIMITS)
                                    .unwrap()
                                    .unwrap();
        assert_eq!(generation,                if cut == SIZE { 2 } else { 1 });
        assert_eq!(set.drives()[1].is_some(), cut == SIZE);
    }

    // A correct CRC cannot authorize stale or incompatible profile semantics.
    let mut bad = [0xff; SIZE];
    record::prepare(
        &mut bad,
        Store::Settings,
        3,
        ONE.replace("profile=bench", "profile=nope").as_bytes(),
    )
    .unwrap();
    bad[SIZE - 2..].fill(0);
    assert!(
        matches!(settings::recover(&old,&bad,&LIMITS),Err(RecoveryError::Invalid{generation:3,reason}) if reason.problem==Problem::MissingProfile)
    );
}

#[test]
fn diagnostic_topology_survives_commit_with_independent_cdc_recovery() {
    use mountweazle_core::{
        diagnostic_disk::Layout,
        diagnostic_fat::{Volume, Workspace},
        flash_service::State,
        native_usb::DiagnosticPort,
        settings::Diagnostics,
    };
    let original = sealed(ONE, 1);
    let enabled  = validate(ONE.as_bytes(), &LIMITS).unwrap();
    assert_eq!(enabled.diagnostics, Diagnostics::Letterless);

    for invalid in [
        "enabled=1",
        "enabled=true\nenabled=false",
        "auto_assign_drive_letter=yes",
    ] {
        let text = format!("{ONE}[diagnostics]\n{invalid}\n");
        assert!(validate(text.as_bytes(), &LIMITS).is_err());
    }

    let stored      = sealed(&format!("{ONE}[diagnostics]\nenabled=false\n"), 2);
    let (_, config) = settings::recover(&original, &stored, &LIMITS)
                          .unwrap()
                          .unwrap();
    let policy      = config.diagnostics;
    let attach      = |policy, cdc, recovery| {
        Layout::for_attach([1; 16], [2; 16], policy, cdc, recovery).unwrap()
    };
    assert!(attach(policy, true, false).is_none());
    assert!(attach(policy, false, false).is_some());
    let mut port = DiagnosticPort::default();
    assert_eq!(port.receive(2, b"RECOVER!\n", State::Idle), 9);
    assert!(!port.take_recovery_request());
    port.take_reply(0x83).unwrap();
    assert_eq!(port.receive(2, b"RECO", State::Idle), 4);
    assert!(!port.take_recovery_request());
    assert_eq!(port.receive(2, b"VER\r\n", State::Idle), 5);
    assert!(
        port.take_reply(0x83)
            .unwrap()
            .starts_with(b"diagnostics requested")
    );
    let restored = attach(policy, true, port.take_recovery_request()).unwrap();
    assert!(attach(policy, true, port.take_recovery_request()).is_none());
    let     auto_text = format!("{ONE}[diagnostics]\nauto_assign_drive_letter=true\n");
    let     auto      = validate(auto_text.as_bytes(), &LIMITS).unwrap().diagnostics;
    let mut workspace = Workspace::empty();
    let     volume    = Volume::new(b"status", b"active", &mut workspace).unwrap();
    let mut sector    = [0; 512];

    for (layout, flag) in [(restored, 0x80), (attach(auto, true, false).unwrap(), 0)] {
        layout.read(&volume, 2, &mut sector).unwrap();
        assert_eq!(sector[55], flag);
    }
}

#[test]
fn cancelled_cdc_bytes_cannot_request_recovery_after_reset() {
    use mountweazle_core::{flash_service::State, native_usb::DiagnosticIo};
    let mut io  = DiagnosticIo::default();
    let     old = io.arm_out().unwrap();
    assert_eq!(io.received(old, b"STATUS\n", State::Idle), Some(7));
    let (reply, _) = io.send().unwrap();
    let late       = io.arm_out().unwrap();
    io.begin_reset();
    assert!(!io.drain_reset(false));
    assert!(!io.sent(reply));
    assert!(io.arm_out().is_none());
    assert!(io.drain_reset(true));
    let current = io.arm_out().unwrap();
    assert_eq!(io.received(late, b"RECOVER\n", State::Idle),    None);
    assert_eq!(io.received(current, b"RECOVER\n", State::Idle), Some(8));
    let (ack, _) = io.send().unwrap();
    assert!(!io.sent(reply));
    assert!(!io.take_recovery_request());
    assert!(io.sent(ack));
    assert!(io.take_recovery_request());
    assert!(!io.take_recovery_request());
}

#[test]
fn asynchronous_settings_require_distinct_body_and_marker_completions() {
    use mountweazle_core::persistence::{Commit, Controller, Progress, replacement};
    let     candidate  = validate(ONE.as_bytes(), &LIMITS).unwrap();
    let     erased     = [0xff; SIZE];
    let mut image      = erased;
    let mut controller = Controller::default();
    let mut stale      = None;

    for fault in 0..9 {
        let     plan           =
            replacement([&erased; 2], None, &candidate, &LIMITS, &mut image).unwrap();
        let mut readback       = plan.prepared().to_vec();
        let     (mut tx, body) = Commit::begin(&mut controller, plan).unwrap();

        if let Some(old) = stale {
            assert_eq!(tx.observe(old, 0, Some(Ok(&readback))), Progress::Waiting);
        }

        stale = Some(body);
        assert_eq!(tx.observe(body, 0, None), Progress::Waiting);

        if fault == 0 {
            tx.cancel();
            assert!(!tx.drain_cancelled(false));
            assert_eq!(tx.observe(body, 0, Some(Ok(&readback))), Progress::Waiting);
            assert!(tx.drain_cancelled(true));
            continue;
        }

        if fault == 1 {
            readback[3] ^= 1;
        }

        let result = if fault == 2 {
            Err(())
        } else {
            Ok(readback.as_slice())
        };

        let step = tx.observe(body, usize::from(fault == 3), Some(result));

        if fault <= 3 {
            assert_eq!(step, Progress::Discarded);
            continue;
        }

        let Progress::ProgramMarker(marker) = step else {
            panic!("body readback");
        };
        stale = Some(marker);
        readback[SIZE - 2..].fill(0);
        assert_eq!(tx.observe(body, 0, Some(Ok(&readback))), Progress::Waiting);

        if fault == 4 {
            tx.cancel();
            assert_eq!(
                tx.observe(marker, 0, Some(Ok(&readback))),
                Progress::Waiting
            );
            assert!(tx.drain_cancelled(true));
            assert_eq!(
                settings::recover(&readback, &erased, &LIMITS)
                    .unwrap()
                    .unwrap()
                    .0,
                1
            );
            continue;
        }

        if fault == 5 {
            readback[SIZE - 1] = 0xff;
        }

        if fault == 6 {
            readback[0] ^= 1;
        }

        let observed = if fault == 7 {
            Err(())
        } else {
            Ok(readback.as_slice())
        };

        assert_eq!(
            tx.observe(marker, 0, Some(observed)),
            if fault == 8 {
                Progress::Verified
            } else {
                Progress::Discarded
            }
        );
        assert_eq!(
            tx.observe(marker, 0, Some(Ok(&readback))),
            Progress::Waiting
        );
    }
}

#[test]
fn diagnostic_reset_cannot_authorize_a_settings_marker_on_the_same_controller() {
    use mountweazle_core::{
        diagnostic_fat::{Volume, Workspace},
        diagnostic_store::{self, Bank},
        persistence::{self, Commit, Controller, Progress},
        record::{MARKER_BYTES, PAGE_BYTES},
    };
    let mut controller       = Controller::default();
    let mut workspace        = Workspace::empty();
    let     volume           = Volume::new(b"status", b"active", &mut workspace).unwrap();
    let     erased    : Bank = [[0xff; PAGE_BYTES]; 3];
    let mut image            = erased;
    let mut readback         = erased;

    let delayed = {
        let plan           =
            diagnostic_store::replacement(&volume, [&erased; 2], None, &mut image).unwrap();
        let (mut tx, body) = Commit::begin(&mut controller, plan).unwrap();
        readback
            .as_flattened_mut()
            .copy_from_slice(tx.plan().prepared());
        let Progress::ProgramMarker(marker) =
            tx.observe(body, 0, Some(Ok(readback.as_flattened())))
        else {
            panic!("expected marker")
        };
        tx.cancel();
        assert!(!tx.drain_cancelled(false));
        readback[2][PAGE_BYTES - MARKER_BYTES..].fill(0);
        assert!(tx.drain_cancelled(true));
        tx.cancel(); // A second cancellation after drain must leave the controller reusable.
        marker
    };

    // A late physical marker is discoverable, but it cannot acknowledge
    // the cancelled USB transaction or the next operation on slot zero.
    assert_eq!(
        diagnostic_store::newest([&readback, &erased]),
        Ok(Some((0, 1)))
    );
    let     candidate      = validate(ONE.as_bytes(), &LIMITS).unwrap();
    let mut slot           = [0xff; SIZE];
    let     plan           =
        persistence::replacement([&[0xff; SIZE]; 2], None, &candidate, &LIMITS, &mut slot).unwrap();
    let     (mut tx, body) = Commit::begin(&mut controller, plan).unwrap();
    let mut bytes          = tx.plan().prepared().to_vec();
    assert_eq!(tx.observe(delayed, 0, Some(Ok(&bytes))), Progress::Waiting);
    let Progress::ProgramMarker(marker) = tx.observe(body, 0, Some(Ok(&bytes))) else {
        panic!("expected settings marker")
    };
    bytes[SIZE - MARKER_BYTES..].fill(0);
    assert_eq!(tx.observe(delayed, 0, Some(Ok(&bytes))), Progress::Waiting);
    assert_eq!(tx.observe(marker, 0, Some(Ok(&bytes))),  Progress::Verified);
}

mod diagnostic_attach {
    use super::*;
    use mountweazle_core::{
        composite::{AttachError, Composite, DiagnosticAttachment, Drained, Idle, Reply},
        diagnostic_disk::DISK_SECTORS,
        diagnostic_fat::{Volume, Workspace},
        flash_service::State,
        native_usb::{CDC_ONLY_CONFIG, DIAGNOSTIC_CONFIG},
        persistence,
        transport::Transport,
    };

    const DISK   : [u8; 16] = [1; 16];
    const PART   : [u8; 16] = [2; 16];
    const GET_MAX: [u8; 8]  = [0xa1, 0xfe, 0, 0, 2, 0, 1, 0];
    const DISABLE: &str     = "[diagnostics]\nenabled=false\nauto_assign_drive_letter=true\n";
    const AUTO   : &str     = "[diagnostics]\nauto_assign_drive_letter=true\n";
    type  Slot              = [u8; SIZE];

    fn plan(owner: &Composite, first: &Slot, second: &Slot) -> DiagnosticAttachment {
        owner
            .plan_diagnostics([first, second], &LIMITS, DISK, PART)
            .unwrap()
    }

    fn check_layout(plan: &DiagnosticAttachment, letterless: bool) {
        assert_eq!(plan.descriptor(), DIAGNOSTIC_CONFIG);
        let mut workspace = Workspace::empty();
        let     volume    = Volume::new(b"status", b"", &mut workspace).unwrap();
        let mut sector    = [0; 512];

        for header in [1, DISK_SECTORS - 1] {
            let layout = plan.layout().unwrap();
            layout.read(&volume, header, &mut sector).unwrap();
            let table = u32::from_le_bytes(sector[72..76].try_into().unwrap());
            layout.read(&volume, table, &mut sector).unwrap();
            assert_eq!(sector[16..32], PART);
            assert_eq!(
                u64::from_le_bytes(sector[48..56].try_into().unwrap()),
                u64::from(letterless) << 63
            );
        }
    }

    fn reset(owner: &mut Composite, transport: &mut Transport) {
        owner.bus_reset();
        let mut idle = Idle {
            ep0       : true,
            bulk_out  : true,
            bulk_in   : true,
            storage   : true,
            cdc_out   : true,
            cdc_in    : false,
            cdc_notify: true,
        };
        assert_eq!(owner.drain(transport, idle), None);
        idle.cdc_in = true;
        assert_eq!(owner.drain(transport, idle), Some(Drained::Unconfigured));
    }

    #[test]
    fn disabled_has_no_storage_and_only_acknowledged_recovery_survives_drain() {
        let     old       = sealed(ONE, 1);
        let     disabled  = sealed(&format!("{ONE}{DISABLE}"), 2);
        let mut owner     = Composite::default();
        let mut transport = Transport::default();
        let     hidden    = plan(&owner, &old, &disabled);
        assert_eq!(hidden.generation, Ok(Some(2)));
        assert!(hidden.layout().is_none());
        assert_eq!(hidden.descriptor(),         CDC_ONLY_CONFIG);
        assert_eq!(CDC_ONLY_CONFIG[2] as usize, CDC_ONLY_CONFIG.len());
        assert_eq!(CDC_ONLY_CONFIG[4],          2);
        assert_eq!(
            &CDC_ONLY_CONFIG[5..],
            &DIAGNOSTIC_CONFIG[5..CDC_ONLY_CONFIG.len()]
        );

        for ack in [false, true] {
            let current = plan(&owner, &old, &disabled);
            assert!(owner.configure_diagnostics(&current));
            assert!(!owner.configure_diagnostics(&hidden));
            assert!(matches!(
                owner.plan_diagnostics([&old, &disabled], &LIMITS, DISK, PART),
                Err(AttachError::Busy)
            ));
            assert_eq!(owner.setup(GET_MAX),                        Reply::Stall);
            assert_eq!(owner.setup([0x21, 0xff, 0, 0, 2, 0, 0, 0]), Reply::Stall);
            assert!(owner.bulk().is_none());
            assert!(owner.command(&mut transport, &[0; 31]).is_err());
            let port = owner.diagnostics().unwrap();

            for fragment in [b"rEc".as_slice(), b"OvEr\r\n"] {
                let input = port.arm_out().unwrap();
                assert_eq!(
                    port.received(input, fragment, State::Idle),
                    Some(fragment.len())
                );
            }

            let (ticket, reply) = port.send().unwrap();
            assert!(reply.starts_with(b"diagnostics requested"));

            if ack {
                assert!(port.sent(ticket));
            }

            assert_eq!(owner.setup(GET_MAX), Reply::Stall);
            reset(&mut owner, &mut transport);
            assert_eq!(plan(&owner, &old, &disabled).recovered(), ack);
        }

        assert!(!owner.configure_diagnostics(&hidden));
        assert!(matches!(
            owner.plan_diagnostics([&old, &disabled], &LIMITS, DISK, DISK),
            Err(AttachError::InvalidIdentity)
        ));
        reset(&mut owner, &mut transport);
        let rescue = plan(&owner, &old, &disabled);
        assert!(rescue.recovered());
        check_layout(&rescue, true);
        assert!(owner.configure_diagnostics(&rescue));
        assert_eq!(owner.setup(GET_MAX), Reply::MaxLun(0));
        reset(&mut owner, &mut transport);
        assert!(!owner.configure_diagnostics(&rescue));
        assert!(plan(&owner, &old, &disabled).layout().is_none());
    }

    #[test]
    fn schema_two_selects_the_same_usb_layout_after_restart() {
        let older = sealed(ONE, 1);
        let base  = ONE.replace("schema_version=1", "schema_version=2");

        for (setting, letterless) in [
            ("",                      Some(true)),
            ("visibility=Letterless", Some(true)),
            ("visibility=AutoLetter", Some(false)),
            ("visibility=Disabled",   None),
        ] {
            let current    = sealed(&format!("{base}[diagnostics]\n{setting}\n"), 2);
            let attachment = plan(&Composite::default(), &older, &current);
            assert_eq!(attachment.generation, Ok(Some(2)));

            match letterless {
                Some(flag) => check_layout(&attachment, flag),

                None => {
                    assert_eq!(attachment.descriptor(), CDC_ONLY_CONFIG);
                    assert!(attachment.layout().is_none());
                }
            }
        }
    }

    #[test]
    fn recovered_policy_is_atomic_at_every_program_boundary() {
        let owner    = Composite::default();
        let erased   = [0xff; SIZE];
        let defaults = plan(&owner, &erased, &erased);
        assert_eq!(defaults.generation, Ok(None));
        check_layout(&defaults, true);
        let mut prior = sealed(ONE, 1);

        for (generation, policy) in [(1, AUTO), (2, DISABLE), (3, "")] {
            let     text      = format!("{ONE}{policy}");
            let     candidate = validate(text.as_bytes(), &LIMITS).unwrap();
            let mut image     = [0; SIZE];
            let     write     = persistence::replacement(
                                    [&prior, &erased],
                                    Some(generation),
                                    &candidate,
                                    &LIMITS,
                                    &mut image,
                                )
                                .unwrap();
            let mut next      = erased;

            for end in (0..=SIZE - record::MARKER_BYTES).step_by(2) {
                next[..end].copy_from_slice(&write.prepared()[..end]);
                let frozen = plan(&owner, &prior, &next);
                assert_eq!(frozen.generation, Ok(Some(generation)));

                if generation == 3 {
                    assert!(frozen.layout().is_none());
                } else {
                    check_layout(&frozen, generation == 1);
                }
            }

            write.verify_before_marker(&next).unwrap();
            next[SIZE - record::MARKER_BYTES..].fill(0);
            write.verify_after_marker(&next).unwrap();
            let cold = plan(&Composite::default(), &next, &prior);
            assert_eq!(cold.generation, Ok(Some(generation + 1)));

            if policy == DISABLE {
                assert!(cold.layout().is_none());
            } else {
                check_layout(&cold, policy != AUTO);
            }

            prior = next;
        }

        let conflict = sealed(&format!("{ONE}{DISABLE}"), 4);
        let failed   = plan(&owner, &prior, &conflict);
        assert_eq!(
            failed.generation,
            Err(RecoveryError::Envelope(record::Error::Conflict))
        );
        check_layout(&failed, true);
    }
}

#[test]
fn presentation_is_optional_and_scoped_to_a_logical_drive() {
    use settings::Presentation;
    let original = sealed(ONE, 1);
    let upgraded = sealed(
                       &ONE.replace("[drive_a]", "[drive_a]\npresentation=gEnErIc"),
                       2,
                   );

    for (slot, expected) in [
        (&original, Presentation::Floppy),
        (&upgraded, Presentation::Generic),
    ] {
        let (_, active) = settings::recover(slot, &[0xff; SIZE], &LIMITS)
                              .unwrap()
                              .unwrap();
        assert_eq!(active.drives()[0].unwrap().presentation, expected);
    }

    for (section, field, problem) in [
        ("drive_a", "presentation=Disk", Problem::InvalidValue),
        (
            "drive_a",
            "presentation=Auto\npresentation=Floppy",
            Problem::Duplicate,
        ),
        ("profile.bench", "presentation=Auto",    Problem::Unsupported),
        ("system",        "presentation=Generic", Problem::Unsupported),
    ] {
        let header = format!("[{section}]");
        let text   = ONE.replace(&header, &format!("{header}\n{field}"));
        assert_eq!(
            validate(text.as_bytes(), &LIMITS).unwrap_err().problem,
            problem
        );
    }
}

#[test]
fn transparent_presentation_is_frozen_until_reattach_but_capacity_is_current() {
    use mountweazle_core::{
        bot::{Command, HostTransfer},
        scsi::{DriveAttachment, Medium::*, Operation, REPLY_BYTES, Sense},
    };
    let     text                        =
        format!("{ONE}{TWO}")
            .replace("[drive_a]", "[drive_a]\npresentation=Floppy")
            .replace("[drive_b]", "[drive_b]\npresentation=aUtO");
    let     candidate                   = validate(text.as_bytes(), &LIMITS).unwrap();
    let     [Some(first), Some(second)] = candidate.drives() else {
        panic!("expected both drives")
    };
    let mut reply                       = [0xff; REPLY_BYTES];
    let     formats                     = Command {
        tag     : [0; 4],
        transfer: HostTransfer::In(12),
        lun     : 1,
        cdb     : &[0x23, 0, 0, 0, 0, 0, 0, 0, 12, 0],
    };
    let capacity = Command {
        transfer: HostTransfer::In(8),
        cdb     : &[0x25, 0x20, 0, 0, 0, 0, 0, 0, 0, 0],
        ..formats
    };
    let sense = Sense::default();
    assert!(DriveAttachment::attach(first, Some(Diagnostic)).is_none());
    let generic = settings::Drive {
        presentation: settings::Presentation::Generic,
        ..*first
    };

    for drive in [
        DriveAttachment::attach(&generic, Some(Synthetic1440)).unwrap(),
        DriveAttachment::attach(second, Some(Synthetic360)).unwrap(),
        DriveAttachment::attach(second, Some(Synthetic2880)).unwrap(),
    ] {
        for medium in [Synthetic360, Synthetic1200, Synthetic2880] {
            assert!(matches!(
                drive.prepare(&formats, sense, medium, &mut reply),
                Err(Sense::BAD_OPCODE)
            ));
            assert_eq!(reply, [0; REPLY_BYTES]);
            assert!(matches!(
                drive.prepare(&capacity, sense, medium, &mut reply),
                Ok(Operation::Reply(8))
            ));
            assert_eq!(reply[..4], (medium.blocks() - 1).to_be_bytes());
        }
    }

    for drive in [
        DriveAttachment::attach(first, Some(Synthetic360)).unwrap(),
        DriveAttachment::attach(second, None).unwrap(),
        DriveAttachment::attach(second, Some(Synthetic1200)).unwrap(),
    ] {
        for medium in [
            Synthetic360,
            Synthetic720,
            Synthetic1200,
            Synthetic1440,
            Synthetic2880,
        ] {
            assert!(matches!(
                drive.prepare(&formats, sense, medium, &mut reply),
                Ok(Operation::Reply(12))
            ));
            assert_eq!(reply[4..8],  medium.blocks().to_be_bytes());
            assert_eq!(reply[8..12], [2, 0, 2, 0]);
        }

        assert!(matches!(
            drive.prepare(&formats, sense, Scratch, &mut reply),
            Err(Sense::BAD_FIELD)
        ));
        let malformed = Command {
            transfer: HostTransfer::In(12),
            cdb     : &[0x23, 1, 0, 0, 0, 0, 0, 0, 12, 0],
            ..formats
        };
        assert!(matches!(
            drive.prepare(&malformed, sense, Synthetic720, &mut reply),
            Err(Sense::BAD_FIELD)
        ));
        let short = Command {
            transfer: HostTransfer::In(4),
            cdb     : &[0x23, 0, 0, 0, 0, 0, 0, 0, 4, 0],
            ..formats
        };
        assert!(matches!(
            drive.prepare(&short, sense, Synthetic720, &mut reply),
            Ok(Operation::Reply(4))
        ));
        assert_eq!(reply[..4], [0, 0, 0, 8]);
    }
}

#[test]
fn horizontal_padding_preserves_section_and_comment_rules() {
    let padded = format!(
        " \t; settings\n\t# test\n \t \n{}",
        ONE.lines()
            .map(|line| format!(" \t{line}\t \r\n"))
            .collect::<String>()
    );
    assert_eq!(
        validate(padded.as_bytes(), &LIMITS).unwrap().drives(),
        validate(ONE.as_bytes(), &LIMITS).unwrap().drives()
    );

    for field in ["presentation=", "presentation=generic extra"] {
        let text = ONE.replace("[drive_a]", &format!("[drive_a]\n{field}"));
        assert_eq!(
            validate(text.as_bytes(), &LIMITS).unwrap_err().problem,
            Problem::InvalidValue
        );
    }
}

#[test]
fn shared_subclass_survives_settings_recovery() {
    use settings::FloppySubclass::{Scsi, Ufi};
    assert_eq!(
        validate(ONE.as_bytes(), &LIMITS).unwrap().floppy_subclass(),
        Scsi
    );

    for (value, expected) in [("sCsI", Scsi), ("Ufi", Ufi)] {
        let text       = format!("{ONE}[usb]\nfloppy_subclass={value}\n");
        let slot       = sealed(&text, 7);
        let (_, saved) = settings::recover(&slot, &[0xff; SIZE], &LIMITS)
                             .unwrap()
                             .unwrap();
        assert_eq!(saved.floppy_subclass(), expected);
        let duplicate = format!("{text}floppy_subclass=SCSI\n");
        assert_eq!(
            validate(duplicate.as_bytes(), &LIMITS).unwrap_err().problem,
            Problem::Duplicate
        );
    }

    for (section, key, value, problem) in [
        ("usb",     "floppy_subclass", "BOT",       Problem::InvalidValue),
        ("usb",     "floppy_subclass", "SFF-8070i", Problem::InvalidValue),
        ("usb",     "transport",       "CBI",       Problem::Unsupported),
        ("drive_a", "floppy_subclass", "UFI",       Problem::Unsupported),
    ] {
        let text = format!("{ONE}[{section}]\n{key}={value}\n");
        assert_eq!(
            validate(text.as_bytes(), &LIMITS).unwrap_err().problem,
            problem
        );
    }
}

#[test]
fn subclass_field_accepts_horizontal_spacing() {
    let config = format!("{ONE}[usb]\n floppy_subclass \t=\t UFI \t\n");
    assert_eq!(
        validate(config.as_bytes(), &LIMITS)
            .unwrap()
            .floppy_subclass(),
        settings::FloppySubclass::Ufi
    );
}

#[test]
fn reject_incompatible_policy_before_persistence() {
    for policy in ["Auto", "Generic"] {
        let drive  = ONE.replace(
                         "physical_unit=0",
                         &format!("physical_unit=0\npresentation={policy}"),
                     );
        let config = format!("{drive}[usb]\nfloppy_subclass=UFI\n");
        assert_eq!(
            validate(config.as_bytes(), &LIMITS).unwrap_err().problem,
            Problem::Unsupported
        );
    }

    for field in ["floppy_subclass\u{a0}=UFI", "floppy_subclass=\u{a0}UFI"] {
        assert!(validate(format!("{ONE}[usb]\n{field}\n").as_bytes(), &LIMITS).is_err());
    }
}

/// A torn commit must never combine a new command set with the old
/// diagnostic policy. A recovery attachment cannot rewrite either slot.
#[test]
fn split_attachment_uses_one_generation_at_every_interruption() {
    use mountweazle_core::{
        composite::{Drained, Idle, Reply},
        flash_service::State,
        foreground::ConsoleOwner,
        split_usb::DiagnosticIdle,
        split_usb::{Attachment, DIAGNOSTICS, FLOPPY, SPLIT_PMA_BYTES, Split},
    };
    let old     = sealed(ONE, 1);
    let next    = sealed(
                      &format!("{ONE}[usb]\nfloppy_subclass=UFI\n[diagnostics]\nenabled=false\n"),
                      2,
                  );
    let maximum = |interface| [0xa1, 0xfe, 0, 0, interface, 0, 1, 0];

    for cut in 0..=SIZE {
        let mut partial = [0xff; SIZE];
        partial[..cut].copy_from_slice(&next[..cut]);
        let (generation, settings) = settings::recover(&old, &partial, &LIMITS).unwrap().unwrap();
        let committed              = cut == SIZE;
        assert_eq!(generation, if committed { 2 } else { 1 });
        let mut owner = Split::default();

        for recovery in [false, true] {
            if recovery {
                let port  = owner.console().unwrap();
                let input = port.arm_out().unwrap();
                assert_eq!(port.received(input, b"RECOVER\n", State::Idle), Some(8));
                let (ticket, _) = port.send().unwrap();
                assert!(port.sent(ticket));
                owner.bus_reset();
                let idle = Idle {
                    ep0       : true,
                    bulk_in   : true,
                    bulk_out  : true,
                    storage   : true,
                    cdc_in    : true,
                    cdc_out   : true,
                    cdc_notify: true,
                };
                let extra = DiagnosticIdle {
                    input  : true,
                    output : true,
                    storage: true,
                };
                assert_eq!(
                    owner.drain_primary(idle, extra),
                    Some(Drained::Unconfigured)
                );
                assert!(owner.recovery_due());
            }

            let plan    =  Attachment::plan(
                               &settings,
                               [None; 2],
                               [1; 16],
                               [2; 16],
                               recovery,
                               SPLIT_PMA_BYTES,
                           )
                           .unwrap();
            let enabled = !committed || recovery;
            assert_eq!(plan.layout().is_some(), enabled);
            let mut remaining = plan.descriptor();
            let mut storage   = Vec::new();

            while !remaining.is_empty() {
                let (item, rest) = remaining.split_at(usize::from(remaining[0]));

                if item[1] == 4 && item[5] == 8 {
                    storage.push((item[2], item[6]));
                }

                remaining = rest;
            }

            let mut expected = vec![(FLOPPY, if committed { 4 } else { 6 })];

            if enabled {
                expected.push((DIAGNOSTICS, 6));
            }

            assert_eq!(storage, expected);

            if recovery {
                assert!(!Split::default().configure(&plan));
            }

            assert!(owner.configure(&plan));
            assert_eq!(owner.setup(maximum(FLOPPY)), Reply::MaxLun(0));
            assert_eq!(
                owner.setup(maximum(DIAGNOSTICS)),
                if enabled {
                    Reply::MaxLun(0)
                } else {
                    Reply::Stall
                }
            );
        }
    }
}

#[test]
fn dense_settings_keep_exact_bytes_and_report_the_original_line() {
    let     prefix    = format!("# café\r\n{ONE}");
    let     text      = format!(
        "{prefix}{}",
        "\n".repeat(record::MAX_PAYLOAD - prefix.len())
    );
    let     candidate = validate(text.as_bytes(), &LIMITS).unwrap();
    let mut slot      = [0xff; record::PAGE_BYTES];
    candidate.prepare(&mut slot, 1).unwrap();
    slot[record::PAGE_BYTES - 2..].fill(0);
    assert_eq!(
        record::inspect(&slot, Store::Settings)
            .unwrap()
            .unwrap()
            .payload,
        text.as_bytes()
    );

    let invalid = text[..text.len() - 1].to_owned() + "\r";
    assert_eq!(
        validate(invalid.as_bytes(), &LIMITS).unwrap_err().line,
        text.lines().count()
    );
    assert_eq!(validate(b"#\xff\n", &LIMITS).unwrap_err().line, 0);
    assert!(validate(ONE.trim_end().as_bytes(), &LIMITS).is_ok());
}

#[test]
fn first_recovery_requires_an_uncommitted_prefix_and_an_erased_spare() {
    use mountweazle_core::{persistence::Error, settings_writer::Writer};
    use std::num::NonZeroU32;

    let     blank     = [0xff; record::PAGE_BYTES];
    let mut body      = blank;
    let     candidate = ONE.as_bytes();
    validate(candidate, &LIMITS)
        .unwrap()
        .prepare(&mut body, 1)
        .unwrap();
    let mut scratch = blank;
    let mut source  = blank;

    for cut in (2..=body.len() - 2).step_by(2) {
        source[..cut].copy_from_slice(&body[..cut]);
        let mut writer             = Writer::new(&mut scratch, NonZeroU32::MIN);
        let     slots : [&[u8]; 2] = [&source, &blank];
        writer
            .prepare_first_recovery(slots, candidate, &LIMITS)
            .unwrap();
        assert!(writer.reserved());
        assert_eq!(
            writer.prepare_first_recovery(slots, candidate, &LIMITS),
            Err(Error::Busy)
        );
    }

    let mut writer  = Writer::new(&mut scratch, NonZeroU32::MIN);
    let mut recover = |first: &[u8], spare: &[u8], bytes: &[u8]| {
        let result = writer.prepare_first_recovery([first, spare], bytes, &LIMITS);
        assert!(!writer.reserved());
        result
    };
    assert_eq!(recover(&body[1..], &blank, candidate), Err(Error::Size));
    assert_eq!(recover(&body, &blank[1..], candidate), Err(Error::Size));
    assert_eq!(recover(&blank, &blank, candidate),     Err(Error::Empty));
    assert!(matches!(
        recover(&body, &blank, b"invalid"),
        Err(Error::Candidate(_))
    ));
    let mut oversized = candidate.to_vec();
    oversized.resize(blank.len(), b' ');
    assert!(matches!(
        recover(&body, &blank, &oversized),
        Err(Error::Candidate(_))
    ));
    source    = blank;
    source[0] = body[0];
    assert_eq!(recover(&source, &blank, candidate), Err(Error::Damaged));
    source = body;
    source[0] ^= 1;
    assert_eq!(recover(&source, &blank, candidate), Err(Error::Damaged));
    let last = source.len() - 1;
    source       = body;
    source[last] = 0;
    assert_eq!(recover(&source, &blank, candidate), Err(Error::Damaged));
    assert_eq!(recover(&body, &source, candidate),  Err(Error::Damaged));
    source[last - 1] = 0;
    assert_eq!(recover(&source, &blank, candidate), Err(Error::Damaged));
}

#[test]
fn post_seek_is_local_strict_and_survives_migration() {
    use settings::{PostSeek, Schema};
    let     source   = format!("{ONE}{TWO}").replace(
                           "instance_id=test-b",
                           "instance_id=test-b\npost_seek=dIsAbLeD",
                       );
    let mut scratch  = [0; 512];
    let     migrated = settings::migrate(&source, Schema::Two, &LIMITS, &mut scratch).unwrap();

    for bytes in [source.as_bytes(), migrated] {
        let candidate       = validate(bytes, &LIMITS).unwrap();
        let [first, second] = candidate.drives();
        assert_eq!(first.unwrap().post_seek,  PostSeek::Classic);
        assert_eq!(second.unwrap().post_seek, PostSeek::Disabled);
    }

    for (value, problem) in [
        ("fast",                       Problem::InvalidValue),
        ("Classic\npost_seek=Minimal", Problem::Duplicate),
    ] {
        let bad = source.replace("dIsAbLeD", value);
        assert_eq!(
            validate(bad.as_bytes(), &LIMITS).unwrap_err().problem,
            problem
        );
    }
}

#[test]
fn drive_fields_split_only_at_the_first_ascii_equals() {
    let base            = format!("{ONE}{TWO}");
    let with_policy     = |field: &str| base.replace("[drive_a]", &format!("[drive_a]\n{field}"));
    let padded          = with_policy("\tpost_seek \t= Minimal\t");
    let parsed          = validate(padded.as_bytes(), &LIMITS).unwrap();
    let [first, second] = parsed.drives();
    assert_eq!(first.unwrap().post_seek,  settings::PostSeek::Minimal);
    assert_eq!(second.unwrap().post_seek, settings::PostSeek::Classic);

    for (field, expected) in [
        ("post_seek",                 Problem::Syntax),
        ("post_seek=Classic=Minimal", Problem::InvalidValue),
        ("post_seek=Clássic",         Problem::InvalidValue),
        ("post_seek＝Minimal",         Problem::Syntax),
    ] {
        let invalid = with_policy(field);
        let error   = validate(invalid.as_bytes(), &LIMITS).unwrap_err();
        assert_eq!((error.line, error.problem), (4, expected));
    }
}
