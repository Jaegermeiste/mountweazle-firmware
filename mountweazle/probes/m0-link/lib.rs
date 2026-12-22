//! M0 link fixture. No device, peripheral, buffer or interrupt ownership.
#![cfg_attr(target_os = "none", no_std)]

/// Advance a CRC-8/SMBUS remainder by one byte, MSB first (polynomial 0x07).
/// The caller owns the remainder, initially zero. All input pairs are valid.
/// Eight iterations, no allocation, shared state, I/O, pointers or callbacks.
// SAFETY: this is the sole definition of this C symbol. The paired header
// declares both arguments and the return value as uint8_t by value.
#[unsafe(no_mangle)]
pub extern "C" fn mw_m0_crc8_byte(remainder: u8, byte: u8) -> u8 {
    let mut next = remainder ^ byte;

    for _ in 0..8 {
        let feedback = if next & 0x80 != 0 { 0x07 } else { 0 };
        next = (next << 1) ^ feedback;
    }

    next
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: this link-only Cortex-M fixture transfers control to the
    // upstream fault vector. UDF has no operands and cannot return normally.
    unsafe { core::arch::asm!("udf #0", options(noreturn, nostack, nomem)) }
}

#[cfg(test)]
mod tests {
    use super::mw_m0_crc8_byte;

    #[test]
    fn standard_check_vector() {
        let mut state = 0;

        for &byte in b"123456789" {
            state = mw_m0_crc8_byte(state, byte);
        }

        assert_eq!(state, 0xf4);
    }

    #[test]
    fn independent_message_states() {
        let left  = mw_m0_crc8_byte(0, b'1');
        let right = mw_m0_crc8_byte(0, 0);
        assert_eq!(mw_m0_crc8_byte(left, b'2'), 0x72);
        assert_eq!(right,                       0);
    }
}
