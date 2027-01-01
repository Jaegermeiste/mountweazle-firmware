// SPDX-License-Identifier: MIT
//! Unicorn-only smoke test. No reset vector, hardware startup or MMIO.
#![no_std]
#![no_main]

#[path = "../../crates/drive-sim/tests/simulation/phy/commands/fixture.rs"]
mod fixture;

// SAFETY: unique linker entry invoked once by replay.py on a fresh stack.
#[unsafe(no_mangle)]
pub extern "C" fn matrix_entry() -> u32 {
    let mut sink = |job: mountweazle_drive_sim::phy::Job| {
        job.select <= 2 && (job.transfer == 0 || job.select != 0)
    };

    let scsi = fixture::matrix(false, &mut sink);
    let ufi  = fixture::matrix(true, &mut sink);
    ((scsi as u32) << 16) | ufi as u32
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
