// SPDX-License-Identifier: MIT
//! Optional M2 host replay. No vector table, peripheral access or device startup.
#![no_std]
#![no_main]

use mountweazle_drive_sim::{
    controller::{Controller, Signals},
    health::{Checks, Outcome},
    motion_queue::{Dispatch, Enqueue, MotionQueue},
    profile::{BENCH, Envelope, PostSeek, Profile, Recording},
};

const LIMITS: Envelope = Envelope {
    cylinders       : 80,
    heads           : 2,
    min_step_ms     : 4,
    min_settle_ms   : 8,
    max_settle_ms   : 20,
    min_spin_ms     : 500,
    min_gap_ms      : 600,
    rpm             : 300,
    writes_supported: false,
};
const CHECKS: Checks = Checks {
    clock             : Outcome::Pass,
    memory            : Outcome::Pass,
    config            : Outcome::Pass,
    storage           : Outcome::Pass,
    journal           : Outcome::Pass,
    transport         : Outcome::Pass,
    compatibility     : Outcome::Pass,
    write_gate_control: Outcome::Pass,
};
const SIGNALS: Signals = Signals {
    write_sample   : None,
    track_zero     : Some(true),
    index_edge     : false,
    generation     : Some(7),
    writable_media : false,
    physical_wp    : Some(true),
    board_enable   : false,
    policy_allows  : false,
    preservation   : true,
    owner_confirmed: true,
    fault          : false,
};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // The host's instruction bound turns a panic into a failed replay.
    loop {
        core::hint::spin_loop();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn profile_geometry(cylinder: u16) -> u32 {
    let drive = Profile::checked(1, BENCH, LIMITS, Some(BENCH))
                    .unwrap()
                    .with_post_seek(PostSeek::Minimal);
    let disk  = Recording {
        cylinders  : 40,
        heads      : 2,
        double_step: true,
    };
    drive
        .physical_track(disk, cylinder, 1)
        .map_or(u32::MAX, u32::from)
}

#[unsafe(no_mangle)]
pub extern "C" fn profile_motion(role: usize) -> u32 {
    let     drives     = [1, 0].map(|unit| {
                             Some(
                                 Profile::checked(unit, BENCH, LIMITS, Some(BENCH))
                                     .unwrap()
                                     .with_post_seek(PostSeek::Minimal),
                             )
                         });
    let mut controller = Controller::<2>::new(drives, 2, CHECKS).unwrap();

    for now in [0, 500, 512, 1012, 1013, 1513, 1525, 2025] {
        controller.tick(now, CHECKS, [SIGNALS; 2]).unwrap();
    }

    let mut queue    = MotionQueue::default();
    let     _request = controller.seek(role, 3).unwrap();
    let     wake     = controller.motion_wake().unwrap();
    assert_eq!(queue.enqueue(wake), Enqueue::Queued);

    for _ in 0..128 {
        assert_eq!(queue.enqueue(wake), Enqueue::Coalesced);
    }

    let late = wake.due_ms() + 3 * u64::from(BENCH.step_ms);
    assert_eq!(
        queue.dispatch(&mut controller, late, || (CHECKS, [SIGNALS; 2])),
        Ok(Dispatch::Ran)
    );
    assert!(!controller.write_gate());
    assert_eq!(
        controller.motion_wake().unwrap().due_ms(),
        late + u64::from(BENCH.step_ms)
    );
    controller.motion(role).unwrap().steps
}
