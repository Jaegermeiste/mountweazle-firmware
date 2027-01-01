// SPDX-License-Identifier: MIT
//! Exercise the shared foreground against a stopped PMA image in RAM.
#![no_std]
#![no_main]

#[path = "../../crates/drive-sim/tests/simulation/phy/commands/fixture.rs"]
pub mod fixture;
use mountweazle_core::{
    bot,
    completion::Ticket,
    composite::{Drained, Idle, Reply},
    diagnostic_fat::{Volume, Workspace},
    foreground::{Error, Rx, Stopped, Tx},
    journal_pools::JournalPools,
    native_usb::{BOT_IN, BOT_OUT},
    scsi::{Medium, Sense},
    settings,
    split_usb::{
        Attachment, DIAGNOSTIC_IN, DIAGNOSTICS, DiagnosticIdle, FLOPPY, SPLIT_PMA_BYTES, Split,
    },
};
use mountweazle_drive_sim::media::{Disk, Slot};
use scheduled_usb::{ControllerLog, foreground, split_banks, split_loop};
use split_banks::Image;
use split_loop::{
    Batch, Event, Observation, Sector, Source, Submit,
    scheduled::{Scheduled, Turn},
};

fn receive(words: &mut Image, index: usize, packet: &[u8]) {
    let base = words[index] as usize / 2;
    words[index + 1] = 0x8400 | packet.len() as u32;

    for (offset, chunk) in packet.chunks(2).enumerate() {
        words[base + offset] = u32::from(chunk[0]) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8);
    }
}

enum Companion {
    Idle,
    Inquiry(Ticket<DIAGNOSTIC_IN>, Rx),
    Status(Ticket<DIAGNOSTIC_IN>, Tx),
    Done,
}

struct Host<'a> {
    companion : Companion,
    owner     : Split,
    attachment: Attachment,
    drive     : Scheduled<Disk<'a>>,
    now       : u64,
    protected : bool,
    words     : Image,
    log       : ControllerLog,
    senses    : [Sense; 3],
    sectors   : [Sector; 2],
    volume    : Volume<'static>,
}

impl Host<'_> {
    fn turn(&mut self, event: Option<Event<BOT_IN>>, concurrent: bool) -> Option<Submit<BOT_IN>> {
        self.try_turn(event, concurrent).unwrap()
    }

    fn try_turn(
        &mut self,
        event     : Option<Event<BOT_IN>>,
        concurrent: bool,
    ) -> Result<Option<Submit<BOT_IN>>, Error> {
        self.now += 10;
        let mut frame = fixture::frame(self.now);

        if self.protected {
            frame.units[1].as_mut().unwrap().0.protected_n = 0;
        }

        // Carry the actual endpoint tickets through all three service turns.
        let (diagnostic, rx, tx) = match self.companion {
            Companion::Idle if concurrent => {
                receive(
                    &mut self.words,
                    30,
                    &fixture::vector(0x12, 6, 0, &mut [0; 512]),
                );
                (Some(Event::Command), Some(Stopped::Idle), None)
            }

            Companion::Inquiry(data, rx) => {
                receive(&mut self.words, 10, b"STATUS\n");
                (
                    Some(Event::Ack(data)),
                    Some(Stopped::Complete(rx)),
                    Some(Stopped::Idle),
                )
            }

            Companion::Status(status, tx) => {
                (Some(Event::Ack(status)), None, Some(Stopped::Complete(tx)))
            }

            _ => (None, None, None),
        };

        let batch = Batch {
            floppy: event.map(|event| Observation {
                input : 0x24,
                output: 0x2005,
                event,
            }),
            diagnostic: diagnostic.map(|event| Observation {
                input : 0x26,
                output: 0x2007,
                event,
            }),
            console: foreground::Snapshot {
                rx: rx.map(|state| foreground::Bank {
                    register: 0x2002,
                    state,
                }),
                tx: tx.map(|state| foreground::Bank {
                    register: 0x23,
                    state,
                }),
            },
        };
        let plans =
            split_loop::poll(
                &mut self.owner,
                &mut self.log,
                &mut self.words,
                batch,
                &mut self.sectors,
                &mut Source {
                    senses    : &mut self.senses,
                    attachment: &self.attachment,
                    volume    : &mut self.volume,
                },
                Turn {
                    uptime_us: self.now * 1000,
                    drive    : &mut self.drive,
                    frame,
                    apply: &mut |job| job.select <= 2 && (job.transfer == 0 || job.select != 0),
                },
            )?;

        if concurrent {
            let Some(Submit::Input(ticket, _)) = plans.diagnostic else {
                panic!()
            };
            assert_eq!(self.words[25], 36);
            self.companion = Companion::Inquiry(ticket, plans.console.rx.unwrap().0);
        } else if matches!(self.companion, Companion::Inquiry(..)) {
            let Some(Submit::Input(ticket, _)) = plans.diagnostic else {
                panic!()
            };
            assert_eq!(self.words[25],  13);
            assert_eq!(self.words[238], 0);
            assert_eq!(self.words[13],  14);

            for (index, bytes) in b"journal idle\r\n".chunks_exact(2).enumerate() {
                assert_eq!(
                    self.words[136 + index],
                    u32::from(u16::from_le_bytes([bytes[0], bytes[1]]))
                );
            }

            self.companion = Companion::Status(ticket, plans.console.tx.unwrap().0);
        } else if matches!(self.companion, Companion::Status(..)) {
            assert!(matches!(plans.diagnostic, Some(Submit::Output(_))));
            assert!(plans.console.tx.is_none());
            self.companion = Companion::Done;
        }

        Ok(plans.floppy)
    }

    fn out(&mut self, data: &[u8]) -> Option<Submit<BOT_IN>> {
        receive(&mut self.words, 22, data);
        self.turn(Some(Event::Command), false)
    }

    fn reset(&mut self, class: Option<u8>) {
        self.now += 10;
        let turn = Turn {
            drive    : &mut self.drive,
            frame    : fixture::frame(self.now),
            uptime_us: self.now * 1000,
            apply    : &mut |_| true,
        };
        let extra = DiagnosticIdle {
            input  : true,
            output : true,
            storage: true,
        };
        let idle = Idle {
            ep0       : true,
            bulk_out  : true,
            bulk_in   : true,
            storage   : true,
            cdc_out   : true,
            cdc_in    : true,
            cdc_notify: true,
        };

        if let Some(interface) = class {
            assert_eq!(
                turn.setup(&mut self.owner, [0x21, 0xff, 0, 0, interface, 0, 0, 0]),
                Ok(Reply::CancelStorage)
            );

            if interface == DIAGNOSTICS {
                assert_eq!(
                    self.owner.drain_diagnostics(extra),
                    Some(Drained::AckClassReset)
                );
                return;
            }

            assert_eq!(
                self.owner.drain_primary(idle, extra),
                Some(Drained::AckClassReset)
            );
            assert!(self.turn(Some(Event::Clear(BOT_IN)), false).is_none());
            assert!(matches!(
                self.turn(Some(Event::Clear(BOT_OUT)), false),
                Some(Submit::Output(_))
            ));
        } else {
            turn.bus_reset(&mut self.owner).unwrap();
            assert_eq!(
                self.owner.drain_primary(idle, extra),
                Some(Drained::Unconfigured)
            );
            assert!(self.owner.configure(&self.attachment));
        }
    }

    fn rejected(&mut self, packet: &[u8; 31], payload: &[u8], ufi: bool, expected: Sense) {
        let mut plan = self.out(packet);

        if matches!(plan, Some(Submit::Output(_))) {
            // Only the format descriptor is collected before validation.
            assert_eq!(packet[15], 4);
            plan = self.out(payload);
        }

        if !payload.is_empty() {
            assert!(matches!(plan, Some(Submit::Halt(_, 0))));
            let address = if packet[12] == 0 { BOT_OUT } else { BOT_IN };
            plan = self.turn(Some(Event::Clear(address)), false);
        }

        let Some(Submit::Input(ticket, _)) = plan else {
            panic!()
        };
        assert_eq!(self.words[17],  13);
        assert_eq!(self.words[170], u32::from(packet[4]));
        assert_eq!(self.words[172], payload.len() as u32);
        assert_eq!(self.words[173], 0);
        assert_eq!(self.words[174], 1);
        assert!(matches!(
            self.turn(Some(Event::Ack(ticket)), false),
            Some(Submit::Output(_))
        ));
        let mut reply = [0; 18];
        let     sense = fixture::vector(3, if ufi { 12 } else { 6 }, packet[13], &mut [0; 512]);
        self.command(&sense, &mut reply, false);
        assert_eq!(reply, expected.fixed());
    }

    fn partial_write(&mut self, ufi: bool) {
        // Change protection after acquiring the second lease. Only the
        // first sector should be credited and visible on a subsequent read.
        let     width = if ufi { 12 } else { 10 };
        let mut write = fixture::vector(0x2a, width, 0, &mut [0; 512]);
        write[23] = 2;
        write[9]  = 4;
        assert!(matches!(self.out(&write), Some(Submit::Output(_))));

        for value in [0x19, 0x32] {
            for _ in 0..7 {
                assert!(matches!(self.out(&[value; 64]), Some(Submit::Output(_))));
            }

            assert!(self.out(&[value; 64]).is_none());

            if value == 0x19 {
                let until = self.now + 3000;

                while self.turn(None, false).is_none() {
                    assert!(self.now < until);
                }
            }
        }

        assert!(self.turn(None, false).is_none());
        self.protected = true;
        assert!(matches!(self.turn(None, false), Some(Submit::Halt(_, 0))));
        self.protected = false;
        let Some(Submit::Input(ticket, _)) = self.turn(Some(Event::Clear(BOT_OUT)), false) else {
            panic!()
        };
        assert_eq!(self.words[172], 512);
        assert_eq!(self.words[173], 0);
        assert_eq!(self.words[174], 1);
        assert!(matches!(
            self.turn(Some(Event::Ack(ticket)), false),
            Some(Submit::Output(_))
        ));
        let mut block = [0; 1024];
        let mut read  = write;
        read[12] = 0x80;
        read[15] = 0x28;
        let sense = fixture::vector(3, if ufi { 12 } else { 6 }, 0, &mut [0; 512]);
        self.command(&sense, &mut block[..18], false);
        assert_eq!(&block[..18], &Sense::ABORTED.fixed());
        self.command(&read, &mut block, false);
        assert!(block[..512].iter().all(|b| *b == 0x19));
        assert!(block[512..].iter().all(|b| *b == 0xc3));
    }

    fn failures(&mut self, ufi: bool) {
        let mut block = [0; 512];
        let     width = if ufi { 12 } else { 10 };
        let     write = fixture::vector(0x2a, width, 0, &mut block);
        let     read  = fixture::vector(0x28, width, 0, &mut block);
        // A partial sector never reaches Media, even across a class reset.
        assert!(matches!(self.out(&write), Some(Submit::Output(_))));
        assert!(matches!(self.out(&[1; 64]), Some(Submit::Output(_))));
        assert!(matches!(self.out(&[2; 12]), Some(Submit::Halt(_, 0))));
        let Some(Submit::Input(ticket, _)) = self.turn(Some(Event::Clear(BOT_OUT)), false) else {
            panic!()
        };
        assert_eq!(self.words[17],  13);
        assert_eq!(self.words[172], 512);
        assert_eq!(self.words[174], 1);
        assert!(matches!(
            self.turn(Some(Event::Ack(ticket)), false),
            Some(Submit::Output(_))
        ));
        let     sense  = fixture::vector(3, if ufi { 12 } else { 6 }, 0, &mut block);
        let mut reason = [0; 18];
        self.command(&sense, &mut reason, false);
        assert_eq!(reason, Sense::ABORTED.fixed());
        assert!(matches!(self.out(&write), Some(Submit::Output(_))));

        for _ in 0..7 {
            assert!(matches!(self.out(&[0x66; 64]), Some(Submit::Output(_))));
        }

        assert!(self.out(&[0x66; 64]).is_none());
        self.reset(Some(FLOPPY));
        self.command(&read, &mut block, false);
        assert!(block.iter().all(|b| *b == 0x5a));

        // Reset only the diagnostic interface while floppy IN is owned.
        let inquiry                     =
            fixture::vector(0x12, if ufi { 12 } else { 6 }, 0, &mut block);
        let Some(Submit::Input(old, _)) = self.out(&inquiry) else {
            panic!()
        };
        self.reset(Some(DIAGNOSTICS));
        let Some(Submit::Input(status, _)) = self.turn(Some(Event::Ack(old)), false) else {
            panic!()
        };
        self.reset(None);
        let Some(Submit::Input(current, _)) = self.out(&inquiry) else {
            panic!()
        };
        assert_ne!(current, status);
        assert!(matches!(
            self.try_turn(Some(Event::Ack(status)), false),
            Err(Error::Stale)
        ));
        self.reset(None);
        assert!(matches!(self.out(&[0; 31]), Some(Submit::Halt(_, other)) if other != 0));
        self.reset(Some(FLOPPY));
        self.command(&inquiry, &mut block[..36], false);
        // A large allocation still carries a 36-byte reply, followed by
        // a data halt. BOT must retain the full 32-bit host residue.
        let mut large = inquiry;
        large[8..12].copy_from_slice(&0x20000u32.to_le_bytes());
        let Some(Submit::Input(data, _)) = self.out(&large) else {
            panic!()
        };
        assert_eq!(self.words[17], 36);
        assert!(matches!(
            self.turn(Some(Event::Ack(data)), false),
            Some(Submit::Halt(_, 0))
        ));
        let Some(Submit::Input(ticket, _)) = self.turn(Some(Event::Clear(BOT_IN)), false) else {
            panic!()
        };
        assert_eq!(self.words[172], 0x10000 - 36);
        assert_eq!(self.words[173], 1);
        assert_eq!(self.words[174], 0);
        assert!(matches!(
            self.turn(Some(Event::Ack(ticket)), false),
            Some(Submit::Output(_))
        ));
    }

    fn command(&mut self, packet: &[u8; 31], data: &mut [u8], concurrent: bool) {
        receive(&mut self.words, 22, packet);
        let mut plan     = self.turn(Some(Event::Command), false);
        let mut offset   = 0;
        let     deadline = self.now + 61000;

        loop {
            assert!(self.now < deadline);

            let event = match plan {
                None => None,

                Some(Submit::Output(_)) => {
                    let end = (offset + 64).min(data.len());
                    assert!(end > offset);
                    receive(&mut self.words, 22, &data[offset..end]);
                    offset = end;
                    Some(Event::Command)
                }

                Some(Submit::Halt(..)) => panic!("unexpected stall"),

                Some(Submit::Input(ticket, _)) => {
                    let     size  = self.words[17] as usize;
                    let mut bytes = [0; 64];

                    for (index, byte) in bytes[..size].iter_mut().enumerate() {
                        *byte = (self.words[168 + index / 2] >> (8 * (index % 2))) as u8;
                    }

                    if offset == data.len() {
                        assert_eq!( size,          13);
                        assert_eq!(&bytes[..4],    b"USBS");
                        assert_eq!(&bytes[4..8],  &packet[4..8]);
                        assert_eq!(&bytes[8..13], &[0; 5]);
                        assert!(matches!(
                            self.turn(Some(Event::Ack(ticket)), false),
                            Some(Submit::Output(_))
                        ));
                        return;
                    }

                    data[offset..offset + size].copy_from_slice(&bytes[..size]);
                    offset += size;
                    Some(Event::Ack(ticket))
                }
            };

            let overlap = concurrent
                && offset == 512
                && event.is_none()
                && matches!(self.companion, Companion::Idle);
            plan = self.turn(event, overlap);
        }
    }
}

#[inline(never)]
fn run(ufi: bool, memory: &'static mut Workspace) -> u32 {
    let mut first      = [Slot::EMPTY; 2];
    let mut second     = [Slot::EMPTY; 2];
    let     config     = settings::validate(
                             if ufi { fixture::UFI } else { fixture::SCSI }.as_bytes(),
                             &[Some(8..=20), Some(8..=20)],
                         )
                         .unwrap();
    let     attachment = Attachment::plan(
                             &config,
                             [Some(Medium::Synthetic1440), Some(Medium::Synthetic720)],
                             [1; 16],
                             [2; 16],
                             false,
                             SPLIT_PMA_BYTES,
                         )
                         .unwrap();
    let mut owner      = Split::default();
    assert!(owner.configure(&attachment));
    let     sectors = [Sector::EMPTY, Sector::EMPTY];
    let mut host    = Host {
        owner,
        attachment,
        drive    : Scheduled::new(fixture::engine(ufi, &mut first, &mut second)),
        now      : 0,
        protected: false,
        companion: Companion::Idle,
        words    : [0; SPLIT_PMA_BYTES / 2],
        sectors,
        senses: [Sense::default(); 3],
        volume: Volume::new(b"test", b"", memory).unwrap(),
        log   : ControllerLog::new(1, JournalPools::new(core::num::NonZeroU32::MIN, 1).unwrap()),
    };

    for (index, address) in [
        ( 0,  64),
        ( 2, 128),
        ( 4, 192),
        (10, 208),
        (12, 272),
        (16, 336),
        (22, 400),
        (24, 464),
        (30, 528),
    ] {
        host.words[index] = address;
    }

    host.words[11] = 0x8400;

    // Requests may arrive while the second unit is still starting.
    // Readiness fails with sense while identification remains available.
    assert!(host.drive.post_pending());
    let     short_width = if ufi { 12 } else { 6 };
    let mut scratch     = [0; 512];
    let     ready       = fixture::vector(0, short_width, 1, &mut scratch);
    host.rejected(&ready, &[], ufi, Sense::ABORTED);
    let inquiry = fixture::vector(0x12, short_width, 1, &mut scratch);
    host.command(&inquiry, &mut scratch[..36], false);

    while host.drive.post_pending() {
        assert!(host.now < 4000);
        assert!(host.turn(None, false).is_none());
    }

    let mut cases = 0;

    for lun in [0, 1] {
        let mut slots     = [mountweazle_core::scsi::floppy::Sector::EMPTY; 1];
        let mut reference = host
                                .attachment
                                .ram_floppy(
                                    lun,
                                    if lun == 0 {
                                        Medium::Synthetic1440
                                    } else {
                                        Medium::Synthetic720
                                    },
                                    false,
                                    &mut slots,
                                )
                                .unwrap();

        for row in fixture::MATRIX.lines().skip(1) {
            let mut fields = row.split(',');
            let     opcode = u8::from_str_radix(fields.next().unwrap(), 16).unwrap();

            if fields.nth(1).unwrap() == "-" && ufi {
                continue;
            }

            let width = if ufi {
                12
            } else {
                fields.next().unwrap().parse().unwrap()
            };

            let mut block    = [0; 512];
            let     packet   = fixture::vector(opcode, width, lun, &mut block);
            let     size     = u32::from_le_bytes(packet[8..12].try_into().unwrap()) as usize;
            let mut expected = block;
            let mut short    = packet;
            short[14] -= 1;
            let mut reserved = packet;
            reserved[14 + usize::from(width)] = 0xff;

            for invalid in [short, reserved] {
                let error = reference
                                .execute(&bot::decode(&invalid, 1).unwrap(), &mut expected[..size])
                                .unwrap_err();
                host.rejected(&invalid, &block[..size], ufi, error);
                let sense = fixture::vector(3, if ufi { 12 } else { 6 }, lun, &mut [0; 512]);
                assert_eq!(
                    reference.execute(&bot::decode(&sense, 1).unwrap(), &mut [0; 18]),
                    Ok(18)
                );
            }

            assert_eq!(
                reference.execute(&bot::decode(&packet, 1).unwrap(), &mut expected[..size]),
                Ok(size)
            );
            host.command(&packet, &mut block[..size], false);
            assert_eq!(&block[..size], &expected[..size]);
            cases += 1;
        }
    }

    let     width   = if ufi { 12 } else { 10 };
    let mut payload = [0x5a; 1024];
    payload[512..].fill(0xc3);

    for opcode in [0x2a, 0x28] {
        let mut packet = fixture::vector(opcode, width, 0, &mut [0; 512]);
        packet[23] = 2;
        packet[9]  = 4;
        host.command(&packet, &mut payload, opcode == 0x2a);

        if opcode == 0x2a {
            payload.fill(0);
        }
    }

    assert!(matches!(host.companion, Companion::Done));
    assert!(payload[..512].iter().all(|b| *b == 0x5a));
    assert!(payload[512..].iter().all(|b| *b == 0xc3));
    host.failures     (ufi);
    host.partial_write(ufi);
    cases
}

// SAFETY: unique read-only table retained by the isolated test link.
// Measure the target ABI independently of fixture stack use.
#[unsafe(no_mangle)]
pub static usb_sizes: [u32; 4] = [
    size_of::<mountweazle_drive_sim::bridge::Engine<Disk<'static>>>() as u32,
    size_of::<Scheduled<Disk<'static>>>() as u32,
    size_of::<Sector>() as u32,
    size_of::<Workspace>() as u32,
];

// SAFETY: replay.py supplies two nonoverlapping zeroed workspaces above stack.
#[unsafe(no_mangle)]
pub extern "C" fn matrix_entry() -> u32 {
    const _: () = assert!(size_of::<Workspace>() <= 16384);
    // SAFETY: aligned, exclusive, initialized integer arrays in emulator RAM.
    unsafe {
        (run(false, &mut *(0x20010000 as *mut Workspace)) << 16)
            | run(true, &mut *(0x20014000 as *mut Workspace))
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    let line = info.location().map_or(0, |loc| loc.line());
    // SAFETY: report the assertion line to Unicorn and stop.
    unsafe { core::arch::asm!("bkpt #0",in("r0") line, options(noreturn)) }
}
