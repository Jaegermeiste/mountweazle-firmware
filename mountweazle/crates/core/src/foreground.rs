// SPDX-License-Identifier: MIT
//! One serialized native CDC service turn. Caller holds stopped banks
//! through plan application and dispatches reset before stale completions.
use crate::{
    completion::Ticket,
    composite::Composite,
    native_usb::{BULK_PACKET, CDC_IN, CDC_OUT},
    telemetry::ControllerLog,
};

pub type Rx = Ticket<CDC_OUT>;
pub type Tx = Ticket<CDC_IN>;

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Offline,
    Stale,
    Clock,
    Bank,
}

/// None means hardware still owns this direction. Idle means a stopped
/// bank with no completion. Complete carries the original submission ID.
pub enum Stopped<T> {
    Idle,
    Complete(T),
}

pub struct Turn<'a> {
    pub rx: Option<Stopped<(Rx, &'a [u8])>>,
    pub tx: Option<Stopped<Tx>>,
}

pub struct Submission<'a> {
    pub receive : Option<Rx>,
    pub transmit: Option<(Tx, &'a [u8])>,
}

/// Call once per foreground pass. Always give storage its own turn, even
/// under continuous CDC traffic. No spinning, flash read or synthetic ACK.
/// Copy a returned line synchronously, then retain both tickets until the
/// matching completion or a fully drained bus reset.
pub fn poll<
    'a,
    const CRITICAL: usize,
    const ROUTINE : usize,
    const DEPTH   : usize,
    const PAGE    : usize,
>(
    owner    : &mut impl ConsoleOwner,
    log      : &'a mut ControllerLog<CRITICAL, ROUTINE, DEPTH, PAGE>,
    uptime_us: u64,
    turn     : Turn<'_>,
) -> Result<Submission<'a>, Error> {
    let port = owner.console().ok_or(Error::Offline)?;

    let rx = match turn.rx {
        Some(Stopped::Complete((ticket, packet))) => {
            if packet.len() > usize::from(BULK_PACKET) {
                return Err(Error::Bank);
            }

            Some(ticket)
        }

        _ => None,
    };

    let tx = match turn.tx {
        Some(Stopped::Complete(ticket)) => Some(ticket),
        _                               => None,
    };

    if !port.accepts(rx, tx) {
        return Err(Error::Stale);
    }

    if !log.sample(uptime_us) {
        return Err(Error::Clock);
    }

    if let Some(ticket) = tx
        && !port.sent(ticket)
    {
        return Err(Error::Stale);
    }

    if let Some(Stopped::Complete((ticket, packet))) = turn.rx {
        port.received(ticket, packet, log.pools.diagnostic_state())
            .ok_or(Error::Stale)?;
    }

    let transmit = turn.tx.and_then(|_| port.send_console(&mut log.console));
    let receive  = turn.rx.and_then(|_| port.arm_out());
    Ok(Submission { receive, transmit })
}

/// Share CDC polling without exposing either owner's configuration methods.
pub trait ConsoleOwner {
    fn console(&mut self) -> Option<&mut crate::native_usb::DiagnosticIo>;
}

impl ConsoleOwner for Composite {
    fn console(&mut self) -> Option<&mut crate::native_usb::DiagnosticIo> {
        self.diagnostics()
    }
}
