// SPDX-License-Identifier: MIT
//! Bind one scheduler to one serialized register owner. The IRQ never
//! borrows this state. Sample time and safety together in thread mode.
use super::super::split_loop::{
    self, Batch, Plans, Sector, Source,
    scheduled::{Scheduled, Turn},
};
use super::{ControllerLog, Fixture, Image, start_ports};
use core::mem::MaybeUninit;
use mountweazle_core::{
    diagnostic_fat::Volume,
    foreground::Error,
    split_usb::{Attachment, Split},
};
use mountweazle_drive_sim::{
    media::Media,
    phy::{Frame, Job},
};

pub struct Binding<M, Sample, Apply> {
    pub drive : Scheduled<M>,
    pub sample: Sample,
    pub apply : Apply,
}

// Erase only the concrete media and board callback types at the C ABI.
// The owner retains this binding through class and bus resets.
pub(super) trait Backend {
    fn waiting(&self) -> bool;
    fn cancel(&mut self) -> bool;
    fn observe(&mut self) -> bool;
    fn poll(
        &mut self,
        owner  : &mut Split,
        log    : &mut ControllerLog,
        words  : &mut Image,
        batch  : Batch,
        sectors: &mut [Sector; 2],
        source : &mut Source,
    ) -> Result<Plans, Error>;
}

impl<M: Media, Sample: FnMut() -> Frame, Apply: FnMut(Job) -> bool> Backend
    for Binding<M, Sample, Apply>
{
    fn waiting(&self) -> bool {
        self.drive.waiting()
    }

    // Control and notification packets also consume a scheduler turn.
    // Check safety without advancing POST or a pending transfer.
    fn observe(&mut self) -> bool {
        self.turn().check_safety().is_ok()
    }

    fn cancel(&mut self) -> bool {
        self.drive.reset((self.sample)(), &mut self.apply).is_ok()
    }

    fn poll(
        &mut self,
        owner  : &mut Split,
        log    : &mut ControllerLog,
        words  : &mut Image,
        batch  : Batch,
        sectors: &mut [Sector; 2],
        source : &mut Source,
    ) -> Result<Plans, Error> {
        split_loop::poll(owner, log, words, batch, sectors, source, self.turn())
    }
}

impl<M: Media, Sample: FnMut() -> Frame, Apply: FnMut(Job) -> bool> Binding<M, Sample, Apply> {
    fn turn(&mut self) -> Turn<'_, M> {
        let frame = (self.sample)();
        Turn {
            drive: &mut self.drive,
            frame,
            uptime_us: frame.now_ms.saturating_mul(1000),
            apply    : &mut self.apply,
        }
    }

    /// Use the same settings snapshot for the attachment and scheduler.
    /// Caller supplies permanent storage and passes an initialized log at dispatch.
    pub fn bind(
        &'static mut self,
        slot      : &'static mut MaybeUninit<Fixture>,
        attachment: Attachment,
        sectors   : &'static mut [Sector; 2],
        volume    : Volume<'static>,
    ) -> Option<&'static mut Fixture> {
        if start_ports(slot, attachment, sectors, volume, self) == 0 {
            return None;
        }

        // SAFETY: start_ports writes the entire slot on success.
        Some(unsafe { slot.assume_init_mut() })
    }
}
