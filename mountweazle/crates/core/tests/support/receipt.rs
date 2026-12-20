// SPDX-License-Identifier: MIT
use mountweazle_core::{
    record::{self, MARKER_BYTES},
    status_submission::*,
};
pub const REQUEST: &[u8] = b"[command]\noperation=status\n";
pub const INITIAL: Context = [0x32; 16];

// Test-only attempt IDs. Parallel fixtures get distinct prompts within this
// process. This counter is never a source of device entropy.
pub fn next_attempt() -> Context {
    use std::sync::atomic::{AtomicU64, Ordering};
    // Exercise leading zeros and lowercase hexadecimal letters even in a single test.
    const FIRST_ATTEMPT: u64 = 0x00ab_cdef;
    static ATTEMPT: AtomicU64 = AtomicU64::new(FIRST_ATTEMPT);
    u128::from(ATTEMPT.fetch_add(1, Ordering::Relaxed)).to_be_bytes()
}

pub fn submit(boot: u32, id: u32, config: u32, context: Context) -> [u8; SUBMISSION_BYTES] {
    let mut data = b"MWS2".to_vec();
    for field in [boot, id, config, REQUEST.len() as u32] {
        data.extend(field.to_le_bytes())
    }
    data.extend(context);
    let crc = record::checksum(&[data.as_slice(), REQUEST].concat());
    data.extend(crc.to_le_bytes());
    data.try_into().unwrap()
}
pub fn provision<const SLOT_BYTES: usize>(
    old: [&[u8]; 2],
    context: Context,
) -> [[u8; SLOT_BYTES]; 2] {
    let challenge = Challenge::new(old, next_attempt()).unwrap();
    let prompt = challenge.prompt();
    let mut first = [0; SLOT_BYTES];
    let mut second = [0; SLOT_BYTES];
    let action = challenge.confirm(&prompt, context, &mut first).unwrap();
    let mut first_page = first_copy(action.first());
    fn first_copy<const SLOT_BYTES: usize>(
        write: &mountweazle_core::persistence::Write<'_>,
    ) -> [u8; SLOT_BYTES] {
        write.prepared().try_into().unwrap()
    }
    action.first().verify_before_marker(&first_page).unwrap();
    first_page[SLOT_BYTES - MARKER_BYTES..].fill(0);
    let plan = action.second(&first_page, &mut second).unwrap();
    let mut second_page = first_copy(&plan);
    plan.verify_before_marker(&second_page).unwrap();
    second_page[SLOT_BYTES - MARKER_BYTES..].fill(0);
    plan.verify_after_marker(&second_page).unwrap();
    [first_page, second_page]
}
