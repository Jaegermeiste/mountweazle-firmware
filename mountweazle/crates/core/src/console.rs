// SPDX-License-Identifier: MIT
//! Opt-in native diagnostic CDC stream. Never dispatch on legacy GW endpoints.
use crate::events::{Filter, Kind, Queue, Severity};
use crate::native_usb::BULK_PACKET;
use core::fmt::{self, Write};

const STREAM_DEPTH: usize = 16;
#[rustfmt::skip]
const LEVELS: [(Severity, &str); 6] = [
    (Severity::Trace,    "TRACE"   ),
    (Severity::Debug,    "DEBUG"   ),
    (Severity::Info,     "INFO"    ),
    (Severity::Warning,  "WARNING" ),
    (Severity::Error,    "ERROR"   ),
    (Severity::Critical, "CRITICAL"),
];

struct Line {
    bytes: [u8; BULK_PACKET as usize],
    used : usize,
}

impl Default for Line {
    fn default() -> Self {
        Self {
            bytes: [0; BULK_PACKET as usize],
            used : 0,
        }
    }
}

impl Write for Line {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.used.checked_add(text.len()).ok_or(fmt::Error)?;
        self.bytes
            .get_mut(self.used..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.used = end;
        Ok(())
    }
}

impl Line {
    fn render(&mut self, args: fmt::Arguments<'_>) -> &[u8] {
        self.used = 0;

        if self.write_fmt(args).is_err() {
            return b"ERROR line too long\r\n";
        }

        &self.bytes[..self.used]
    }
}

#[derive(Default)]
enum Subscription {
    #[default]
    Off,
    Configured,
    Threshold(Severity),
}

// Only store what the live stream renders. Boot and sequence belong to
// journal records, whose persistent layout remains unchanged.
#[derive(Clone, Copy)]
struct StreamEvent {
    kind     : Kind,
    uptime_us: u64,
    sense    : Option<crate::sense::Sense>,
}

#[derive(Default)]
pub struct Console {
    subscription: Subscription,
    queue       : Queue<STREAM_DEPTH, StreamEvent>,
    line        : Line,
    observed    : u32,
    reported    : u32,
    sent_notice : bool,
}

impl Console {
    /// Discard the subscription and its backlog so a reopened port starts clean.
    pub(crate) fn stop(&mut self) {
        self.subscription = Subscription::Off;
        self.queue        = Queue::default();
        self.observed     = 0;
        self.reported     = 0;
        self.sent_notice  = false;
    }

    pub(crate) fn observe(
        &mut self,
        kind      : Kind,
        uptime_us : u64,
        configured: &Filter,
        sense     : Option<crate::sense::Sense>,
    ) {
        let accept = match self.subscription {
            Subscription::Off              => false,
            Subscription::Configured       => configured.accepts(kind, false),
            Subscription::Threshold(level) => kind.severity() >= level,
        };

        if accept {
            // Subscription-local counters never consume the journal sequence.
            self.observed = self.observed.saturating_add(1);
            self.queue.push_item(
                StreamEvent {
                    kind,
                    uptime_us,
                    sense,
                },
                kind,
            );
        }
    }

    /// Input is ASCII-folded at the packet parser. Never echo host bytes.
    pub(crate) fn command(&mut self, input: &[u8]) -> &[u8] {
        let command = input.strip_suffix(b"\r").unwrap_or(input);

        match command {
            b"HELP" => b"STATUS STATS FOLLOW [level] STOP RECOVER HELP\r\n",

            b"STATS" => self.line.render(format_args!(
                "stream observed={} dropped={}\r\n",
                self.observed, self.queue.dropped
            )),

            b"STOP" => {
                self.stop();
                b"OK stopped\r\n"
            }

            b"FOLLOW" => {
                self.stop();
                self.subscription = Subscription::Configured;
                b"OK following configured levels\r\n"
            }

            _ => {
                let Some(argument)        = command.strip_prefix(b"FOLLOW ") else {
                    return b"ERROR unknown command\r\n";
                };
                let Some(&(level, label)) = LEVELS.iter().find(|(_, name)| {
                    name.as_bytes() == argument || (*name == "WARNING" && argument == b"WARN")
                }) else {
                    return b"ERROR level TRACE DEBUG INFO WARNING ERROR CRITICAL\r\n";
                };
                self.stop();
                self.subscription = Subscription::Threshold(level);
                self.line.render(format_args!("OK following {label}\r\n"))
            }
        }
    }

    /// Consume at most one row. The caller must have space for an IN transfer.
    pub(crate) fn next_line(&mut self) -> Option<&[u8]> {
        // Alternate loss reports and events even if the producer never slows.
        if self.reported != self.queue.dropped && !self.sent_notice {
            self.reported    = self.queue.dropped;
            self.sent_notice = true;
            return Some(
                self.line
                    .render(format_args!("WARN stream dropped={}\r\n", self.reported)),
            );
        }

        let event = self.queue.pop()?;
        self.sent_notice = false;
        let level = LEVELS[event.kind.severity() as usize].1;

        if let Some(condition) = event.sense {
            return Some(self.line.render(format_args!(
                "{}us {level} {condition}\r\n",
                event.uptime_us
            )));
        }

        Some(self.line.render(format_args!(
            "{}us {} {}\r\n",
            event.uptime_us,
            level,
            event.kind.label()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oversize_output_never_sends_a_prefix_or_poisons_the_next_reply() {
        let mut line   = Line::default();
        let     buffer = [b'X'; BULK_PACKET as usize];
        let     packet = core::str::from_utf8(&buffer).unwrap();
        assert_eq!(
            line.render(format_args!("{packet}!")),
            b"ERROR line too long\r\n"
        );
        assert_eq!(line.render(format_args!("OK\r\n")), b"OK\r\n");
    }
}
