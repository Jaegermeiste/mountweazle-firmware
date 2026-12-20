// SPDX-License-Identifier: MIT
use mountweazle_core::{
    record::{self, MARKER_BYTES},
    status_submission::*,
};
pub const REQUEST: &[u8] = b"[command]\noperation=status\n";
pub const INITIAL: Context = [0x32; 16];
pub fn submit(boot: u32, id: u32, config: u32, context: Context) -> [u8; SUBMISSION_BYTES] {
    let mut data = b"MWS2".to_vec();
    for n in [boot, id, config, REQUEST.len() as u32] {
        data.extend(n.to_le_bytes())
    }
    data.extend(context);
    let crc = record::checksum(&[data.as_slice(), REQUEST].concat());
    data.extend(crc.to_le_bytes());
    data.try_into().unwrap()
}
pub fn provision<const N: usize>(old: [&[u8]; 2], context: Context) -> [[u8; N]; 2] {
    let challenge = Challenge::new(old, [0x57; 16]).unwrap();
    let prompt = challenge.prompt();
    let mut first = [0; N];
    let mut second = [0; N];
    let action = challenge.confirm(&prompt, context, &mut first).unwrap();
    let mut a = first_copy(action.first());
    fn first_copy<const N: usize>(w: &mountweazle_core::persistence::Write<'_>) -> [u8; N] {
        w.prepared().try_into().unwrap()
    }
    action.first().verify_before_marker(&a).unwrap();
    a[N - MARKER_BYTES..].fill(0);
    let plan = action.second(&a, &mut second).unwrap();
    let mut b = first_copy(&plan);
    plan.verify_before_marker(&b).unwrap();
    b[N - MARKER_BYTES..].fill(0);
    plan.verify_after_marker(&b).unwrap();
    [a, b]
}
