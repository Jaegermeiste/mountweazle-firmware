// SPDX-License-Identifier: MIT
//! Unicorn-only register replay. Shared by direct register and vector startup tests.
#![no_std]
#![no_main]

#[path = "../../crates/drive-sim/tests/simulation/phy/commands/fixture.rs"]
pub mod fixture;
use core::{mem::MaybeUninit, num::NonZeroU32};
use mountweazle_core::{
    diagnostic_fat::{Volume, Workspace},
    journal_pools::JournalPools,
    scsi::Medium,
    settings,
    split_usb::{Attachment, SPLIT_PMA_BYTES},
};
use mountweazle_drive_sim::{
    media::{Disk, Slot},
    phy::{Frame, Job},
};
use scheduled_usb::{
    ControllerLog,
    split_fixture::{Fixture, binding::Binding},
    split_loop::{Sector, scheduled::Scheduled},
};

// The emulator independently checks the vector base and application span.
const _: () = assert!(mountweazle_core::flash_layout::APP_BASE == 0x0800_4000);
const _: () = assert!(mountweazle_core::flash_layout::APP_BYTES == 128 * 1024);

type Driver = Binding<Disk<'static>, fn() -> Frame, fn(Job) -> bool>;

struct State {
    fixture  : MaybeUninit<Fixture>,
    driver   : MaybeUninit<Driver>,
    slots    : [[Slot; 2]; 2],
    sectors  : [Sector; 2],
    workspace: Workspace,
    log      : MaybeUninit<ControllerLog>,
}

// Both emulator links reserve disjoint, aligned regions for these symbols.
unsafe extern "C" {
    static mut _control: [u32; 8];
    static mut _fixture: [u64; 4096];
}

const CLOCK: *mut u32 = (&raw mut _control).cast();

core::arch::global_asm!(".global fixture_bytes", ".equ fixture_bytes, {size}", size = const size_of::<State>());

fn sample() -> Frame {
    // SAFETY: private aligned word supplied by the virtual clock.
    let mut frame = fixture::frame(u64::from(unsafe { CLOCK.read_volatile() }));

    // SAFETY: adjacent private input supplied by the emulator.
    if unsafe { CLOCK.add(3).read_volatile() } != 0 {
        for (pins, _) in frame.units.iter_mut().flatten() {
            pins.protected_n = 0;
        }
    }

    frame
}

fn publish(job: Job) -> bool {
    // SAFETY: one aligned output word observed by the emulator after return.
    unsafe {
        CLOCK
            .add(1)
            .write_volatile(u32::from(job.select) | (u32::from(job.transfer) << 8))
    };
    job.select <= 2 && (job.transfer == 0 || job.select != 0)
}

// SAFETY: invoked once with a fresh 32 KiB area and disjoint output words.
#[unsafe(no_mangle)]
pub extern "C" fn matrix_entry(ufi: u32) -> u32 {
    const _: () = assert!(size_of::<State>() <= 32768 && align_of::<State>() <= 8);
    // SAFETY: exclusive aligned emulator arena. Initialize in place before
    // constructing any references. Slots contain Rust types with niches.
    let state = (&raw mut _fixture).cast::<State>();
    let state = unsafe {
        (&raw mut (*state).slots).write([[Slot::EMPTY; 2]; 2]);
        (&raw mut (*state).sectors).write([Sector::EMPTY, Sector::EMPTY]);
        (&raw mut (*state).workspace).write(Workspace::empty());
        &mut *state
    };
    let ufi             =  ufi != 0;
    let config          =  settings::validate(
                               if ufi { fixture::UFI } else { fixture::SCSI }.as_bytes(),
                               &[Some(8..=20), Some(8..=20)],
                           )
                           .unwrap();
    let attachment      =  Attachment::plan(
                               &config,
                               [Some(Medium::Synthetic1440), Some(Medium::Synthetic720)],
                               [1; 16],
                               [2; 16],
                               false,
                               SPLIT_PMA_BYTES,
                           )
                           .unwrap();
    let [first, second] = &mut state.slots;
    let driver          =  state.driver.write(Binding {
                               drive: Scheduled::new(fixture::engine(ufi, first, second)),
                               sample,
                               apply: publish,
                           });
    let volume  = Volume::new(b"irq", b"", &mut state.workspace).unwrap();
    let fixture = driver
                      .bind(&mut state.fixture, attachment, &mut state.sectors, volume)
                      .unwrap();
    let log     = state.log.write(ControllerLog::new(
                      1,
                      JournalPools::new(NonZeroU32::MIN, 1).unwrap(),
                  ));
    // SAFETY: return the opaque, stable log address to the emulator.
    unsafe { CLOCK.add(2).write_volatile(core::ptr::from_mut(log) as u32) };
    core::ptr::from_mut(fixture) as u32
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: stop the isolated replay on the first failed invariant.
    unsafe { core::arch::asm!("bkpt #0", options(noreturn)) }
}
