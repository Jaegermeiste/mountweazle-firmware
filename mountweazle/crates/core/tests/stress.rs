// SPDX-License-Identifier: MIT
//! Reproducible synthetic settings commits. No flash driver or device access.
use mountweazle_core::record::{MARKER_BYTES, Store, latest_settings, prepare};

#[test]
fn interrupted_or_corrupt_new_slot_preserves_previous_payload() {
    const SLOT   : usize = 128;
    const MARKER : usize = SLOT - MARKER_BYTES;
    const PAYLOAD: usize = 96;
    let cases = std::env::var("MW_CASES").map_or(4096, |value| value.parse::<u32>().unwrap());
    assert!(cases > 0);
    let mut seed = std::env::var("MW_SEED").map_or(389, |value| value.parse::<u32>().unwrap());
    eprintln!("MW_SEED={seed} MW_CASES={cases}");
    assert_ne!(seed, 0);
    // xorshift32 for deterministic test data only.
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize
    };
    let mut old = [0xff; SLOT];
    prepare(&mut old, Store::Settings, 1, b"prior").unwrap();
    old[MARKER..].fill(0);

    for case in 0..cases {
        let mut page                   =  [0xff; SLOT];
        let     payload: [u8; PAYLOAD] =  std::array::from_fn(|_| next() as u8);
        let     data                   = &payload[..=next() % PAYLOAD];
        prepare(&mut page, Store::Settings, 2, data).unwrap();
        page[MARKER..].fill(0);
        let recover = |page: &[u8; SLOT], expected: &[u8]| {
            let record = latest_settings(page, &old).unwrap().unwrap();
            assert_eq!(record.payload, expected, "case {case}");
        };
        recover(&page, data);
        let mut torn = page;
        torn[next() % SLOT..].fill(0xff);
        recover(&torn, b"prior");
        page[next() % SLOT] ^= 1 << (next() % 8);
        recover(&page, b"prior");
    }
}
