// SPDX-License-Identifier: MIT
//! Stable MWBK source identity and domain-separated logical role fingerprints.
           const DOMAIN       : &[u8] = b"MountWeazle/backup-origin/v1\0";
pub(crate) const UID_BYTES    : usize = 12;
           const NATIVE_DOMAIN: &[u8] = b"MountWeazle/native-usb-serial/v1\0";

const _: () = assert!(NATIVE_DOMAIN.len() + UID_BYTES < 56);
const _: () = assert!(DOMAIN.len() + UID_BYTES < 56);

// SHA-256 initial state and round constants (FIPS 180-4 §§4.2.2, 5.3.3).
const INITIAL: [u32; 8]  = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];
const ROUND  : [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// First 96 bits of SHA-256 over the domain and three UID words in address
/// order, serialized little-endian. This public fingerprint is linkable.
/// The integration layer supplies the factory words; no device access here.
pub fn backup_id(uid_words: [u32; 3]) -> [u8; 12] {
    digest(DOMAIN, uid_words)
}

/// Obtain provenance only when the factory words pass the same sentinel
/// checks as the other identities. A valid digest alone is insufficient.
pub(crate) fn checked_backup_id(uid_words: [u32; 3]) -> Option<[u8; UID_BYTES]> {
    checked_id(DOMAIN, uid_words)
}

/// Role tags are stable across LUN reordering, media changes and erase.
/// These digests are linkable. They do not authenticate a host or board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    DriveA,
    DriveB,
    Diagnostics,
}

/// Never reuse the backup origin or a LUN identifier as the USB serial.
pub fn native_id(uid_words: [u32; 3]) -> Option<[u8; UID_BYTES]> {
    checked_id(NATIVE_DOMAIN, uid_words)
}

fn checked_id(domain: &'static [u8], uid_words: [u32; 3]) -> Option<[u8; UID_BYTES]> {
    if uid_words == [0; 3] || uid_words == [u32::MAX; 3] {
        return None;
    }

    Some(digest(domain, uid_words))
}

pub fn lun_id(role: Role, uid_words: [u32; 3]) -> Option<[u8; UID_BYTES]> {
    let domain = match role {
        Role::DriveA      => b"MountWeazle/lun-role/A/v1\0",
        Role::DriveB      => b"MountWeazle/lun-role/B/v1\0",
        Role::Diagnostics => b"MountWeazle/lun-role/D/v1\0",
    };

    checked_id(domain, uid_words)
}

// Only fixed local domains are accepted. Single padded SHA-256 block.
fn digest(domain: &'static [u8], uid_words: [u32; 3]) -> [u8; UID_BYTES] {
    let     message_len = domain.len() + UID_BYTES;
    let mut block       = [0u8; 64];
    block[..domain.len()].copy_from_slice(domain);

    for (dest, word) in block[domain.len()..message_len]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(uid_words)
    {
        *dest = word.to_le_bytes();
    }

    block[message_len] = 0x80;
    block[56..].copy_from_slice(&((message_len * 8) as u64).to_be_bytes());
    let mut schedule =
        core::array::from_fn::<_, 16, _>(|i| u32::from_be_bytes(block.as_chunks::<4>().0[i]));
    // Use the SHA-256 working variable names for direct comparison with FIPS 180-4.
    #[expect(clippy::min_ident_chars)]
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = INITIAL;

    for (i, round_constant) in ROUND.iter().enumerate() {
        let slot = i % 16;

        if i >= 16 {
            let word_minus_15 = schedule[(i - 15) % 16];
            let word_minus_2  = schedule[(i - 2) % 16];
            let s0            = word_minus_15.rotate_right(7)
                ^ word_minus_15.rotate_right(18)
                ^ (word_minus_15 >> 3);
            let s1            = word_minus_2.rotate_right(17)
                ^ word_minus_2.rotate_right(19)
                ^ (word_minus_2 >> 10);
            schedule[slot] = schedule[slot]
                                 .wrapping_add(s0)
                                 .wrapping_add(schedule[(i - 7) % 16])
                                 .wrapping_add(s1);
        }

        let choose   = (e & f) ^ (!e & g);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let t1       =
            h
                .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
                .wrapping_add(choose)
                .wrapping_add(*round_constant)
                .wrapping_add(schedule[slot]);
        let t2       =
            (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add(majority);
        [a, b, c, d, e, f, g, h] = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
    }

    let mut id = [0; 12];

    for ((dest, initial), final_word) in id
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(INITIAL)
        .zip([a, b, c])
    {
        *dest = initial.wrapping_add(final_word).to_be_bytes();
    }

    id
}
