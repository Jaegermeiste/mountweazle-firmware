// SPDX-License-Identifier: MIT
//! Configured split fixture only. One control pipe serializes CDC and both
//! BOT interfaces. A newer SETUP supersedes even a coalesced TX completion.
use super::super::{CTR_TX, Fixture, Image, Reply, control};
use super::{HALT_RX, HALT_TX, PRESERVE, RX_CAPACITY, RX_COUNT, RX_NAK, Registers, TX_NAK};
use mountweazle_core::composite::CodingTicket;

const CONTROL : u16   =  0x200;
const SETUP   : u16   =  0x800;
const CTR_RX  : u16   = 0x8000;
const TX_WORD : usize = 64 / 2;
const RX_WORD : usize = 128 / 2;
const TX_COUNT: usize = 1;
const IDLE    : u16   = HALT_RX | TX_NAK;
const SEND    : u16   = RX_NAK | HALT_TX;
const STALL   : u16   = 0x1010;

#[derive(Default)]
pub(in super::super) enum Phase {
    #[default]
    Idle,
    DataIn,
    ConfigTail(usize),
    Address(u8),
    Configure,
    StatusOut,
    StatusIn(u32),
    CodingOut(CodingTicket),
}

fn transmit(words: &mut Image, bytes: &[u8]) {
    for (index, pair) in bytes.chunks(2).enumerate() {
        let value = u16::from_le_bytes([pair[0], pair.get(1).copied().unwrap_or(0)]);
        // SAFETY: validated table, stopped EP0, at most one control packet.
        unsafe { core::ptr::write_volatile(&mut words[TX_WORD + index], u32::from(value)) };
    }

    // SAFETY: publish the length before arming TX.
    unsafe { core::ptr::write_volatile(&mut words[TX_COUNT], bytes.len() as u32) };
}

// USB 2.0 §§9.4.4–5. Query the hardware halt without consuming a
// completion, advancing a BOT clear ticket or resetting a data toggle.
fn endpoint_halted(reg: &Registers, address: u8, interfaces: u8) -> Option<bool> {
    use mountweazle_core::{
        native_usb::{BOT_IN, BOT_OUT, CDC_IN, CDC_NOTIFY, CDC_OUT},
        split_usb::{DIAGNOSTIC_IN, DIAGNOSTIC_OUT, DIAGNOSTICS, FLOPPY},
    };
    const STALL_IN : u16 = 0x0010;
    const STALL_OUT: u16 = 0x1000;

    match address {
        0 | 0x80                                                    => Some(false),
        BOT_IN | BOT_OUT if interfaces <= FLOPPY                    => None,
        DIAGNOSTIC_IN | DIAGNOSTIC_OUT if interfaces <= DIAGNOSTICS => None,

        BOT_IN | CDC_IN | CDC_NOTIFY | DIAGNOSTIC_IN => {
            Some(reg.endpoint(address) & HALT_TX == STALL_IN)
        }

        BOT_OUT | CDC_OUT | DIAGNOSTIC_OUT => Some(reg.endpoint(address) & HALT_RX == STALL_OUT),
        _                                  => None,
    }
}

fn request(
    fixture: &mut Fixture,
    words  : &mut Image,
    reg    : &Registers,
    setup  : [u8; 8],
) -> Option<Phase> {
    let state  = &mut fixture.runtime;
    let length =  usize::from(u16::from_le_bytes([setup[6], setup[7]]));
    let link   =  state.link;

    const INTERFACES   : usize =  4;
    const GET_STATUS   : u8    =  0;
    const GET_INTERFACE: u8    = 10;
    let interfaces = state.attachment.descriptor()[INTERFACES];
    let configured = link == Link::Configured && state.ports.registers_armed;

    let query = match setup {
        // Bus-powered probe without remote wakeup. EP0 always accepts SETUP.
        [0x80, GET_STATUS, 0, 0, 0, 0, 2, 0] if link != Link::Default => Some(0),

        [0x81, GET_STATUS, 0, 0, index, 0, 2, 0] | [0x81, GET_INTERFACE, 0, 0, index, 0, 1, 0]
            if configured && index < interfaces =>
        {
            Some(0)
        }

        [0x82, GET_STATUS, 0, 0, address, 0, 2, 0]
            if configured || (link == Link::Addressed && matches!(address, 0 | 0x80)) =>
        {
            endpoint_halted(reg, address, interfaces).map(u8::from)
        }

        _ => None,
    };

    if let Some(value) = query {
        state.control.cancel();
        state.owner.supersede_setup();
        transmit(words, &[value, 0][..length]);
        return Some(Phase::DataIn);
    }

    match setup {
        #[cfg(mw_private_sram)]
        [0x80, 6, index, 3, low, high, _, _] => {
            let bytes: &[u8] = match (index, low, high) {
                (0, 0, 0) => &[4, 3, 9, 4],
                (1, 9, 4) => &private::PRODUCT,
                (2, 9, 4) => state.serial.as_ref()?,
                _         => return Some(Phase::Idle),
            };

            if length == 0 {
                return Some(Phase::Idle);
            }

            state.control.cancel();
            state.owner.supersede_setup();
            transmit(words, &bytes[..length.min(bytes.len())]);
            return Some(Phase::DataIn);
        }

        [0x80, 6, 0, kind @ (1 | 2), 0, 0, _, _] if length != 0 => {
            state.control.cancel();
            state.owner.supersede_setup();

            let bytes = if kind == 1 {
                &DEVICE[..]
            } else {
                state.attachment.descriptor()
            };

            let end = length.min(bytes.len());

            if end > PACKET * 2 {
                return None;
            }

            transmit(words, &bytes[..end.min(PACKET)]);
            return Some(if end > PACKET {
                Phase::ConfigTail(end)
            } else {
                Phase::DataIn
            });
        }

        [0, 5, address @ 0..=127, 0, 0, 0, 0, 0] if link != Link::Configured => {
            return Some(Phase::Address(address));
        }

        [0, 9, 1, 0, 0, 0, 0, 0] if link == Link::Addressed => return Some(Phase::Configure),

        [0x80, 8, 0, 0, 0, 0, 1, 0] if link != Link::Default => {
            state.control.cancel();
            state.owner.supersede_setup();
            transmit(words, &[u8::from(link == Link::Configured)]);
            return Some(Phase::DataIn);
        }

        _ if link != Link::Configured || !state.ports.registers_armed => return Some(Phase::Idle),
        _                                                             => {}
    }

    // SAFETY: same exclusive owner and validated aperture as mw_split_turn.
    let result = unsafe { control::mw_split_setup(fixture, words, reg.0, &setup) };

    match result {
        control::STOP                         => None,
        control::ACK | control::FIRST_CLEAR.. => Some(Phase::StatusIn(result)),

        control::MAX_LUN..=0x101 => {
            transmit(words, &[result as u8]);
            Some(Phase::DataIn)
        }

        control::PASS => Some(match fixture.runtime.owner.setup(setup) {
            Reply::Ack => Phase::StatusIn(control::ACK),

            Reply::LineCoding(bytes) => {
                transmit(words, &bytes);
                Phase::DataIn
            }

            Reply::ReceiveCoding(ticket) => Phase::CodingOut(ticket),
            _                            => Phase::Idle,
        }),

        _ => Some(Phase::Idle),
    }
}

pub(super) fn poll(fixture: &mut Fixture, words: &mut Image, reg: &Registers) -> bool {
    let old   = reg.endpoint(0);
    let rx    = old & CTR_RX != 0;
    let setup = old & SETUP != 0;

    if      old & 0x070f   != CONTROL
        ||  old & PRESERVE == 0
        ||  (setup && !rx)
        ||  old & HALT_TX  != TX_NAK
        ||  old & HALT_RX  != RX_NAK
        || !super::super::super::split_banks::valid(words)
        || !reg.healthy()
    {
        return false;
    }

    let mut packet = [0; 8];
    let mut count  = 0;

    if rx {
        // SAFETY: exclusive stopped control bank. Ignore unused upper halves.
        let descriptor = unsafe { core::ptr::read_volatile(&words[RX_COUNT]) } & 0xffff;

        if descriptor & 0xfc00 != RX_CAPACITY {
            return false;
        }

        count = (descriptor & 0x3ff) as usize;

        for (index, pair) in packet.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            // SAFETY: fixed first four logical halfwords in the verified RX bank.
            let value = unsafe { core::ptr::read_volatile(&words[RX_WORD + index]) };
            pair.copy_from_slice(&(value as u16).to_le_bytes());
        }
    }

    let previous = core::mem::take(&mut fixture.runtime.ep0);

    let next = if setup && count == packet.len() {
        #[cfg(mw_private_sram)]
        crate::diagnostic_trace::setup(packet);

        let Some(reply) = request(fixture, words, reg, packet) else {
            return false;
        };
        reply
    } else {
        match (previous, old & (SETUP | PRESERVE), count) {
            (Phase::ConfigTail(end), CTR_TX, _) => {
                transmit(words, &fixture.runtime.attachment.descriptor()[PACKET..end]);
                Phase::DataIn
            }

            (Phase::Address(address), CTR_TX, _) => {
                // SAFETY: aperture includes DADDR. Only commit after status ACK.
                unsafe { reg.0.add(DADDR).write_volatile(ENABLE | u32::from(address)) };

                fixture.runtime.link = if address == 0 {
                    Link::Default
                } else {
                    Link::Addressed
                };

                return finish(reg, words, old, IDLE);
            }

            (Phase::Configure, CTR_TX, _) => {
                fixture.runtime.link = Link::Configured;
                return notify(fixture, words, reg) && finish(reg, words, old, IDLE);
            }

            (Phase::DataIn, CTR_TX, _)    => Phase::StatusOut,
            (Phase::StatusOut, CTR_RX, 0) => return finish(reg, words, old, IDLE),

            (Phase::StatusIn(id), CTR_TX, _) => {
                // SAFETY: only the matched status completion may advance recovery.
                if id != control::ACK
                    && unsafe { control::mw_split_status(fixture, words, reg.0, id) }
                        != control::ACK
                {
                    return false;
                }

                return finish(reg, words, old, IDLE);
            }

            (Phase::CodingOut(ticket), CTR_RX, 7)
                if fixture.runtime.owner.coding_out(ticket, &packet[..7]) == Some(Reply::Ack) =>
            {
                Phase::StatusIn(control::ACK)
            }

            _ => Phase::Idle,
        }
    };

    let target = match next {
        Phase::Idle => {
            fixture.runtime.control.cancel();
            fixture.runtime.owner.supersede_setup();
            STALL
        }

        Phase::DataIn | Phase::ConfigTail(_) => SEND,

        Phase::StatusIn(_) | Phase::Address(_) | Phase::Configure => {
            transmit(words, &[]);
            SEND
        }

        Phase::StatusOut | Phase::CodingOut(_) => IDLE,
    };

    fixture.runtime.ep0 = next;
    finish(reg, words, old, target)
}

fn finish(reg: &Registers, words: &mut Image, old: u16, target: u16) -> bool {
    if reg.endpoint(0) != old || !reg.healthy() {
        return false;
    }

    let write = CONTROL | (!old & PRESERVE) | ((old ^ target) & (HALT_RX | HALT_TX));
    // SAFETY: restore RX capacity before releasing the sampled CTR bits.
    unsafe {
        core::ptr::write_volatile(&mut words[RX_COUNT], RX_CAPACITY);
        reg.0.write_volatile(u32::from(write));
    }
    reg.healthy()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Link {
    Default,
    Addressed,
    Configured,
}

const ENABLE: u32   = 0x80;
const DADDR : usize = 0x4c / size_of::<u32>();
const PACKET: usize = 64;
// Unidentified by default. Only the explicitly gated replay has strings.
#[cfg(not(mw_private_sram))]
const DEVICE: [u8; 18] = [18, 1, 0, 2, 0xef, 2, 1, 64, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
#[cfg(mw_private_sram)]
const DEVICE      : [u8; 18] = [18, 1, 0, 2, 0xef, 2, 1, 64, 9, 18, 1, 0, 1, 0, 0, 1, 2, 1];

const NOTIFY      : u16      = 0x601;
const NOTIFY_WORD : usize    = 192 / 2;
const NOTIFY_COUNT: usize    = 5;

// Private SRAM test only. Freeze the derived descriptor before attachment.
// Neither bus resets nor control requests may read the factory words.
#[cfg(mw_private_sram)]
mod private {
    use super::Fixture;

    #[cfg(not(split_scheduled))]
    compile_error!("private identity requires the scheduled replay");

    const _: () = assert!(matches!(env!("MW_PRIVATE_SRAM").as_bytes(), b"1209:0001"));

    const fn string<const DESCRIPTOR_BYTES: usize>(ascii: &[u8]) -> [u8; DESCRIPTOR_BYTES] {
        assert!(DESCRIPTOR_BYTES == 2 + ascii.len() * 2 && DESCRIPTOR_BYTES <= super::PACKET);

        let mut descriptor = [0; DESCRIPTOR_BYTES];
        descriptor[0] = DESCRIPTOR_BYTES as u8;
        descriptor[1] = 3;
        let mut i = 0;

        while i < ascii.len() {
            descriptor[2 + 2 * i] = ascii[i];
            i += 1;
        }

        descriptor
    }

    pub(super) const PRODUCT: [u8; 60] = string(b"MountWeazle PRIVATE SRAM TEST");

    #[unsafe(no_mangle)]
    extern "C" fn mw_private_bind(fixture: &mut Fixture, uid0: u32, uid1: u32, uid2: u32) -> u32 {
        if fixture.runtime.serial.is_some() {
            return 0;
        }

        let Some(serial) = mountweazle_core::native_usb::controller_serial([uid0, uid1, uid2])
        else {
            return 0;
        };

        fixture.runtime.serial = Some(string(&serial));
        1
    }
}

// Start an enumeration replay immediately after initialization or a drained
// synthetic reset. The platform supplies reset banks and address zero.
#[unsafe(no_mangle)]
extern "C" fn mw_split_attach(fixture: &mut Fixture) -> u32 {
    let state = &mut fixture.runtime;

    #[cfg(mw_private_sram)]
    if state.serial.is_none() {
        return 0;
    }

    if     state.stopped
        || state.ports.registers_armed
        || state.notify.is_some()
        || state.link != Link::Configured
    {
        return 0;
    }

    state.link = Link::Default;
    1
}

// The adapter has masked USB sources, acknowledged
// RESET and restored the table. Require the reset image before retiring
// tickets. Keep the cold-start logger, volume and monotonic clock alive.
fn reset_banks(reg: &Registers, words: &Image) -> bool {
    const CNTR       : usize    = 0x40 / size_of::<u32>();
    const RESET_BANKS: [u16; 8] = [
        CONTROL | IDLE,
        NOTIFY | TX_NAK,
        2 | RX_NAK,
        3 | TX_NAK,
        4 | TX_NAK,
        5 | RX_NAK,
        6 | TX_NAK,
        7 | RX_NAK,
    ];

    // The scheduled controller keeps the core enabled at address zero.
    let address = if cfg!(split_scheduled) {
        ENABLE as u16
    } else {
        0
    };

    reg.read(CNTR) == 0
        && reg.read(DADDR) == address
        && reg.read(super::ISTR) & (super::CTR | super::FAULT) == 0
        && RESET_BANKS
            .iter()
            .enumerate()
            .all(|(index, &expected)| reg.read(index) == expected)
        && super::super::super::split_banks::valid(words)
}

/// # Safety
/// Exclusive initialized fixture, stopped PMA and valid aligned register
/// aperture through DADDR. The caller disables the device on failure.
#[unsafe(no_mangle)]
unsafe extern "C" fn mw_split_bus_reset(
    fixture: &mut Fixture,
    log    : &mut super::ControllerLog,
    words  : &mut Image,
    usbd   : *mut u32,
) -> u32 {
    super::super::memory::guards();
    let reg = Registers(usbd);

    if usbd.is_null() || !reset_banks(&reg, words) {
        return 0;
    }

    fixture.frame       = super::Interrupts::default();
    fixture.frame.flags = super::super::RESET_BUS;

    if      super::dispatch(&mut fixture.runtime, log, words, &mut fixture.frame) == 0
        || !reset_banks(&reg, words)
    {
        return 0;
    }

    fixture.runtime.senses.fill(Default::default());
    mw_split_attach(fixture)
}

fn notify(fixture: &mut Fixture, words: &mut Image, reg: &Registers) -> bool {
    if reg.endpoint(1) != NOTIFY | TX_NAK || !reg.healthy() {
        return false;
    }

    let Some((ticket, bytes)) = fixture.runtime.owner.serial_state() else {
        return false;
    };

    for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        // SAFETY: validated table, stopped 16-byte notification bank.
        unsafe {
            core::ptr::write_volatile(
                &mut words[NOTIFY_WORD + index],
                u32::from(u16::from_le_bytes(*pair)),
            )
        };
    }

    fixture.runtime.notify = Some(ticket);
    // SAFETY: publish only the owned notification descriptor and EPR.
    unsafe {
        core::ptr::write_volatile(&mut words[NOTIFY_COUNT], bytes.len() as u32);
        reg.0
            .add(1)
            .write_volatile(u32::from(NOTIFY | PRESERVE | super::ARM_TX));
    }
    reg.healthy()
}

pub(super) fn notified(fixture: &mut Fixture, reg: &Registers) -> bool {
    let Some(ticket) = fixture.runtime.notify.take() else {
        return false;
    };
    let completed    = NOTIFY | TX_NAK | super::DTOG_TX;

    if reg.endpoint(1) != completed | CTR_TX || !reg.healthy() {
        return false;
    }

    // SAFETY: acknowledge only the captured IN completion.
    unsafe { reg.0.add(1).write_volatile(u32::from(NOTIFY | CTR_RX)) };
    reg.endpoint(1) == completed && reg.healthy() && fixture.runtime.owner.notified(ticket, true)
}
