// SPDX-License-Identifier: MIT
//! Host-only split bridge. Supply completed packets and ACKs explicitly.
use super::{
    ARM, CLEAR_DATA0, HALT, RX_CAPACITY,
    foreground::{Bank, Pma, Snapshot, service},
    split_banks::{Image, plan, receive, stage},
};
use mountweazle_core::{
    backup_identity::Role,
    bulk_io::Channel,
    completion::Ticket,
    composite::{Drained, Reply},
    events::Kind,
    foreground::{Error, Stopped},
    journal_pools::JournalPools,
    record::PAGE_BYTES,
    scsi::{Medium, REPLY_BYTES, Sense},
    settings::validate,
    split_usb::{Attachment, DIAGNOSTICS, DiagnosticIdle, FLOPPY, SPLIT_PMA_BYTES, Split},
    telemetry::ControllerLog,
    transport::{Phase, Transport},
};
use std::num::NonZeroU32;

// Independent offsets in the simulated register image.
const PRIMARY_IN   : usize = 336;
const PRIMARY_OUT  : usize = 400;
const SECOND_IN    : usize = 464;
const SECOND_OUT   : usize = 528;
const PRIMARY_NAK  : u16   =   0x24;
const SECOND_NAK   : u16   =   0x26;
const SECOND_RX_NAK: u16   = 0x2007;
const INQUIRY_BYTES: usize = 36;

fn fixture(subclass: &str) -> (Split, Image) {
    let     config     = format!(
        "[system]\nschema_version=1\n[profile.test]\nhead_settle_ms=12\n[drive_a]\nphysical_unit=0\ninstance_id=a\nprofile=test\n[usb]\nfloppy_subclass={subclass}\n"
    );
    let     config     = validate(config.as_bytes(), &[Some(8..=20), None]).unwrap();
    let     attachment =
        Attachment::plan(&config, [None; 2], [1; 16], [2; 16], false, SPLIT_PMA_BYTES).unwrap();
    let mut owner      = Split::default();
    assert!(owner.configure(&attachment));
    let mut words = [0; SPLIT_PMA_BYTES / 2];

    for (slot, offset) in [
        ( 0,  64),
        ( 2, 128),
        ( 4, 192),
        (10, 208),
        (12, 272),
        (16, PRIMARY_IN),
        (22, PRIMARY_OUT),
        (24, SECOND_IN),
        (30, SECOND_OUT),
    ] {
        words[slot] = offset as u32;
    }

    words[11] = RX_CAPACITY;
    (owner, words)
}

fn inject(words: &mut Image, offset: usize, count: usize, data: &[u8]) {
    for (index, pair) in data.chunks(2).enumerate() {
        words[offset / 2 + index] =
            u32::from(pair[0]) | (u32::from(*pair.get(1).unwrap_or(&0)) << 8);
    }

    words[count] = RX_CAPACITY | data.len() as u32;
}

fn payload(words: &Image, offset: usize, count: usize) -> Vec<u8> {
    words[offset / 2..]
        .iter()
        .flat_map(|word| (*word as u16).to_le_bytes())
        .take(words[count] as usize)
        .collect()
}

fn inquiry(owner: &mut Split, words: &mut Image, interface: u8, width: u8) -> [u8; REPLY_BYTES] {
    let mut wrapper = [0; 31];
    wrapper[..4].copy_from_slice(b"USBC");
    wrapper[4]  = interface;
    wrapper[8]  = INQUIRY_BYTES as u8;
    wrapper[12] = 0x80;
    wrapper[14] = width;
    wrapper[15] = 0x12;
    wrapper[19] = INQUIRY_BYTES as u8;

    let (packet, length) = if interface == FLOPPY {
        inject(words, PRIMARY_OUT, 23, &wrapper);
        let (channel, transport) = owner.floppy_io().unwrap();
        receive(words, 0x2005, channel, transport).unwrap()
    } else {
        inject(words, SECOND_OUT, 31, &wrapper);
        let (channel, transport) = owner.diagnostic_io().unwrap();
        receive(words, SECOND_RX_NAK, channel, transport).unwrap()
    };

    let mut reply             = [0; REPLY_BYTES];
    let     (role, operation) = owner
                                    .prepare(
                                        interface,
                                        &packet[..length],
                                        [Medium::Synthetic1440, Medium::Synthetic720],
                                        [Sense::default(); 3],
                                        &mut reply,
                                    )
                                    .unwrap();

    let transport = if interface == FLOPPY {
        assert_eq!(role, Role::DriveA);
        owner.floppy_io().unwrap().1
    } else {
        assert_eq!(role, Role::Diagnostics);
        owner.diagnostic_io().unwrap().1
    };

    transport.plan(operation.unwrap().transfer()).unwrap();
    reply
}

fn send<const TX: u8, const RX: u8>(
    words   : &mut Image,
    register: u16,
    io      : (&mut Channel<TX, RX>, &mut Transport),
    data    : &[u8],
) -> Ticket<TX> {
    let (channel, transport) = io;
    let ticket               = channel.queue_in(transport, data).unwrap();
    assert_eq!(
        stage(words, register, channel, ticket).unwrap(),
        0x8080 | (register ^ 0x30)
    );
    ticket
}

fn complete<const TX: u8, const RX: u8>(
    words    : &mut Image,
    register : u16,
    io       : (&mut Channel<TX, RX>, &mut Transport),
    data     : Ticket<TX>,
    interface: u8,
) {
    let (channel, transport) = io;
    assert_eq!(
        channel.sent(transport, data, true).unwrap(),
        Some(INQUIRY_BYTES)
    );
    transport.finish(true).unwrap();
    let status = send(words, register, (channel, transport), &[]);

    let (offset, count) = if interface == FLOPPY {
        (PRIMARY_IN, 17)
    } else {
        (SECOND_IN, 25)
    };

    let mut expected = *b"USBS\0\0\0\0\0\0\0\0\0";
    expected[4] = interface;
    assert_eq!(payload(words, offset, count), expected);
    channel.sent(transport, status, true).unwrap();
    assert_eq!(transport.phase(), Phase::AwaitCommand);
}

#[test]
fn both_interfaces_progress_with_console_traffic() {
    for (subclass, width) in [("SCSI", 6), ("UFI", 12)] {
        let     (mut owner, mut words) = fixture(subclass);
        let     pools                  =
            JournalPools::<2, 4, 8, PAGE_BYTES>::new(NonZeroU32::new(3).unwrap(), 1).unwrap();
        let mut log                    = ControllerLog::new(42, pools);
        let mut rx                     = None;
        let mut tx                     = None;

        // Give each channel one opportunity per phase, even with CDC always ready.
        for round in 0..32 {
            let floppy = inquiry(&mut owner, &mut words, FLOPPY, width);
            let diag   = inquiry(&mut owner, &mut words, DIAGNOSTICS, 6);
            assert_eq!(&diag[16..30], b"DIAGNOSTIC RAM");
            assert_ne!(&floppy[16..30], &diag[16..30]);
            let first  = send(
                             &mut words,
                             PRIMARY_NAK,
                             owner.floppy_io().unwrap(),
                             &floppy[..INQUIRY_BYTES],
                         );
            let second = send(
                             &mut words,
                             SECOND_NAK,
                             owner.diagnostic_io().unwrap(),
                             &diag[..INQUIRY_BYTES],
                         );
            inject(&mut words, 208, 11, b"STATUS\n");
            let snapshot = Snapshot {
                rx: Some(Bank {
                    register: 0x2002,
                    state   : rx.map_or(Stopped::Idle, Stopped::Complete),
                }),
                tx: Some(Bank {
                    register: 0x23,
                    state   : tx.map_or(Stopped::Idle, Stopped::Complete),
                }),
            };
            let prefix: &mut Pma = words.first_chunk_mut().unwrap();
            let plans            = service(&mut owner, &mut log, round, prefix, snapshot).unwrap();
            rx = Some(plans.rx.unwrap().0);
            tx = plans.tx.map(|plan| plan.0);

            if round > 0 {
                assert!(tx.is_some());

                if round == 1 {
                    assert_eq!(payload(&words, 272, 13), b"journal idle\r\n");
                    log.emit(Kind::UsbConfigured);
                } else {
                    assert_eq!(payload(&words, 272, 13), b"journal pending\r\n");
                }
            }

            assert_eq!(payload(&words, PRIMARY_IN, 17), floppy[..INQUIRY_BYTES]);
            assert_eq!(payload(&words, SECOND_IN, 25),  diag[..INQUIRY_BYTES]);
            complete(
                &mut words,
                SECOND_NAK,
                owner.diagnostic_io().unwrap(),
                second,
                DIAGNOSTICS,
            );
            complete(
                &mut words,
                PRIMARY_NAK,
                owner.floppy_io().unwrap(),
                first,
                FLOPPY,
            );
        }
    }
}

#[test]
fn diagnostic_reset_rejects_late_ticket_without_disturbing_floppy() {
    let (mut owner, mut words) = fixture("SCSI");
    let floppy                 = inquiry(&mut owner, &mut words, FLOPPY, 6);
    let diag                   = inquiry(&mut owner, &mut words, DIAGNOSTICS, 6);
    let first                  = send(
                                     &mut words,
                                     PRIMARY_NAK,
                                     owner.floppy_io().unwrap(),
                                     &floppy[..INQUIRY_BYTES],
                                 );
    let stale                  = send(
                                     &mut words,
                                     SECOND_NAK,
                                     owner.diagnostic_io().unwrap(),
                                     &diag[..INQUIRY_BYTES],
                                 );
    let reset                  = [0x21, 0xff, 0, 0, DIAGNOSTICS, 0, 0, 0];
    assert_eq!(owner.setup(reset), Reply::CancelStorage);
    assert!(owner.diagnostic_io().is_none());
    assert_eq!(owner.drain_diagnostics(Default::default()), None);
    complete(
        &mut words,
        PRIMARY_NAK,
        owner.floppy_io().unwrap(),
        first,
        FLOPPY,
    );
    let idle = DiagnosticIdle {
        input  : true,
        output : true,
        storage: true,
    };
    assert_eq!(owner.drain_diagnostics(idle), Some(Drained::AckClassReset));
    let (channel, transport) = owner.diagnostic_io().unwrap();

    for (address, register) in [(0x86, SECOND_NAK), (0x07, SECOND_RX_NAK)] {
        let halted = register ^ (plan(&words, register, address, HALT).unwrap() & 0x7070);
        assert!(plan(&words, halted, address, ARM).is_err());
        let clear  = channel
                         .begin_clear(transport, [2, 1, 0, 0, address, 0, 0, 0])
                         .unwrap();
        let actual = halted ^ (plan(&words, halted, address, CLEAR_DATA0).unwrap() & 0x7070);
        channel
            .finish_clear(transport, clear, actual == register, true)
            .unwrap();
    }

    let fresh                = inquiry(&mut owner, &mut words, DIAGNOSTICS, 6);
    let current              = send(
                                   &mut words,
                                   SECOND_NAK,
                                   owner.diagnostic_io().unwrap(),
                                   &fresh[..INQUIRY_BYTES],
                               );
    let before               = words;
    let (channel, transport) = owner.diagnostic_io().unwrap();
    assert_eq!(
        stage(&mut words, SECOND_NAK, channel, stale),
        Err(Error::Stale)
    );
    assert!(channel.sent(transport, stale, true).is_err());
    assert_eq!(before, words);
    complete(
        &mut words,
        SECOND_NAK,
        owner.diagnostic_io().unwrap(),
        current,
        DIAGNOSTICS,
    );
}

#[test]
fn aliased_notification_bank_stops_staging_before_any_write() {
    let (mut owner, mut words) = fixture("SCSI");
    let diag                   = inquiry(&mut owner, &mut words, DIAGNOSTICS, 6);
    let (channel, transport)   = owner.diagnostic_io().unwrap();
    let ticket                 = channel.queue_in(transport, &diag[..INQUIRY_BYTES]).unwrap();
    words[4] = SECOND_IN as u32;
    let before = words;
    assert_eq!(
        stage(&mut words, SECOND_NAK, channel, ticket),
        Err(Error::Bank)
    );
    assert_eq!(words, before);
}
