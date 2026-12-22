// SPDX-License-Identifier: MIT
//! Standalone Kani harness. Symbolic truncated, exact and oversized CBWs.
#[path = "../crates/core/src/bot.rs"]
mod bot;

#[kani::proof]
#[kani::unwind(34)]
fn wrapper_contract() {
    const CBW: usize = 31;
    let packet: [u8; CBW + 1] = kani::any();
    let len   : usize         = kani::any();
    kani::assume(len <= packet.len());
    let max_lun: u8 = kani::any();
    let result      = bot::decode(&packet[..len], max_lun);
    let valid       = len == CBW
        && packet[..4] == *b"USBC"
        && matches!(packet[12], 0 | 128)
        && packet[13] <= max_lun.min(15)
        && (1..=16).contains(&packet[14]);
    assert_eq!(valid, result.is_ok());

    if let Ok(cmd) = result {
        assert!(cmd.tag == packet[4..8]);
        assert_eq!(cmd.lun,       packet[13]);
        assert_eq!(cmd.cdb.len(), usize::from(packet[14]));
        assert!(cmd.cdb == &packet[15..15 + cmd.cdb.len()]);
        let size = u32::from_le_bytes(packet[8..12].try_into().unwrap());

        match cmd.transfer {
            bot::HostTransfer::None => {
                assert_eq!(size, 0);
            }

            bot::HostTransfer::In(n) => {
                assert!(n == size && n > 0 && packet[12] == 128);
            }

            bot::HostTransfer::Out(n) => {
                assert!(n == size && n > 0 && packet[12] == 0);
            }
        }
    }
}
