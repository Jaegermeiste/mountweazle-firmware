// SPDX-License-Identifier: MIT
//! Host-only libFuzzer entry point. Never linked into target code.
use mountweazle_core::{
    record::{MARKER_BYTES, PAGE_BYTES},
    settings::{Limits, recover, validate},
};

/// # Safety
/// The only caller is libFuzzer. It supplies one live, immutable allocation
/// for the duration of this callback and links exactly one entry point.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn LLVMFuzzerTestOneInput(ptr: *const u8, len: usize) -> i32 {
    let data = if len == 0 {
        &[]
    } else {
        // SAFETY: The bounded fuzzer input is borrowed only during this call.
        unsafe { std::slice::from_raw_parts(ptr, len) }
    };

    const LIMITS: Limits = [Some(2..=8), Some(5..=12)];

    if let Ok(candidate) = validate(data, &LIMITS) {
        for drive in candidate.drives().iter().flatten() {
            assert!(
                LIMITS[drive.unit]
                    .as_ref()
                    .unwrap()
                    .contains(&drive.head_settle_ms)
            );
        }

        let     blank = [0xff; PAGE_BYTES];
        let mut page  = blank;
        candidate.prepare(&mut page, 1).unwrap();
        assert_eq!(recover(&page, &blank, &LIMITS), Ok(None));
        page[PAGE_BYTES - MARKER_BYTES..].fill(0);
        assert_eq!(recover(&page, &blank, &LIMITS), Ok(Some((1, candidate))));
    }

    0
}
