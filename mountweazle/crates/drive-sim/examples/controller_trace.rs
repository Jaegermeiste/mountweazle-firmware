// SPDX-License-Identifier: MIT
//! Offline host reader for little-endian time_us, GPIOA and GPIOB snapshots.
//! Never opens a target. Output is provisional until the final idle check.
use mountweazle_drive_sim::sampling::{Monitor, Snapshot, Timing};
use std::io::{self, BufRead, Write};

fn replay(input: impl BufRead, mut output: impl Write, timing: Timing) -> io::Result<()> {
    let mut trace = Monitor::new(timing).map_err(|_| io::Error::other("invalid timing limits"))?;
    let mut input = input.bytes();
    let mut records = 0u64;
    let mut settled = [0u64; 2];
    while let Some(first) = input.next() {
        records += 1;
        let mut bytes = [0u8; 8];
        bytes[0] = first?;
        for byte in &mut bytes[1..] {
            *byte = input.next().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("truncated record {records}"),
                )
            })??;
        }
        let raw = Snapshot {
            at_us: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            port_a: u16::from_le_bytes([bytes[4], bytes[5]]),
            port_b: u16::from_le_bytes([bytes[6], bytes[7]]),
        };
        let sample = trace.observe(raw).map_err(|fault| {
            io::Error::other(format!("record {records} at {} us: {fault:?}", raw.at_us))
        })?;
        if let Some(sample) = sample {
            settled[sample.unit] += 1;
            writeln!(output, "{} us {sample:?}", raw.at_us)?;
        }
    }
    trace
        .finish()
        .map_err(|fault| io::Error::other(format!("end of trace: {fault:?}")))?;
    writeln!(
        output,
        "Complete: {records} records, settled samples by connector {settled:?}"
    )
}

fn main() -> io::Result<()> {
    let mut values = std::env::args().skip(1);
    let usage = || io::Error::other("expected deselect_us settle_us max_gap_us and binary stdin");
    let mut limit = || {
        values
            .next()
            .and_then(|text| text.parse().ok())
            .ok_or_else(usage)
    };
    let timing = Timing {
        deselect_us: limit()?,
        settle_us: limit()?,
        max_gap_us: limit()?,
    };
    if values.next().is_some() {
        return Err(usage());
    }
    replay(io::stdin().lock(), io::stdout().lock(), timing)
}

#[cfg(test)]
mod tests {
    use super::*;
    const TIMING: Timing = Timing {
        deselect_us: 5,
        settle_us: 10,
        max_gap_us: 50,
    };
    #[test]
    fn decode_little_endian_and_reject_short_records() {
        let mut trace = Vec::new();
        for (time, port_b) in [
            (0u32, 0xffffu16),
            (5, 0xfdff),
            (15, 0xfde7),
            (20, 0xffff),
            (25, 0xffff),
        ] {
            trace.extend(time.to_le_bytes());
            trace.extend(0xffffu16.to_le_bytes());
            trace.extend(port_b.to_le_bytes());
        }
        let mut output = Vec::new();
        replay(&trace[..], &mut output, TIMING).unwrap();
        let report = String::from_utf8(output).unwrap();
        assert!(report.contains("track_zero: true, protected: true"));
        assert!(report.ends_with("by connector [0, 1]\n"));
        for missing in 1..8 {
            assert_eq!(
                replay(&trace[..trace.len() - missing], io::sink(), TIMING)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::UnexpectedEof
            );
        }
        trace[6] &= !128;
        assert!(
            replay(&trace[..], io::sink(), TIMING)
                .unwrap_err()
                .to_string()
                .contains("WriteGate")
        );
    }
}
