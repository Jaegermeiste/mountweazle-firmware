// SPDX-License-Identifier: MIT
//! Host-only bridge between the Rust BOT observer and the C register planner.
use mountweazle_core::{
    bulk_io::{BulkIo, Reset},
    native_usb::{BOT_IN, BOT_OUT},
    transport::{Phase, Transport},
};

unsafe extern "C" {
    fn mw_bulk_plan(snapshot: u16, endpoint: u8, change: std::ffi::c_uint) -> u16;
}

const HALT       : u32 = 1;
const CLEAR_DATA0: u32 = 2;
const ARM        : u32 = 3;

fn apply(old: u16, endpoint: u8, change: u32) -> u16 {
    // SAFETY: host C build uses unsigned int for this positive C enum.
    // All inputs are by value. The function has no pointer or MMIO access.
    let write = unsafe { mw_bulk_plan(old, endpoint, change) };
    assert_ne!(write, 0);
    assert_eq!(write & 0x8080, 0x8080);
    old ^ (write & 0x7070)
}

#[test]
fn invalid_wrapper_to_first_new_command() {
    let mut io = BulkIo::default();
    assert!(io.configure());
    let mut transport    = Transport::default();
    let     bad          = io.queue_out(&transport, b"bad").unwrap();
    let     (bytes, len) = io.take_out(bad, true).unwrap();
    assert!(transport.command(&bytes[..len], 0).is_err());
    assert_eq!(transport.phase(), Phase::HaltBoth);
    let mut tx = apply(0x64, BOT_IN, HALT);
    let mut rx = apply(0x6005, BOT_OUT, HALT);
    io.begin_reset(Reset::Class);
    assert_eq!(io.drain(&mut transport, true, true, false), None);
    assert_eq!(
        io.drain(&mut transport, true, true, true),
        Some(Reset::Class)
    );
    assert_eq!((tx, rx), (0x54, 0x5005));
    let clear_in  = [2, 1, 0, 0, BOT_IN, 0, 0, 0];
    let clear_out = [2, 1, 0, 0, BOT_OUT, 0, 0, 0];
    assert!(io.begin_clear(&transport, clear_out).is_err());
    let stale = io.begin_clear(&transport, clear_in).unwrap();
    tx = apply(tx, BOT_IN, CLEAR_DATA0);
    // A second class reset before the first control status ACK.
    io.begin_reset(Reset::Class);
    io.drain(&mut transport, true, true, true).unwrap();
    let current = io.begin_clear(&transport, clear_in).unwrap();
    tx = apply(tx, BOT_IN, CLEAR_DATA0);
    assert!(
        io.finish_clear(&mut transport, stale, tx == 0x24, true)
            .is_err()
    );
    io.finish_clear(&mut transport, current, tx == 0x24, true)
        .unwrap();
    let out = io.begin_clear(&transport, clear_out).unwrap();
    rx = apply(rx, BOT_OUT, CLEAR_DATA0);
    assert!(!io.may_arm_out(&transport));
    io.finish_clear(&mut transport, out, rx == 0x2005, true)
        .unwrap();
    assert!(io.may_arm_out(&transport));
    assert_eq!(apply(rx, BOT_OUT, ARM), 0x3005);
    let mut cbw = [0; 31];
    cbw[..8].copy_from_slice(b"USBCnext");
    cbw[14] = 6; // TEST UNIT READY
    let new = io.queue_out(&transport, &cbw).unwrap();
    assert!(io.take_out(bad, true).is_err());
    let (data, len) = io.take_out(new, true).unwrap();
    assert!(transport.command(&data[..len], 0).is_ok());
}

use mountweazle_core::{
    bot::HostTransfer,
    bulk_io::{InTicket, PACKET},
    composite::{Composite, Drained, Idle},
};

unsafe extern "C" {
    fn mw_bulk_stage_in(pma: *mut u32, data: *const u8, length: u32) -> bool;
    fn mw_bulk_read_out(pma: *const u32, data: *mut u8, capacity: u32, length: *mut u32) -> bool;
}

// Independent configuration C oracle. One logical halfword per CPU word.
const PMA_WORDS  : usize = 512 / 2;
const TX_ADDR    : usize = 4 * 4;
const RX_ADDR    : usize = 5 * 4 + 2;
const TX_BANK    : usize = 336;
const RX_BANK    : usize = 400;
const RX_CAPACITY: u32   = 0x8400;
const TX_NAK     : u16   =   0x24;
const TX_VALID   : u16   =   0x34;
const TX_CTR     : u16   =   0x80;
const TX_DTOG    : u16   =   0x40;

struct Banks {
    words  : [u32; PMA_WORDS],
    tx     : u16,
    pending: Option<InTicket>,
}

impl Default for Banks {
    fn default() -> Self {
        let mut words = [0; PMA_WORDS];
        words[TX_ADDR] = TX_BANK as u32;
        words[RX_ADDR] = RX_BANK as u32;
        Self {
            words,
            tx     : TX_NAK,
            pending: None,
        }
    }
}

impl Banks {
    // The host supplies a completed, stopped RX bank.
    fn command(
        &mut self,
        composite: &mut Composite,
        transport: &mut Transport,
        count    : u32,
    ) -> bool {
        let mut cbw = [0; 31];
        cbw[..8].copy_from_slice(b"USBCread");
        cbw[8]  = 8;
        cbw[12] = 0x80;
        cbw[14] = 10;
        cbw[15] = 0x25;
        self.words[RX_BANK / 2..(RX_BANK + PACKET) / 2].fill(0);

        for (i, byte) in cbw.into_iter().enumerate() {
            self.words[RX_BANK / 2 + i / 2] |= u32::from(byte) << (8 * (i % 2));
        }

        self.words[RX_ADDR + 1] = count;
        let mut bytes          = [0; PACKET];
        let mut received_bytes = 0;

        // SAFETY: full simulated PMA, disjoint packet and count, synchronous C call.
        if !unsafe {
            mw_bulk_read_out(
                self.words.as_ptr(),
                bytes.as_mut_ptr(),
                PACKET as u32,
                &mut received_bytes,
            )
        } {
            return false;
        }

        let io            = composite.bulk().unwrap();
        let ticket        = io
                                .queue_out(transport, &bytes[..received_bytes as usize])
                                .unwrap();
        let (packet, len) = io.take_out(ticket, true).unwrap();
        let cmd           = composite.command(transport, &packet[..len]).unwrap();
        assert_eq!(cmd.transfer, HostTransfer::In(8));
        transport.plan(HostTransfer::In(8)).unwrap();
        true
    }

    fn stage(&mut self, composite: &mut Composite, id: InTicket) -> bool {
        if self.pending.is_some() || self.tx & !TX_DTOG != TX_NAK {
            return false;
        }

        let Some(bytes) = composite.bulk().and_then(|io| io.transmit(id)) else {
            return false;
        };

        // SAFETY: full simulated PMA and bounded, live slice. No retained pointers.
        if !unsafe { mw_bulk_stage_in(self.words.as_mut_ptr(), bytes.as_ptr(), bytes.len() as u32) }
        {
            return false;
        }

        self.tx      = apply(self.tx, BOT_IN, ARM);
        self.pending = Some(id);
        true
    }

    fn ack(&mut self, composite: &mut Composite, transport: &mut Transport, id: InTicket) -> bool {
        if self.pending != Some(id) || self.tx & !TX_DTOG != (TX_NAK | TX_CTR) {
            return false;
        }

        let Some(io) = composite.bulk() else {
            return false;
        };

        if io.sent(transport, id, true).is_err() {
            return false;
        }

        self.tx &= !TX_CTR;
        self.pending = None;
        true
    }

    fn queue_read(
        &mut self,
        composite: &mut Composite,
        transport: &mut Transport,
        status   : bool,
    ) -> InTicket {
        assert!(self.command(composite, transport, CBW_COUNT));
        let data = composite
                       .bulk()
                       .unwrap()
                       .queue_in(transport, &CAPACITY)
                       .unwrap();

        if !status {
            return data;
        }

        assert!(self.stage(composite, data));
        self.host_ack();
        assert!(self.ack(composite, transport, data));
        transport.finish(true).unwrap();
        composite.bulk().unwrap().queue_in(transport, &[]).unwrap()
    }

    fn host_ack(&mut self) {
        assert_eq!(self.tx & !TX_DTOG, TX_VALID);
        self.tx = TX_NAK | TX_CTR | ((!self.tx) & TX_DTOG);
    }

    fn payload(&self) -> Vec<u8> {
        (0..self.words[TX_ADDR + 1] as usize)
            .map(|i| (self.words[TX_BANK / 2 + i / 2] >> (8 * (i % 2))) as u8)
            .collect()
    }
}

const CAPACITY : [u8; 8] = [0, 0, 0, 1, 0, 0, 2, 0];
const CBW_COUNT: u32     = RX_CAPACITY | 31;

#[test]
fn bank_faults_and_ack_order() {
    let mut composite = Composite::default();
    let mut transport = Transport::default();
    let mut banks     = Banks::default();
    assert!(composite.configure(0));

    for bad in [31, RX_CAPACITY | 65, 0xffff] {
        assert!(!banks.command(&mut composite, &mut transport, bad));
        assert_eq!(transport.phase(), Phase::AwaitCommand);
    }

    assert!(banks.command(&mut composite, &mut transport, CBW_COUNT));
    let id = composite
                 .bulk()
                 .unwrap()
                 .queue_in(&mut transport, &CAPACITY)
                 .unwrap();
    banks.words[TX_ADDR] = RX_BANK as u32;
    let before = banks.words;
    assert!(!banks.stage(&mut composite, id));
    assert_eq!(banks.words, before);
    banks.words[TX_ADDR] = TX_BANK as u32;
    assert!(banks.stage(&mut composite, id));
    assert_eq!(banks.payload(), CAPACITY);
    assert!(!banks.stage(&mut composite, id));
    assert!(!banks.ack(&mut composite, &mut transport, id));
    assert!(transport.finish(true).is_err());
    banks.host_ack();
    assert!(banks.ack(&mut composite, &mut transport, id));
    transport.finish(true).unwrap();
    let status = composite
                     .bulk()
                     .unwrap()
                     .queue_in(&mut transport, &[])
                     .unwrap();
    assert!(banks.stage(&mut composite, status));
    assert_eq!(banks.payload(), b"USBSread\0\0\0\0\0");
    banks.host_ack();
    assert!(!banks.ack(&mut composite, &mut transport, id));
    assert!(!composite.bulk().unwrap().may_arm_out(&transport));
    assert!(banks.ack(&mut composite, &mut transport, status));
    assert!(composite.bulk().unwrap().may_arm_out(&transport));
}

#[test]
fn bus_reset_between_stage_and_callback() {
    for status in [false, true] {
        for ctr_pending in [false, true] {
            let mut composite = Composite::default();
            let mut transport = Transport::default();
            let mut banks     = Banks::default();
            assert!(composite.configure(0));
            let stale = banks.queue_read(&mut composite, &mut transport, status);
            assert!(banks.stage(&mut composite, stale));

            if ctr_pending {
                banks.host_ack();
            }

            composite.bus_reset();
            assert!(!banks.ack(&mut composite, &mut transport, stale));
            let mut idle = Idle {
                ep0       : true,
                bulk_in   : false,
                bulk_out  : true,
                storage   : true,
                cdc_in    : true,
                cdc_out   : true,
                cdc_notify: true,
            };
            assert_eq!(composite.drain(&mut transport, idle), None);
            // Simulate cancellation and clearing the hardware event before reuse.
            banks        = Banks::default();
            idle.bulk_in = true;
            assert_eq!(
                composite.drain(&mut transport, idle),
                Some(Drained::Unconfigured)
            );
            assert!(composite.configure(0));
            let current = banks.queue_read(&mut composite, &mut transport, status);
            assert!(!banks.stage(&mut composite, stale));
            assert!(banks.stage(&mut composite, current));
            banks.host_ack();
            assert!(!banks.ack(&mut composite, &mut transport, stale));
            assert!(banks.ack(&mut composite, &mut transport, current));
            assert_eq!(composite.bulk().unwrap().may_arm_out(&transport), status);
        }
    }
}

mod foreground;

#[test]
fn cdc_foreground_shares_packet_memory_with_pending_bot() {
    use foreground::{Bank, Snapshot, service};
    use mountweazle_core::{
        events::Kind,
        foreground::{Error, Stopped},
        journal_pools::JournalPools,
        record::PAGE_BYTES,
        telemetry::ControllerLog,
    };
    use std::num::NonZeroU32;
    const CDC_RX    : usize =  10;
    const CDC_TX    : usize =  12;
    const OUT_OFFSET: usize = 208;
    const IN_OFFSET : usize = 272;
    const OUT_NAK   : u16   = 0x2002;
    const IN_NAK    : u16   =   0x23;
    let mut banks     = Banks::default();
    let mut owner     = Composite::default();
    let mut transport = Transport::default();
    let     pools     =
        JournalPools::<2, 4, 8, PAGE_BYTES>::new(NonZeroU32::new(3).unwrap(), 1).unwrap();
    let mut log       = ControllerLog::new(42, pools);
    assert!(log.configure(&mut owner, 0));
    let bot = banks.queue_read(&mut owner, &mut transport, false);
    assert!(banks.stage(&mut owner, bot));
    let words = &mut banks.words;
    words[CDC_RX]     = OUT_OFFSET as u32;
    words[CDC_RX + 1] = RX_CAPACITY;
    words[CDC_TX]     = IN_OFFSET as u32;
    let idle = || Snapshot {
        rx: Some(Bank {
            register: OUT_NAK,
            state   : Stopped::Idle,
        }),
        tx: Some(Bank {
            register: IN_NAK,
            state   : Stopped::Idle,
        }),
    };
    let initial   = service(&mut owner, &mut log, 0, words, idle()).unwrap();
    let (rx, arm) = initial.rx.unwrap();
    assert_eq!(arm, 0x9082);
    assert!(initial.tx.is_none());
    let command = b"fOlLoW tRaCe\nSTATUS\n";

    for (index, pair) in command.chunks(2).enumerate() {
        words[OUT_OFFSET / 2 + index] =
            u32::from(pair[0]) | (u32::from(*pair.get(1).unwrap_or(&0)) << 8);
    }

    let completed = || Snapshot {
        rx: Some(Bank {
            register: OUT_NAK,
            state   : Stopped::Complete(rx),
        }),
        ..idle()
    };

    // Preflight both directions before consuming the command.
    for (word, invalid) in [
        (CDC_TX,     TX_BANK as u32),
        (CDC_RX,     RX_BANK as u32),
        (CDC_RX + 1, RX_CAPACITY + 65),
    ] {
        let saved = words[word];
        words[word] = invalid;
        let before = *words;
        assert!(matches!(
            service(&mut owner, &mut log, 1, words, completed()),
            Err(Error::Bank)
        ));
        assert_eq!(*words, before);
        words[word] = saved;
    }

    words[CDC_RX + 1] = RX_CAPACITY | command.len() as u32;
    let before         = *words;
    let submitted      =  service(&mut owner, &mut log, 1, words, completed()).unwrap();
    let (first, write) =  submitted.tx.unwrap();
    assert_eq!(write, 0x8093);
    assert!(submitted.rx.is_none());
    let line = |words: &foreground::Pma| -> Vec<u8> {
        words[IN_OFFSET / 2..]
            .iter()
            .flat_map(|word| (*word as u16).to_le_bytes())
            .take(words[CDC_TX + 1] as usize)
            .collect()
    };
    assert_eq!(line(words), b"OK following TRACE\r\n");
    log.emit(Kind::CommandAccepted);
    let ack = |ticket| Snapshot {
        tx: Some(Bank {
            register: IN_NAK,
            state   : Stopped::Complete(ticket),
        }),
        ..idle()
    };
    let reply = service(&mut owner, &mut log, 2, words, ack(first)).unwrap();
    assert!(reply.rx.is_some());
    assert_eq!(line(words), b"journal pending\r\n");
    assert!(matches!(
        service(&mut owner, &mut log, 3, words, ack(first)),
        Err(Error::Stale)
    ));
    let trace = service(&mut owner, &mut log, 4, words, ack(reply.tx.unwrap().0)).unwrap();
    assert_eq!(line(words), b"1us TRACE CommandAccepted\r\n");
    assert!(trace.tx.is_some());

    for (index, value) in words.iter().enumerate() {
        if index != CDC_TX + 1 && !(IN_OFFSET / 2..TX_BANK / 2).contains(&index) {
            assert_eq!(*value, before[index]);
        }
    }

    banks.host_ack();
    assert!(banks.ack(&mut owner, &mut transport, bot));
    owner.bus_reset();
    assert!(matches!(
        service(
            &mut owner,
            &mut log,
            5,
            &mut banks.words,
            ack(trace.tx.unwrap().0)
        ),
        Err(Error::Offline)
    ));
}

mod interrupts;

mod split_banks;
mod split_recovery;
