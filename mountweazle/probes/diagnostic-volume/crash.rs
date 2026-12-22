// SPDX-License-Identifier: MIT
//! First fatal failure of this boot. Volatile only. No formatting of panic
//! payloads, peripheral access, locks, flash writes or ordinary logging.
#![forbid(unsafe_code)]
#[cfg(target_os = "none")]
use core::panic::PanicInfo;
use core::{
    panic::Location,
    sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering},
};

pub const REPORT_BYTES : usize = 192;
    const NAME_BYTES   : usize =  48;
// Budget two samples, two coordinates, two clipped names and fixed text.
    const DECIMAL_WIDTH: usize = 10;
const _: () = assert!(
    b"CRITICAL Rust assert boot= last_uptime_s=\r\n:: in \r\n".len()
        + 4 * DECIMAL_WIDTH
        + 2 * (NAME_BYTES + 1)
        <= REPORT_BYTES
);
const UNKNOWN: u32 = u32::MAX;

/// Publish timing only from normal context. A panic may interrupt the publisher,
/// so label the time as the last sample. The boot identifier stays fixed.
#[repr(C)]
pub struct CrashLog {
    claimed: AtomicBool,
    ready  : AtomicBool,
    bytes  : [AtomicU8; REPORT_BYTES],
    boot   : AtomicU32,
    seconds: AtomicU32,
}

impl CrashLog {
    pub const fn empty() -> Self {
        Self {
            claimed: AtomicBool::new(false),
            ready  : AtomicBool::new(false),
            bytes  : [const { AtomicU8::new(0) }; REPORT_BYTES],
            boot   : AtomicU32::new(UNKNOWN),
            seconds: AtomicU32::new(UNKNOWN),
        }
    }

    /// Single publisher per boot. Reserve u32::MAX for unavailable values.
    pub fn sample(&self, boot_id: u32, uptime_seconds: u32) {
        self.boot.store(boot_id, Ordering::Relaxed);
        self.seconds.store(uptime_seconds, Ordering::Release);
    }

    #[cfg(target_os = "none")]
    pub fn panic(&self, info: &PanicInfo<'_>) {
        self.capture(info.location(), None);
    }

    #[track_caller]
    pub fn assertion(&self, function: &'static str) {
        self.capture(Some(Location::caller()), Some(function));
    }

    fn capture(&self, location: Option<&Location<'_>>, function: Option<&str>) {
        // Never wait on an interrupted writer. Only a complete record is readable.
        if self.claimed.swap(true, Ordering::Relaxed) {
            return;
        }

        let     seconds = self.seconds.load(Ordering::Acquire);
        let mut output  = Writer(self.bytes.iter());
        output.text(b"CRITICAL Rust ");
        output.text(if function.is_some() {
            b"assert"
        } else {
            b"panic"
        });
        output.text  (b" boot=");
        output.sample(self.boot.load(Ordering::Relaxed));
        output.text  (b" last_uptime_s=");
        output.sample(seconds);
        output.text  (b"\r\n");

        if let Some(site) = location {
            // Discard the build machine's directory prefix.
            let filename = site
                               .file()
                               .as_bytes()
                               .rsplit(|&byte| matches!(byte, b'/' | b'\\'))
                               .next();
            output.name  (filename.unwrap_or(b"?"));
            output.text  (b":");
            output.number(site.line());
            output.text  (b":");
            output.number(site.column());
        } else {
            output.text(b"?");
        }

        if let Some(name) = function {
            output.text(b" in ");
            output.name(name.as_bytes());
        }

        output.text(b"\r\n");
        self.ready.store(true, Ordering::Release);
    }

    /// Copy only the committed message for a frozen CRASH.TXT snapshot.
    pub fn report<'a>(&self, buffer: &'a mut [u8; REPORT_BYTES]) -> &'a [u8] {
        if !self.ready.load(Ordering::Acquire) {
            return &[];
        }

        for (dest, source) in buffer.iter_mut().zip(&self.bytes) {
            *dest = source.load(Ordering::Relaxed);
        }

        let length = buffer
                         .iter()
                         .position(|&byte| byte == 0)
                         .unwrap_or(REPORT_BYTES);
        &buffer[..length]
    }
}

struct Writer<'a>(core::slice::Iter<'a, AtomicU8>);

impl Writer<'_> {
    fn byte(&mut self, value: u8) {
        if let Some(slot) = self.0.next() {
            slot.store(value, Ordering::Relaxed);
        }
    }

    fn text(&mut self, text: &[u8]) {
        for &byte in text {
            self.byte(byte);
        }
    }

    fn name(&mut self, name: &[u8]) {
        for &byte in name.iter().take(NAME_BYTES) {
            self.byte(if byte.is_ascii_graphic() { byte } else { b'?' });
        }

        if name.len() > NAME_BYTES {
            self.byte(b'~');
        }
    }

    fn sample(&mut self, value: u32) {
        if value == UNKNOWN {
            self.byte(b'?');
        } else {
            self.number(value);
        }
    }

    fn number(&mut self, value: u32) {
        let mut divisor = 1_000_000_000; // Highest decimal place of a u32.

        while divisor > 1 && value < divisor {
            divisor /= 10;
        }

        while divisor != 0 {
            self.byte(b'0' + (value / divisor % 10) as u8);
            divisor /= 10;
        }
    }
}

/// Fatal invariants only. Supply the enclosing function's identifier. Ordinary
/// panics still reach the same slot through the final firmware panic handler.
#[macro_export]
macro_rules! controller_assert {
    ($log:expr, $function:ident, $condition:expr $(,)?) => {
        if !$condition {
            $log.assertion(stringify!($function));
            panic!("controller invariant failed");
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_location_has_no_placeholder_timestamp_or_payload() {
        let log = CrashLog::empty();
        log.capture(None, None);
        let mut buffer = [0; REPORT_BYTES];
        assert_eq!(
            log.report(&mut buffer),
            b"CRITICAL Rust panic boot=? last_uptime_s=?\r\n?\r\n"
        );
    }

    #[test]
    fn interrupted_writer_cannot_publish_a_prefix() {
        let log = CrashLog::empty();
        log.claimed.store(true, Ordering::Relaxed);
        log.bytes[0].store(b'C', Ordering::Relaxed);
        log.assertion("nested");
        assert!(log.report(&mut [0; REPORT_BYTES]).is_empty());
    }
}
