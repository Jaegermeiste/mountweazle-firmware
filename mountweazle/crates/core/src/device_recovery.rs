// SPDX-License-Identifier: MIT
//! EXP-08 device-originated, file-only recovery. No clock, UID or host fallback.
//! Hold exclusive receipt ownership. Drop the attempt on reset, remount,
//! regeneration or any change to the selected device or receipt state.
use crate::{
    diagnostic_fat::{Volume, Workspace},
    diagnostic_store::{self, Bank},
    status_submission::{Challenge, Context, History, RESPONSE_BYTES, Recovery, history},
};

    const RESPONSE_FILE: &[u8; 11] = b"CONFIRM TXT";
pub const SUSPENDED    : &[u8]     =
    b"Receipt recovery required. Device freshness unavailable. Maintenance suspended.\r\n";

/// The device integration must supply two independent, previously unused
/// values per attempt, including across power loss. Consume both even on
/// failure. A raw clock capture or host input is never a qualified source.
pub trait DeviceSource {
    fn take_pair(&mut self) -> Option<[Context; 2]>;
}

/// Only available implementation until hardware qualification.
pub struct Unavailable;

impl DeviceSource for Unavailable {
    fn take_pair(&mut self) -> Option<[Context; 2]> {
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    State,
    Source,
    Staging,
    Stale,
    Confirmation,
}

pub struct Attempt<'a> {
    challenge: Challenge<'a>,
    context  : Context,
    baseline : u32,
}

impl<'a> Attempt<'a> {
    /// Call at a safe snapshot boundary after staging recovery. Do not issue
    /// a prompt over damaged, ambiguous or exhausted staging.
    pub fn start(
        slots : [&'a [u8]; 2],
        banks : [&Bank; 2],
        source: &mut impl DeviceSource,
    ) -> Result<Self, Error> {
        if     slots[0].len() >  crate::record::PAGE_BYTES
            || slots[0].len() != slots[1].len()
            || history(slots) != History::RecoveryRequired
        {
            return Err(Error::State);
        }

        let baseline = match diagnostic_store::newest(banks).map_err(|_| Error::Staging)? {
            Some((_, u32::MAX))   => return Err(Error::Staging),
            Some((_, generation)) => generation,

            None if banks
                .iter()
                .all(|bank| bank.iter().flatten().all(|&byte| byte == 0xff)) =>
            {
                0
            }

            None => return Err(Error::Staging),
        };

        let [nonce, context] = source.take_pair().ok_or(Error::Source)?;

        if nonce == context
            || context == [0; size_of::<Context>()]
            || context == [0xff; size_of::<Context>()]
            || slots.iter().any(|slot| {
                slot.windows(context.len())
                    .any(|window| window == nonce || window == context)
            })
        {
            return Err(Error::Source);
        }

        let challenge = Challenge::new(slots, nonce).map_err(|_| Error::Source)?;
        Ok(Self {
            challenge,
            context,
            baseline,
        })
    }

    /// Show in a protected snapshot. Never publish the next context here.
    pub fn prompt(&self) -> [u8; RESPONSE_BYTES] {
        self.challenge.prompt()
    }

    /// Only on explicit submission after durable acknowledgement. Rebuild the
    /// checked view from committed bytes in caller-owned, idle scratch space.
    /// Never call from a restore or file-close event. Consume on any outcome.
    pub fn confirm<'b>(
        self,
        banks  : [&Bank; 2],
        scratch: &mut Workspace,
        image  : &'b mut [u8],
    ) -> Result<Recovery<'b>, Error> {
        let mut volume     = Volume::new(b"", b"", scratch).map_err(|_| Error::Staging)?;
        let     generation = diagnostic_store::restore(&mut volume, banks)
                                 .map_err(|_| Error::Staging)?
                                 .ok_or(Error::Stale)?;

        if generation <= self.baseline {
            return Err(Error::Stale);
        }

        let mut line       = [0; RESPONSE_BYTES];
        let     line_bytes = volume
                                 .staged_file(RESPONSE_FILE, &mut line)
                                 .map_err(|_| Error::Staging)?;
        self.challenge
            .confirm(&line[..line_bytes], self.context, image)
            .map_err(|_| Error::Confirmation)
    }
}
