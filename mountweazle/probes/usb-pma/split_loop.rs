// SPDX-License-Identifier: MIT
//! Bounded split foreground dispatch for scheduled or synthetic media.
//! The IRQ owner freezes all stopped banks through plan application. Reset
//! supersedes a batch. Discard every plan and drain on a bank or ticket error.
use super::{
    foreground,
    split_banks::{self, Image},
};
use mountweazle_core::{
    backup_identity::Role,
    bot::CDB_OFFSET,
    bulk_io::{Channel, PACKET},
    completion::Ticket,
    foreground::Error,
    native_usb::{BOT_IN, BOT_OUT},
    scsi::{BLOCK, Medium, Operation, REPLY_BYTES, Sense},
    split_usb::{DIAGNOSTIC_IN, DIAGNOSTIC_OUT, DIAGNOSTICS, FLOPPY, Split},
    transport::{Phase, Pipe, Transport},
};

#[cfg(split_scheduled)]
#[path = "split_scheduled.rs"]
pub mod scheduled;

#[cfg(split_ram)]
#[path = "split_scratch.rs"]
pub(super) mod scratch;

const HALT: u32 = 1;
const ARM : u32 = 3;

/// An absent observation means hardware still owns the bank. Never reconstruct an ACK
/// from the current endpoint number after the interrupt.
pub enum Event<const TX: u8> {
    Command,
    Clear(u8),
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
    Halt(u16, u16),
}

type Access<const TX: u8, const RX: u8> =
    fn(&mut Split) -> Option<(&mut Channel<TX, RX>, &mut Transport)>;

/// Frozen media and independent pending sense for each logical role.
pub struct Source<'a> {
    #[cfg(split_ram)]
    pub scratch   : &'a mut [scratch::Overlay; 2],
    pub senses    : &'a mut [Sense; 3],
    pub attachment: &'a mountweazle_core::split_usb::Attachment,
    #[cfg(split_diag)]
    pub stage : &'a mut scratch::Stage,
    pub volume: &'a mut super::Volume<'static>,
}

// Reply cursors stay below the first block boundary. Reads end on block boundaries.
const _: () = assert!(REPLY_BYTES < BLOCK && BLOCK.is_multiple_of(PACKET));
const MEDIA: [Medium; 2] = [Medium::Synthetic1440, Medium::Synthetic720];

/// The emulator provides zeroed storage. Keep only integer fields here.
/// One sector per channel suffices regardless of the requested block count.
#[repr(C)]
pub struct Sector {
    data              : [u8; BLOCK],
    next              : usize,
    end               : usize,
    drive_b           : usize,
    clear_after_status: usize,
}

impl Sector {
    #[cfg(split_scheduled)]
    pub const EMPTY: Self = Self {
        data              : [0; BLOCK],
        next              : 0,
        end               : 0,
        drive_b           : 0,
        clear_after_status: 0,
    };

    fn chunk(&mut self, source: &Source, diagnostic: bool) -> Result<&[u8], Error> {
        let offset = self.next % BLOCK;

        if offset == 0 {
            let lba = (self.next / BLOCK) as u32;

            if diagnostic {
                source
                    .attachment
                    .layout()
                    .ok_or(Error::Offline)?
                    .read(source.volume, lba, &mut self.data)
                    .map_err(|_| Error::Bank)?;
            } else {
                MEDIA
                    .get(self.drive_b)
                    .ok_or(Error::Bank)?
                    .synthetic_sector(lba, &mut self.data)
                    .map_err(|_| Error::Bank)?;
                #[cfg(split_ram)]
                source.scratch[self.drive_b].read(lba, &mut self.data);
            }
        }

        self.data.get(offset..offset + PACKET).ok_or(Error::Bank)
    }
}

// A phase error or invalid wrapper stops both banks until class reset.
// A normal short transfer stalls only the selected data endpoint until clear.
fn halt<const TX: u8, const RX: u8>(
    words   : &Image,
    observed: &Observation<TX>,
    phase   : Phase,
) -> Result<Submit<TX>, Error> {
    #[cfg(mw_private_sram)]
    if TX == DIAGNOSTIC_IN {
        crate::diagnostic_trace::halt(phase);
    }

    let input  = || split_banks::plan(words, observed.input, TX, HALT);
    let output = || split_banks::plan(words, observed.output, RX, HALT);

    match phase {
        Phase::HaltForStatus(Pipe::In)  => Ok(Submit::Halt(input()?, 0)),
        Phase::HaltForStatus(Pipe::Out) => Ok(Submit::Halt(output()?, 0)),
        Phase::HaltBoth                 => Ok(Submit::Halt(input()?, output()?)),
        _                               => Err(Error::Bank),
    }
}

// Event::Clear already denotes a confirmed EP0 status ACK with DATA0
// readback. Reconstruct the matching stopped register for the PMA validator.
fn clear<const TX: u8, const RX: u8>(
    channel  : &mut Channel<TX, RX>,
    transport: &mut Transport,
    words    : &Image,
    observed : &Observation<TX>,
    address  : u8,
) -> Result<(), Error> {
    let clear = channel
                    .begin_clear(transport, [2, 1, 0, 0, address, 0, 0, 0])
                    .map_err(|_| Error::Bank)?;

    let nak = if address == TX {
        observed.input
    } else {
        observed.output
    };

    let halted = nak ^ if address == TX { 0x70 } else { 0x7000 };
    let change = split_banks::plan(words, halted, address, 2)?;
    channel
        .finish_clear(transport, clear, halted ^ (change & 0x7070) == nak, true)
        .map_err(|_| Error::Bank)?;
    Ok(())
}

fn advance<const TX: u8, const RX: u8>(
    owner    : &mut Split,
    words    : &mut Image,
    interface: u8,
    access   : Access<TX, RX>,
    observed : Observation<TX>,
    sector   : &mut Sector,
    source   : &mut Source,
) -> Result<Submit<TX>, Error> {
    let (channel, transport) = access(owner).ok_or(Error::Offline)?;

    let payload: &[u8] = match observed.event {
        #[cfg(split_ram)]
        Event::Command if transport.phase() == Phase::Transfer(Pipe::Out) => {
            let (packet, size) = split_banks::receive(words, observed.output, channel, transport)?;

            let more = match interface {
                FLOPPY => scratch::accept(source, sector, transport, &packet[..size])?,

                #[cfg(split_diag)]
                DIAGNOSTICS => {
                    scratch::accept_diagnostic(source, sector, transport, &packet[..size])?
                }

                _ => return Err(Error::Bank),
            };

            if more {
                return Ok(Submit::Output(split_banks::plan(
                    words,
                    observed.output,
                    RX,
                    ARM,
                )?));
            }

            &[]
        }

        Event::Command => {
            sector.next = 0;
            sector.end  = 0;
            let (packet, size) = split_banks::receive(words, observed.output, channel, transport)?;

            #[cfg(mw_private_sram)]
            if interface == DIAGNOSTICS {
                crate::diagnostic_trace::command(&packet[..size]);
            }

            // While awaiting a CBW there is no active sector. Keep command
            // replies in this same bank through the final IN completion.
            let reply              = sector
                                         .data
                                         .first_chunk_mut::<REPLY_BYTES>()
                                         .ok_or(Error::Bank)?;
            let Ok((role, result)) =
                owner.prepare(interface, &packet[..size], MEDIA, *source.senses, reply)
            else {
                let phase = access(owner).ok_or(Error::Offline)?.1.phase();
                return halt::<TX, RX>(words, &observed, phase);
            };

            let index = match role {
                Role::DriveA      => 0,
                Role::DriveB      => 1,
                Role::Diagnostics => 2,
            };

            #[cfg(split_ram)]
            let result = if interface == FLOPPY {
                source.scratch.get(index).ok_or(Error::Bank)?.prepare(
                    &packet[..size],
                    result,
                    reply,
                )
            } else {
                #[cfg(split_diag)]
                let result = scratch::prepare_diagnostic(&packet[..size], result, reply);
                result
            };

            let pipe = access(owner).ok_or(Error::Offline)?.1;

            // A rejected no-data command still earns a failed CSW. Never
            // credit data on errors or bypass the transport's halt policy.
            let (operation, success) = match result {
                Ok(operation) => (operation, true),

                Err(reason) => {
                    source.senses[index] = reason;
                    (Operation::Ready, false)
                }
            };

            sector.clear_after_status = if success && operation.retires_sense(packet[CDB_OFFSET]) {
                index
            } else {
                source.senses.len()
            };

            pipe.plan(operation.transfer()).map_err(|_| Error::Bank)?;

            if matches!(pipe.phase(), Phase::HaltForStatus(_)) {
                sector.clear_after_status = source.senses.len();
                return halt::<TX, RX>(words, &observed, pipe.phase());
            }

            if pipe.phase() == Phase::StatusReady {
                sector.clear_after_status = source.senses.len();
                &[]
            } else {
                match operation {
                    Operation::Ready | Operation::Reply(0) | Operation::Sense(0) => {
                        pipe.finish(success).map_err(|_| Error::Bank)?;
                        &[]
                    }

                    Operation::Reply(length) | Operation::Sense(length) => {
                        if length > REPLY_BYTES {
                            return Err(Error::Bank);
                        }

                        sector.end = length;
                        &sector.data[..length.min(PACKET)]
                    }

                    #[cfg(split_ram)]
                    Operation::Write { start, bytes }
                        if pipe.phase() == Phase::Transfer(Pipe::Out) =>
                    {
                        match interface {
                            FLOPPY => {
                                sector.next    = start;
                                sector.end     = start.checked_add(bytes).ok_or(Error::Bank)?;
                                sector.drive_b = index;
                            }

                            #[cfg(split_diag)]
                            DIAGNOSTICS => {
                                // A fresh OUT always overwrites from byte zero, even after reset.
                                source.stage.offset = start;
                                sector.next         = 0;
                                sector.end          = bytes;
                            }

                            _ => return Err(Error::Bank),
                        }

                        return Ok(Submit::Output(split_banks::plan(
                            words,
                            observed.output,
                            RX,
                            ARM,
                        )?));
                    }

                    Operation::Read { start, bytes }
                        if bytes > 0 && bytes.is_multiple_of(BLOCK) =>
                    {
                        if !matches!(pipe.phase(), Phase::Transfer(_)) {
                            return Err(Error::Bank);
                        }

                        sector.next    = start;
                        sector.end     = start.checked_add(bytes).ok_or(Error::Bank)?;
                        sector.drive_b = usize::from(role == Role::DriveB);
                        sector.chunk(source, interface == DIAGNOSTICS)?
                    }

                    _ => return Err(Error::Bank),
                }
            }
        }

        Event::Clear(address) => {
            clear(channel, transport, words, &observed, address)?;
            &[]
        }

        Event::Ack(ticket) => {
            let Some(sent) = channel
                .sent(transport, ticket, true)
                .map_err(|_| Error::Stale)?
            else {
                if !channel.may_arm_out(transport) {
                    return halt::<TX, RX>(words, &observed, transport.phase());
                }

                // A reset or stale completion must not consume pending sense.
                if let Some(saved) = source.senses.get_mut(sector.clear_after_status) {
                    *saved = Sense::default();
                }

                return Ok(Submit::Output(split_banks::plan(
                    words,
                    observed.output,
                    RX,
                    ARM,
                )?));
            };

            if sent != PACKET.min(sector.end.saturating_sub(sector.next)) {
                return Err(Error::Bank);
            }

            sector.next += sent;

            if sector.next < sector.end {
                if sector.end < BLOCK {
                    &sector.data[sector.next..sector.end]
                } else {
                    sector.chunk(source, interface == DIAGNOSTICS)?
                }
            } else {
                transport.finish(true).map_err(|_| Error::Bank)?;
                &[]
            }
        }
    };

    let (channel, transport) = access(owner).ok_or(Error::Offline)?;

    if matches!(transport.phase(), Phase::HaltForStatus(_)) {
        return halt::<TX, RX>(words, &observed, transport.phase());
    }

    let ticket = channel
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
#[cfg_attr(split_scheduled, inline(always))]
pub fn poll(
    owner: &mut Split,
    log  : &mut super::ControllerLog,
    #[cfg(not(split_scheduled))] uptime_us: u64,
    words  : &mut Image,
    batch  : Batch,
    sectors: &mut [Sector; 2],
    source : &mut Source,
    #[cfg(split_scheduled)] drive: scheduled::Turn<'_, impl mountweazle_drive_sim::media::Media>,
) -> Result<Plans, Error> {
    if !split_banks::valid(words) {
        return Err(Error::Bank);
    }

    #[cfg(split_scheduled)]
    let uptime_us = drive.uptime_us;
    #[cfg(split_scheduled)]
    let floppy = drive.service(owner, words, batch.floppy, &mut sectors[0])?;
    #[cfg(not(split_scheduled))]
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
                                 source,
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
                                 source,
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
