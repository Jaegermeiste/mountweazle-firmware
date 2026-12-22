// SPDX-License-Identifier: MIT
use mountweazle_core::status_submission::Context;

// Test-only attempt IDs. Parallel fixtures get distinct prompts within this
// process. This counter is never a source of device entropy.
pub fn next_attempt() -> Context {
    use std::sync::atomic::{AtomicU64, Ordering};
    // Exercise leading zeros and lowercase hexadecimal letters even in a single test.
    const  FIRST_ATTEMPT: u64       = 0x00ab_cdef;
    static ATTEMPT      : AtomicU64 = AtomicU64::new(FIRST_ATTEMPT);
    u128::from(ATTEMPT.fetch_add(1, Ordering::Relaxed)).to_be_bytes()
}
