// SPDX-License-Identifier: MIT
//! Shared host/Thumb configuration C foreground bridge. Register snapshots
//! must be serialized against IRQ/reset, after CTR consumption. A bank error
//! requires a drain/reset. Do not apply a partial plan or retry a retired ACK.
use mountweazle_core::{
    foreground::ConsoleOwner,
    foreground::{self, Error, Rx, Stopped, Turn, Tx},
    native_usb::{BULK_PACKET, CDC_IN, CDC_OUT},
    telemetry::ControllerLog,
};

pub type Pma = [u32; 512 / 2]; // One logical halfword per CPU word.
unsafe extern "C" {
    fn mw_cdc_plan(pma: *const u32, snapshot: u16, endpoint: u8) -> u16;
    fn mw_cdc_read_out(pma: *const u32, data: *mut u8, capacity: u32, length: *mut u32) -> bool;
    fn mw_cdc_stage_in(pma: *mut u32, data: *const u8, length: u32) -> bool;
}

pub struct Bank<T> {
    pub register: u16,
    pub state   : Stopped<T>,
}

pub struct Snapshot {
    pub rx: Option<Bank<Rx>>,
    pub tx: Option<Bank<Tx>>,
}

/// Apply each nonempty plan once before leaving the serialized turn.
/// Save the ticket with that transfer, never reconstruct it on completion.
#[derive(Debug)]
pub struct Plans {
    pub rx: Option<(Rx, u16)>,
    pub tx: Option<(Tx, u16)>,
}

fn plan<T>(words: &Pma, bank: &Option<Bank<T>>, endpoint: u8) -> Result<u16, Error> {
    let Some(stopped) = bank else {
        return Ok(0);
    };
    // SAFETY: complete, aligned, exclusively stopped PMA image. No pointer escapes.
    let write = unsafe { mw_cdc_plan(words.as_ptr(), stopped.register, endpoint) };

    if write == 0 {
        Err(Error::Bank)
    } else {
        Ok(write)
    }
}

// A host fixture supplies an already serialized post-stop readback. Reuse
// the exact configuration C validator, but never apply its re-arm plan.
#[cfg(test)]
pub(super) fn stopped_out(words: &Pma, register: u16) -> bool {
    let observed = Bank {
        register,
        state: Stopped::<Rx>::Idle,
    };
    plan(words, &Some(observed), CDC_OUT).is_ok()
}

pub fn service<
    const CRITICAL: usize,
    const ROUTINE : usize,
    const DEPTH   : usize,
    const PAGE    : usize,
>(
    owner    : &mut impl ConsoleOwner,
    log      : &mut ControllerLog<CRITICAL, ROUTINE, DEPTH, PAGE>,
    uptime_us: u64,
    words    : &mut Pma,
    snapshot : Snapshot,
) -> Result<Plans, Error> {
    owner.console().ok_or(Error::Offline)?;
    let     rx_plan = plan(words, &snapshot.rx, CDC_OUT)?;
    let     tx_plan = plan(words, &snapshot.tx, CDC_IN)?;
    let mut packet  = [0; BULK_PACKET as usize];

    let rx = match snapshot.rx.map(|bank| bank.state) {
        Some(Stopped::Complete(ticket)) => {
            let mut length = 0;

            // SAFETY: disjoint full PMA image, packet and length. C bounds
            // the synchronous copy to capacity and retains no references.
            if !unsafe {
                mw_cdc_read_out(
                    words.as_ptr(),
                    packet.as_mut_ptr(),
                    u32::from(BULK_PACKET),
                    &mut length,
                )
            } {
                return Err(Error::Bank);
            }

            Some(Stopped::Complete((
                ticket,
                packet.get(..length as usize).ok_or(Error::Bank)?,
            )))
        }

        Some(Stopped::Idle) => Some(Stopped::Idle),
        None                => None,
    };

    let turn = Turn {
        rx,
        tx: snapshot.tx.map(|bank| bank.state),
    };
    let submission = foreground::poll(owner, log, uptime_us, turn)?;

    let tx = if let Some((ticket, line)) = submission.transmit {
        // SAFETY: only the validated stopped IN bank and its count change.
        // The borrowed line stays live for the complete synchronous copy.
        if !unsafe { mw_cdc_stage_in(words.as_mut_ptr(), line.as_ptr(), line.len() as u32) } {
            return Err(Error::Bank);
        }

        Some((ticket, tx_plan))
    } else {
        None
    };

    Ok(Plans {
        rx: submission.receive.map(|ticket| (ticket, rx_plan)),
        tx,
    })
}
