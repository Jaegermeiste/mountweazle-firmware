// SPDX-License-Identifier: MIT
//! Passive V4.1 PC-bus trace replay. No register access or drive authority.
//! Pin assignments follow the pinned AT32F4 board and floppy sources.
//! See M2_SIMULATION.md for timing assumptions and acquisition constraints.
use crate::phy::Pins;

const SELECT_0: u16 = 1 << 4; // PA4, ribbon 14
const SELECT_1: u16 = 1 << 9; // PB9, ribbon 12
const MOTORS: u16 = (1 << 3) | (1 << 1); // PA3 and PA1
const STEP: u16 = 1 << 6;
const WRITE_GATE: u16 = 1 << 7;
const TRACK_ZERO: u16 = 1 << 4;
const PROTECTED: u16 = 1 << 3;
const INDEX: u16 = 1 << 10;

/// Coherent logic levels, captured together. Time wraps modulo 2^32 us.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Snapshot {
    pub at_us: u32,
    pub port_a: u16,
    pub port_b: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub deselect_us: u32,
    pub settle_us: u32,
    pub max_gap_us: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Limits,
    Clock,
    Gap,
    Motor,
    Step,
    WriteGate,
    Conflict,
    MissingDeselect,
    ShortDeselect,
    Incomplete,
}

impl Snapshot {
    fn selection(self) -> Result<Option<usize>, Fault> {
        if self.port_b & WRITE_GATE == 0 {
            return Err(Fault::WriteGate);
        }
        if self.port_b & STEP == 0 {
            return Err(Fault::Step);
        }
        if self.port_a & MOTORS != MOTORS {
            return Err(Fault::Motor);
        }
        match (self.port_a & SELECT_0 == 0, self.port_b & SELECT_1 == 0) {
            (true, true) => Err(Fault::Conflict),
            (true, false) => Ok(Some(0)),
            (false, true) => Ok(Some(1)),
            (false, false) => Ok(None),
        }
    }
}

/// Shared input evidence is valid for one sample on one connector only.
/// A line already low at the first settled reading is not a falling edge.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub unit: usize,
    pub selected_us: u64,
    pub track_zero: bool,
    pub protected: bool,
    pub index_edge: bool,
    pub period_us: Option<u64>,
    pub pulse_us: Option<u64>,
}

impl Sample {
    /// The disconnected fixture cannot establish board write permission.
    pub fn pins(self) -> Pins {
        Pins {
            track_zero_n: u8::from(!self.track_zero),
            protected_n: u8::from(!self.protected),
            enable_n: 1,
        }
    }
}

#[derive(Default)]
struct Index {
    asserted: Option<bool>,
    falling_us: Option<u64>,
}

impl Index {
    fn observe(&mut self, asserted: bool, now_us: u64) -> (bool, Option<u64>, Option<u64>) {
        let previous = self.asserted.replace(asserted);
        match (previous, asserted) {
            (Some(false), true) => {
                let period = self.falling_us.replace(now_us).map(|start| now_us - start);
                (true, period, None)
            }
            (Some(true), false) => (false, None, self.falling_us.map(|start| now_us - start)),
            _ => (false, None, None),
        }
    }
}

/// Start with a deselected bus. A violation ends this run. A fresh capture
/// requires a new monitor, including a new deselected interval.
pub struct Monitor {
    timing: Timing,
    last_us: Option<u32>,
    held_us: u64,
    selected: Option<usize>,
    index: Index,
    fault: Option<Fault>,
}

impl Monitor {
    pub fn new(timing: Timing) -> Result<Self, Fault> {
        if timing.deselect_us == 0
            || timing.settle_us == 0
            || !(1..=i32::MAX as u32).contains(&timing.max_gap_us)
        {
            return Err(Fault::Limits);
        }
        Ok(Self {
            timing,
            last_us: None,
            held_us: 0,
            selected: None,
            index: Index::default(),
            fault: None,
        })
    }

    pub fn observe(&mut self, raw: Snapshot) -> Result<Option<Sample>, Fault> {
        if let Some(fault) = self.fault {
            return Err(fault);
        }
        let result = self.update(raw);
        self.fault = result.err();
        result
    }

    /// Require a measured idle tail even when the whole run was passive.
    /// Consuming the monitor prevents appending samples after acceptance.
    pub fn finish(self) -> Result<(), Fault> {
        if let Some(fault) = self.fault {
            return Err(fault);
        }
        if self.selected.is_some() || self.held_us < u64::from(self.timing.deselect_us) {
            return Err(Fault::Incomplete);
        }
        Ok(())
    }

    fn update(&mut self, raw: Snapshot) -> Result<Option<Sample>, Fault> {
        let next = raw.selection()?;
        if let Some(last) = self.last_us.replace(raw.at_us) {
            let delta = raw.at_us.wrapping_sub(last);
            if delta == 0 || delta > i32::MAX as u32 {
                return Err(Fault::Clock);
            }
            if delta > self.timing.max_gap_us {
                return Err(Fault::Gap);
            }
            self.held_us = self
                .held_us
                .checked_add(u64::from(delta))
                .ok_or(Fault::Clock)?;
        } else if next.is_some() {
            return Err(Fault::MissingDeselect);
        }

        if next != self.selected {
            if next.is_some() {
                if self.selected.is_some() {
                    return Err(Fault::MissingDeselect);
                }
                if self.held_us < u64::from(self.timing.deselect_us) {
                    return Err(Fault::ShortDeselect);
                }
            }
            self.selected = next;
            self.held_us = 0;
            self.index = Index::default();
        }
        let Some(unit) = next else { return Ok(None) };
        if self.held_us < u64::from(self.timing.settle_us) {
            return Ok(None);
        }

        let (index_edge, period_us, pulse_us) =
            self.index.observe(raw.port_b & INDEX == 0, self.held_us);
        Ok(Some(Sample {
            unit,
            selected_us: self.held_us,
            track_zero: raw.port_b & TRACK_ZERO == 0,
            protected: raw.port_b & PROTECTED == 0,
            index_edge,
            period_us,
            pulse_us,
        }))
    }
}
