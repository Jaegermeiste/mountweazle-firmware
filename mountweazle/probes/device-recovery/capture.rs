// SPDX-License-Identifier: MIT
//! Offline acquisition contract for the LICK timing experiment. No peripheral
//! access. An independent tick source in timer units must bound elapsed time
//! between captured edges, including time between polls. Never generate IDs.
#![no_std]
#![forbid(unsafe_code)]

pub const EDGES         : usize = 1025;
    const COUNTER_PERIOD: u32   = 1 << u16::BITS;

pub enum Sample {
    Pending,
    Edge(u16),
    Overcapture,
    ClockFault,
}

pub struct Poll {
    pub timer_exclusive   : bool,
    pub elapsed_since_edge: u32,
    pub sample            : Sample,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fault {
    Busy,
    Timeout,
    Overcapture,
    Clock,
    Exhausted,
}

/// One disposable reset row in caller-owned SRAM. A bounded overall poll
/// budget also stops a stalled independent clock. A failed row cannot resume.
pub struct Capture<'a> {
    row      : &'a mut [u16; EDGES],
    used     : usize,
    remaining: u32,
    failure  : Option<Fault>,
}

impl<'a> Capture<'a> {
    pub fn new(row: &'a mut [u16; EDGES], poll_budget: u32) -> Self {
        Self {
            row,
            used     : 0,
            remaining: poll_budget,
            failure  : None,
        }
    }

    pub fn observe(&mut self, poll: Poll) -> Result<bool, &Fault> {
        if self.failure.is_none() && self.used < EDGES {
            self.failure = if !poll.timer_exclusive {
                Some(Fault::Busy)
            } else if self.remaining == 0 {
                Some(Fault::Exhausted)
            } else if poll.elapsed_since_edge >= COUNTER_PERIOD {
                Some(Fault::Timeout)
            } else {
                self.remaining -= 1;

                match poll.sample {
                    Sample::Pending     => None,
                    Sample::Overcapture => Some(Fault::Overcapture),
                    Sample::ClockFault  => Some(Fault::Clock),

                    Sample::Edge(value) => {
                        self.row[self.used] = value;
                        self.used += 1;
                        None
                    }
                }
            };
        }

        match &self.failure {
            Some(f) => Err(f),
            None    => Ok(self.used == EDGES),
        }
    }

    pub fn finish(self) -> Option<&'a [u16; EDGES]> {
        if self.used == EDGES && self.failure.is_none() {
            Some(self.row)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn event(sample: Sample) -> Poll {
        Poll {
            timer_exclusive   : true,
            elapsed_since_edge: 5400,
            sample,
        }
    }

    #[test]
    fn never_export_partial_or_faulted_rows() {
        for (fault, reason) in [
            (
                Poll {
                    timer_exclusive: false,
                    ..event(Sample::Pending)
                },
                Fault::Busy,
            ),
            (
                Poll {
                    elapsed_since_edge: COUNTER_PERIOD,
                    ..event(Sample::Edge(0))
                },
                Fault::Timeout,
            ),
            (event(Sample::Overcapture), Fault::Overcapture),
            (event(Sample::ClockFault),  Fault::Clock),
        ] {
            let mut row     = [0; EDGES];
            let mut capture = Capture::new(&mut row, EDGES as u32 + 2);

            for i in 0..EDGES - 1 {
                assert_eq!(capture.observe(event(Sample::Edge(i as u16))), Ok(false));
            }

            assert_eq!(capture.observe(fault),                  Err(&reason));
            assert_eq!(capture.observe(event(Sample::Edge(7))), Err(&reason));
            assert!(capture.finish().is_none());
        }
    }

    #[test]
    fn stalled_time_base_cannot_poll_forever() {
        let mut row     = [0; EDGES];
        let mut capture = Capture::new(&mut row, 1);
        assert_eq!(capture.observe(event(Sample::Pending)), Ok(false));
        assert_eq!(
            capture.observe(event(Sample::Pending)),
            Err(&Fault::Exhausted)
        );
        assert!(capture.finish().is_none());
    }

    #[test]
    fn preserve_unconditioned_counter_wraps() {
        let mut row     = [0; EDGES];
        let mut capture = Capture::new(&mut row, EDGES as u32);

        for i in 0..EDGES {
            let edge = (i as u16).wrapping_mul(5400);
            assert_eq!(
                capture.observe(event(Sample::Edge(edge))),
                Ok(i + 1 == EDGES)
            );
        }

        let observed = capture.finish().unwrap();
        assert_eq!(observed.len() * 2, 2050);
        assert!(observed.windows(2).all(|p| p[1].wrapping_sub(p[0]) == 5400));
    }
}
