// SPDX-License-Identifier: MIT
//! Bounded split foreground dispatch for the synthetic sector probe.
//! The IRQ owner freezes all stopped banks through plan application. Reset
//! supersedes a batch. Discard every plan and drain on a bank or ticket error.
use super::{
    foreground,
    split_banks::{self, Image},
};
use mountweazle_core::{
    bulk_io::{Channel, PACKET},
    completion::Ticket,
    foreground::Error,
    native_usb::{BOT_IN, BOT_OUT},
    scsi::{BLOCK, Medium, Operation, REPLY_BYTES, Sense},
    split_usb::{DIAGNOSTIC_IN, DIAGNOSTIC_OUT, DIAGNOSTICS, FLOPPY, Split},
    transport::Transport,
};

const ARM: u32 = 3;

/// An absent observation means hardware still owns the bank. Never reconstruct an ACK
/// from the current endpoint number after the interrupt.
pub enum Event<const TX: u8> {
    Command,
    Ack(Ticket<TX>),
}

pub struct Observation<const TX: u8> {
    pub input : u16,
    pub output: u16,
    pub event : Event<TX>,
}

pub enum Submit<const TX: u8> {
    Input(Ticket<TX>, u16),
    Output(u16),
}

type Access<const TX: u8, const RX: u8> =
    fn(&mut Split) -> Option<(&mut Channel<TX, RX>, &mut Transport)>;

/// One frozen boot sector per synthetic role. Index only after its
/// complete READ has been checked. Advance only on the original ACK.
#[repr(C)]
pub struct Sector {
    pub data: [u8; BLOCK],
    pub next: usize,
}

impl Sector {
    fn chunk(&self) -> Result<&[u8], Error> {
        self.data
            .get(self.next..)
            .and_then(|rest| rest.get(..PACKET))
            .ok_or(Error::Bank)
    }
}

fn advance<const TX: u8, const RX: u8>(
    owner    : &mut Split,
    words    : &mut Image,
    interface: u8,
    access   : Access<TX, RX>,
    observed : Observation<TX>,
    sector   : &mut Sector,
) -> Result<Submit<TX>, Error> {
    let     (channel, transport) = access(owner).ok_or(Error::Offline)?;
    let mut reply                = [0; REPLY_BYTES];

    let payload: &[u8] = match observed.event {
        Event::Command => {
            sector.next = BLOCK;
            let (packet, size) = split_banks::receive(words, observed.output, channel, transport)?;
            let (_, result)    = owner
                                     .prepare(
                                         interface,
                                         &packet[..size],
                                         [Medium::Synthetic1440, Medium::Synthetic720],
                                         [Sense::default(); 3],
                                         &mut reply,
                                     )
                                     .map_err(|_| Error::Bank)?;
            let operation      = result.map_err(|_| Error::Bank)?;

            let payload = match operation {
                Operation::Reply(length) => reply.get(..length).ok_or(Error::Bank)?,

                Operation::Read {
                    start,
                    bytes: BLOCK,
                } => {
                    let lba = if interface == FLOPPY {
                        0
                    } else {
                        mountweazle_core::diagnostic_disk::START as usize
                    };

                    if start != lba * BLOCK {
                        return Err(Error::Bank);
                    }

                    sector.next = 0;
                    sector.chunk()?
                }

                _ => return Err(Error::Bank),
            };

            access(owner)
                .ok_or(Error::Offline)?
                .1
                .plan(operation.transfer())
                .map_err(|_| Error::Bank)?;
            payload
        }

        Event::Ack(ticket) => {
            let Some(sent) = channel
                .sent(transport, ticket, true)
                .map_err(|_| Error::Stale)?
            else {
                if !channel.may_arm_out(transport) {
                    return Err(Error::Bank);
                }

                return Ok(Submit::Output(split_banks::plan(
                    words,
                    observed.output,
                    RX,
                    ARM,
                )?));
            };

            if sector.next < BLOCK {
                if sent != PACKET {
                    return Err(Error::Bank);
                }

                sector.next += sent;
            }

            if sector.next < BLOCK {
                sector.chunk()?
            } else {
                transport.finish(true).map_err(|_| Error::Bank)?;
                &[]
            }
        }
    };

    let (channel, transport) = access(owner).ok_or(Error::Offline)?;
    let ticket               = channel
                                   .queue_in(transport, payload)
                                   .map_err(|_| Error::Bank)?;
    Ok(Submit::Input(
        ticket,
        split_banks::stage(words, observed.input, channel, ticket)?,
    ))
}

pub struct Batch {
    pub floppy    : Option<Observation<BOT_IN>>,
    pub diagnostic: Option<Observation<DIAGNOSTIC_IN>>,
    pub console   : foreground::Snapshot,
}

pub struct Plans {
    pub floppy    : Option<Submit<BOT_IN>>,
    pub diagnostic: Option<Submit<DIAGNOSTIC_IN>>,
    pub console   : foreground::Plans,
}

/// One packet per ready storage channel and one CDC turn. A waiting
/// interface never spins or consumes the other interface's opportunity.
pub fn poll(
    owner    : &mut Split,
    log      : &mut super::ControllerLog,
    uptime_us: u64,
    words    : &mut Image,
    batch    : Batch,
    sectors  : &mut [Sector; 2],
) -> Result<Plans, Error> {
    if !split_banks::valid(words) {
        return Err(Error::Bank);
    }

    let floppy     = batch
                         .floppy
                         .map(|event| {
                             advance::<BOT_IN, BOT_OUT>(
                                 owner,
                                 words,
                                 FLOPPY,
                                 Split::floppy_io,
                                 event,
                                 &mut sectors[0],
                             )
                         })
                         .transpose()?;
    let diagnostic = batch
                         .diagnostic
                         .map(|event| {
                             advance::<DIAGNOSTIC_IN, DIAGNOSTIC_OUT>(
                                 owner,
                                 words,
                                 DIAGNOSTICS,
                                 Split::diagnostic_io,
                                 event,
                                 &mut sectors[1],
                             )
                         })
                         .transpose()?;
    let prefix     = words.first_chunk_mut().ok_or(Error::Bank)?;
    let console    = foreground::service(owner, log, uptime_us, prefix, batch.console)?;
    Ok(Plans {
        floppy,
        diagnostic,
        console,
    })
}
