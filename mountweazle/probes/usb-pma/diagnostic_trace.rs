// SPDX-License-Identifier: MIT
//! Private SRAM only. One foreground writer, inspected via SWD.
//! Keep the first and triggering diagnostic CBWs plus seven SETUPs.
//! Never read bulk data, UID, CDC payloads or unused PMA tail bytes.
use mountweazle_core::transport::{Phase, Pipe};

fn word(index: usize) -> &'static core::sync::atomic::AtomicU32 {
    unsafe extern "C" {
        static _bot_trace: [core::sync::atomic::AtomicU32; 32];
    }
    // SAFETY: irq.ld reserves this aligned region. Board startup zeros
    // all words before dispatch. No ISR or other writer touches them.
    unsafe { &_bot_trace[index] }
}

use core::sync::atomic::Ordering::Relaxed;

pub(super) fn command(packet: &[u8]) {
    if word(1).load(Relaxed) >= 3 {
        return;
    }

    let count = word(0).load(Relaxed);

    for index in 0..8 {
        let mut bytes = [0; 4];

        for (offset, byte) in bytes.iter_mut().enumerate() {
            let pos = index * 4 + offset;

            *byte = if pos == 31 {
                packet.len() as u8
            } else {
                packet.get(pos).copied().unwrap_or(0)
            };
        }

        let value = u32::from_le_bytes(bytes);

        if count == 0 {
            word(2 + index).store(value, Relaxed);
        }

        word(10 + index).store(value, Relaxed);
    }

    word(0).store(count.saturating_add(1), Relaxed);
}

pub(super) fn halt(phase: Phase) {
    let reason = match phase {
        Phase::HaltForStatus(Pipe::In)  => 1,
        Phase::HaltForStatus(Pipe::Out) => 2,
        Phase::HaltBoth                 => 3,
        _                               => return,
    };

    if word(1).load(Relaxed) < 3 {
        word(1).store(reason, Relaxed);
    }
}

pub(super) fn setup(packet: [u8; 8]) {
    for index in 18..30 {
        word(index).store(word(index + 2).load(Relaxed), Relaxed);
    }

    let [a, b, c, d, e, f, g, h] = packet;
    word(30).store(u32::from_le_bytes([a, b, c, d]), Relaxed);
    word(31).store(u32::from_le_bytes([e, f, g, h]), Relaxed);
}
