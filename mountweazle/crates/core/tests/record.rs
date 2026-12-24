// SPDX-License-Identifier: MIT
use mountweazle_core::record::{Error, Store, checksum, inspect, latest_settings, prepare};

const SLOT_BYTES: usize = 64;

fn committed(store: Store, seq: u32, payload: &[u8]) -> [u8; SLOT_BYTES] {
    let mut slot = [0xff; SLOT_BYTES];
    prepare(&mut slot, store, seq, payload).unwrap();
    assert_eq!(inspect(&slot, store), Ok(None));
    slot[SLOT_BYTES - 2..].fill(0);
    slot
}

#[test]
fn prefix_cuts_and_single_bit_corruption_never_mix_generations() {
    assert_eq!(checksum(b"123456789"), 0xcbf43926);
    let old = committed(Store::Settings, 1, b"config A/profile A");
    let new = committed(Store::Settings, 2, b"config B/profile B");

    for cut in 0..=SLOT_BYTES {
        let mut interrupted = [0xff; SLOT_BYTES];
        interrupted[..cut].copy_from_slice(&new[..cut]);
        let selected = latest_settings(&interrupted, &old).unwrap().unwrap();
        assert_eq!(
            selected.payload,
            if cut == SLOT_BYTES {
                &new[12..30]
            } else {
                &old[12..30]
            }
        );
    }

    for bit in 0..SLOT_BYTES * 8 {
        let mut corrupt = new;
        corrupt[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(
            latest_settings(&old, &corrupt).unwrap().unwrap().generation,
            1
        );
    }
}

#[test]
fn enforce_bounds_identity_version_and_generation_conflicts() {
    let mut slot = committed(Store::Events, 1, b"batch");
    assert_eq!(inspect(&slot, Store::Settings), Ok(None));
    assert_eq!(
        inspect(&slot, Store::Events).unwrap().unwrap().payload,
        b"batch"
    );
    slot[4] = 2;
    let crc = checksum(&slot[..SLOT_BYTES - 6]);
    slot[SLOT_BYTES - 6..SLOT_BYTES - 2].copy_from_slice(&crc.to_le_bytes());
    assert_eq!(
        inspect(&slot, Store::Events),
        Err(Error::UnsupportedVersion)
    );
    let pair = [
        committed(Store::Settings, 4, b"A"),
        committed(Store::Settings, 4, b"B"),
    ];
    assert_eq!(latest_settings(&pair[0], &pair[1]), Err(Error::Conflict));
    let snapshot = slot;
    assert_eq!(
        prepare(&mut slot, Store::Settings, 1, &[0; SLOT_BYTES]),
        Err(Error::Size)
    );
    assert_eq!(
        prepare(&mut slot, Store::Settings, 0, b""),
        Err(Error::Generation)
    );
    assert_eq!(slot, snapshot);

    for slot_bytes in [0, 16, 19, 2049] {
        assert_eq!(
            inspect(&vec![0xff; slot_bytes], Store::Events),
            Err(Error::Size)
        );
    }
}

#[test]
fn crc_matches_bitwise_reference_at_every_byte_boundary() {
    let mut crc            = u32::MAX;
    let     bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(checksum(&[]), 0);

    for (index, byte) in bytes.iter().enumerate() {
        crc ^= u32::from(*byte);

        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb88320 } else { 0 };
        }

        assert_eq!(checksum(&bytes[..=index]), !crc);
    }
}
