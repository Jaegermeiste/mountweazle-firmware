// SPDX-License-Identifier: MIT
//! Serialized floppy channel for the split USB foreground. Keep the stopped
//! bank pair at NAK between turns. A reset supersedes any queued completion.
use super::{
    ARM, BLOCK, BOT_IN, BOT_OUT, Error, Event, FLOPPY, Image, Observation, PACKET, Phase, Pipe,
    REPLY_BYTES, Sector, Split, Submit, clear, halt, split_banks,
};
use mountweazle_core::bot::{self, HostTransfer};
use mountweazle_drive_sim::{
    bridge::{Engine, Input, Key, Progress},
    controller::Denied,
    media::Media,
    phy::{Frame, Job},
};

// These opcodes choose a packet buffer only. Protocol owns validation.
const FORMAT_UNIT   : u8 = 0x04;
const MODE_SELECT_10: u8 = 0x55;
const READ_10       : u8 = 0x28;
const READ_12       : u8 = 0xa8;

enum State {
    Wrapper,
    Parameters([u8; 31]),
    Collect(Key),
    Waiting(Key),
    Sending(Option<Key>),
    Status,
}

/// No borrowed command, PMA pointer or sector crosses a turn. The caller
/// retains the same dedicated Sector until reset or the matching CSW ACK.
pub struct Scheduled<M> {
    engine   : Engine<M>,
    state    : State,
    done     : usize,
    registers: (u16, u16),
}

impl<M: Media> Scheduled<M> {
    pub(crate) fn waiting(&self) -> bool {
        matches!(self.state, State::Waiting(_))
    }

    pub fn post_pending(&self) -> bool {
        self.engine.controller().post_pending()
    }

    pub fn new(engine: Engine<M>) -> Self {
        Self {
            engine,
            state    : State::Wrapper,
            done     : 0,
            registers: (0, 0),
        }
    }

    /// Call before a bus or floppy class drain, including on dispatch errors.
    /// The diagnostic interface has its own reset domain.
    pub(crate) fn reset(
        &mut self,
        frame: Frame,
        apply: &mut dyn FnMut(Job) -> bool,
    ) -> Result<(), Error> {
        self.state = State::Wrapper;
        self.engine
            .turn(frame, Input::Reset, apply)
            .map_err(|_| Error::Offline)?;
        Ok(())
    }
}

pub struct Turn<'a, M> {
    pub drive    : &'a mut Scheduled<M>,
    pub frame    : Frame,
    pub uptime_us: u64,
    pub apply    : &'a mut dyn FnMut(Job) -> bool,
}

type Plan = Option<Submit<BOT_IN>>;

impl<M: Media> Turn<'_, M> {
    fn run(&mut self, input: Input<'_>) -> Result<Progress, Error> {
        self.drive
            .engine
            .turn(self.frame, input, self.apply)
            .map_err(|_| Error::Offline)
    }

    /// Cancel work before acknowledging a reset. The caller discards the
    /// captured batch, stops endpoints and drains the same Split owner.
    pub fn bus_reset(self, owner: &mut Split) -> Result<(), Error> {
        owner.bus_reset();
        self.drive.reset(self.frame, self.apply)
    }

    pub fn setup(
        self,
        owner  : &mut Split,
        request: [u8; 8],
    ) -> Result<mountweazle_core::composite::Reply, Error> {
        let reply = owner.setup(request);

        if reply == mountweazle_core::composite::Reply::CancelStorage && request[4] == FLOPPY {
            self.drive.reset(self.frame, self.apply)?;
        }

        Ok(reply)
    }

    /// Control traffic may only revoke outputs, even during POST.
    pub(crate) fn check_safety(&mut self) -> Result<(), Error> {
        self.observe_input(Input::Observe)
    }

    fn observe(&mut self) -> Result<(), Error> {
        self.observe_input(Input::Idle)
    }

    // A pending transfer reports Busy after sampling and publishing safety.
    fn observe_input(&mut self, input: Input<'_>) -> Result<(), Error> {
        match self.drive.engine.turn(self.frame, input, self.apply) {
            Ok(Progress::Idle) | Err(Denied::Busy) => Ok(()),
            _                                      => Err(Error::Offline),
        }
    }

    // Share the dispatcher frame with poll to stay below the stack warning.
    #[inline(always)]
    pub(super) fn service(
        mut self,
        owner : &mut Split,
        words : &mut Image,
        event : Option<Observation<BOT_IN>>,
        sector: &mut Sector,
    ) -> Result<Plan, Error> {
        let (channel, pipe) = owner.floppy_io().ok_or(Error::Offline)?;
        let Some(observed)  = event else {
            if let State::Waiting(key) = self.drive.state {
                let result = self.run(Input::Poll(key, &mut sector.data))?;
                return self.progress(owner, words, sector, result);
            }

            self.observe()?;
            return Ok(None);
        };
        self.drive.registers = (observed.input, observed.output);

        match observed.event {
            Event::Command => {
                let (packet, len) =  split_banks::receive(words, observed.output, channel, pipe)?;
                let bytes         = &packet[..len];

                match self.drive.state {
                    State::Wrapper => self.wrapper(owner, words, sector, bytes),

                    State::Parameters(_) | State::Collect(_) => {
                        self.payload(owner, words, sector, bytes)
                    }

                    _ => Err(Error::Stale),
                }
            }

            Event::Ack(ticket) => {
                self.observe()?;
                let Some(length) = channel.sent(pipe, ticket, true).map_err(|_| Error::Stale)?
                else {
                    self.drive.state = State::Wrapper;
                    return self.arm(owner, words);
                };
                let State::Sending(next) = self.drive.state else {
                    return Err(Error::Stale);
                };
                sector.next += length;

                if sector.next < sector.end {
                    return self.send(owner, words, &sector.data[sector.next..sector.end]);
                }

                if let Some(key) = next {
                    self.drive.state = State::Waiting(key);
                    return Ok(None);
                }

                self.finish(owner, words, true)
            }

            Event::Clear(address) => {
                self.observe()?;
                clear(channel, pipe, words, &observed, address)?;

                match pipe.phase() {
                    Phase::ClearOutAfterReset => Ok(None),
                    Phase::AwaitCommand       => self.arm(owner, words),
                    _                         => self.send(owner, words, &[]),
                }
            }
        }
    }

    fn wrapper(
        &mut self,
        owner : &mut Split,
        words : &mut Image,
        sector: &mut Sector,
        bytes : &[u8],
    ) -> Result<Plan, Error> {
        self.drive.done = 0;
        let Ok((_, mut command)) = owner.command(FLOPPY, bytes) else {
            self.observe()?;
            return self.send(owner, words, &[]);
        };

        // Only descriptor FORMAT and MODE SELECT need parameters
        // before admission. Never buffer a host-sized allocation.
        if let HostTransfer::Out(length) = command.transfer
            && matches!(command.cdb[0], FORMAT_UNIT | MODE_SELECT_10)
            && length as usize <= REPLY_BYTES
        {
            self.observe()?;
            self.drive.state = State::Parameters(bytes.try_into().map_err(|_| Error::Bank)?);
            sector.next      = 0;
            sector.end       = length as usize;
            owner
                .floppy_io()
                .ok_or(Error::Offline)?
                .1
                .plan(HostTransfer::Out(length))
                .map_err(|_| Error::Bank)?;
            return self.arm(owner, words);
        }

        let capacity = match command.transfer {
            HostTransfer::In(length) if !matches!(command.cdb[0], READ_10 | READ_12) => {
                // Only the reply prefix needs storage. The transport retains
                // the full host allocation for short termination and CSW residue.
                let capacity = (length as usize).min(REPLY_BYTES);
                command.transfer = HostTransfer::In(capacity as u32);
                capacity
            }

            _ => 0,
        };

        let result = self.run(Input::Submit(&command, &mut sector.data[..capacity]))?;

        let intent = match result {
            Progress::Pending(_)                     => command.transfer,
            Progress::Complete(length) if length > 0 => HostTransfer::In(length as u32),
            _                                        => HostTransfer::None,
        };

        let output = matches!(intent, HostTransfer::Out(_));
        owner
            .floppy_io()
            .ok_or(Error::Offline)?
            .1
            .plan(intent)
            .map_err(|_| Error::Bank)?;

        if let Progress::Pending(key) = result
            && output
        {
            return self.collect(owner, words, sector, key);
        }

        self.progress(owner, words, sector, result)
    }

    fn payload(
        &mut self,
        owner : &mut Split,
        words : &mut Image,
        sector: &mut Sector,
        bytes : &[u8],
    ) -> Result<Plan, Error> {
        let len = bytes.len();

        if len != PACKET.min(sector.end - sector.next) {
            if let State::Collect(key) = self.drive.state {
                self.run(Input::Cancel(key))?;
            } else if let State::Parameters(packet) = self.drive.state {
                // A truncated parameter list must leave sense on this LUN.
                let command = bot::decode(&packet, 1).map_err(|_| Error::Bank)?;

                if !matches!(
                    self.run(Input::Submit(&command, &mut []))?,
                    Progress::Failed(..)
                ) {
                    return Err(Error::Bank);
                }
            }

            return self.finish(owner, words, false);
        }

        sector.data[sector.next..sector.next + len].copy_from_slice(bytes);
        sector.next += len;

        if sector.next < sector.end {
            self.observe()?;
            return self.arm(owner, words);
        }

        if let State::Parameters(packet) = self.drive.state {
            let command = bot::decode(&packet, 1).map_err(|_| Error::Bank)?;
            let result  = self.run(Input::Submit(&command, &mut sector.data[..sector.end]))?;
            return self.progress(owner, words, sector, result);
        }

        let State::Collect(key) = self.drive.state else {
            return Err(Error::Bank);
        };
        self.observe()?;
        self.drive.state = State::Waiting(key);
        Ok(None)
    }

    fn collect(
        &mut self,
        owner : &mut Split,
        words : &Image,
        sector: &mut Sector,
        key   : Key,
    ) -> Result<Plan, Error> {
        self.drive.state = State::Collect(key);
        sector.next      = 0;
        sector.end       = BLOCK;
        self.arm(owner, words)
    }

    fn arm(&self, owner: &mut Split, words: &Image) -> Result<Plan, Error> {
        let (channel, pipe) = owner.floppy_io().ok_or(Error::Offline)?;

        if !channel.may_arm_out(pipe) {
            return Err(Error::Bank);
        }

        Ok(Some(Submit::Output(split_banks::plan(
            words,
            self.drive.registers.1,
            BOT_OUT,
            ARM,
        )?)))
    }

    fn progress(
        &mut self,
        owner : &mut Split,
        words : &mut Image,
        sector: &mut Sector,
        result: Progress,
    ) -> Result<Plan, Error> {
        let (next, total) = match result {
            Progress::Pending(key) => {
                self.drive.state = State::Waiting(key);
                return Ok(None);
            }

            Progress::Failed(_, _)        => return self.finish(owner, words, false),
            Progress::Sector(key, length) => (Some(key), length),
            Progress::Complete(length)    => (None, length),
            Progress::Idle                => return Err(Error::Bank),
        };

        let bytes = total
                        .checked_sub(self.drive.done)
                        .filter(|length| *length <= BLOCK)
                        .ok_or(Error::Bank)?;
        self.drive.done = total;
        let pipe = owner.floppy_io().ok_or(Error::Offline)?.1;

        match pipe.phase() {
            Phase::Transfer(Pipe::Out) => {
                // OUT residue changes only after the backend accepts the sector.
                pipe.progress(Pipe::Out, bytes as u32)
                    .map_err(|_| Error::Bank)?;

                if let Some(key) = next {
                    return self.collect(owner, words, sector, key);
                }
            }

            Phase::Transfer(Pipe::In) => {
                self.drive.state = State::Sending(next);
                sector.next      = 0;
                sector.end       = bytes;
                return self.send(owner, words, &sector.data[..bytes]);
            }

            Phase::Execute => {}
            _              => return Err(Error::Bank),
        }

        self.finish(owner, words, true)
    }

    fn finish(
        &mut self,
        owner  : &mut Split,
        words  : &mut Image,
        success: bool,
    ) -> Result<Plan, Error> {
        owner
            .floppy_io()
            .ok_or(Error::Offline)?
            .1
            .finish(success)
            .map_err(|_| Error::Bank)?;
        self.drive.state = State::Status;
        self.send(owner, words, &[])
    }

    fn send(&self, owner: &mut Split, words: &mut Image, data: &[u8]) -> Result<Plan, Error> {
        let (channel, pipe) = owner.floppy_io().ok_or(Error::Offline)?;
        let (input, output) = self.drive.registers;

        if matches!(pipe.phase(), Phase::HaltBoth | Phase::HaltForStatus(_)) {
            return halt::<BOT_IN, BOT_OUT>(
                words,
                &Observation {
                    input,
                    output,
                    event: Event::Command,
                },
                pipe.phase(),
            )
            .map(Some);
        }

        let ticket = channel
                         .queue_in(pipe, &data[..data.len().min(PACKET)])
                         .map_err(|_| Error::Bank)?;
        Ok(Some(Submit::Input(
            ticket,
            split_banks::stage(words, input, channel, ticket)?,
        )))
    }
}
