// SPDX-License-Identifier: MIT
use super::*;
use mountweazle_drive_sim::sampling::{Fault as TraceFault, Monitor, Snapshot, Timing};

const TIMING: Timing = Timing {
    deselect_us: 5,
    settle_us: 10,
    max_gap_us: 250_000,
};

fn raw(at_us: u32, low_a: u16, low_b: u16) -> Snapshot {
    Snapshot {
        at_us,
        port_a: !low_a,
        port_b: !low_b,
    }
}

fn monitor() -> Monitor {
    Monitor::new(TIMING).unwrap()
}

#[test]
fn invalid_bounds_cannot_disable_settling_or_ambiguity_checks() {
    for timing in [
        Timing {
            deselect_us: 0,
            ..TIMING
        },
        Timing {
            settle_us: 0,
            ..TIMING
        },
        Timing {
            max_gap_us: 0,
            ..TIMING
        },
        Timing {
            max_gap_us: 1 << 31,
            ..TIMING
        },
    ] {
        assert_eq!(Monitor::new(timing).err(), Some(TraceFault::Limits));
    }
}

#[test]
fn controller_only_rejects_active_outputs_even_with_no_selection() {
    for (low_a, low_b, fault) in [
        (1 << 1, 0, TraceFault::Motor),
        (1 << 3, 0, TraceFault::Motor),
        (0, 1 << 6, TraceFault::Step),
        (0, 1 << 7, TraceFault::WriteGate),
        (1 << 4, 1 << 9, TraceFault::Conflict),
        (1 << 4, 0, TraceFault::MissingDeselect),
    ] {
        let mut trace = monitor();
        assert_eq!(trace.observe(raw(0, low_a, low_b)).unwrap_err(), fault);
        assert_eq!(trace.observe(raw(10, 0, 0)).unwrap_err(), fault);
    }
}

#[test]
fn interrupted_selection_and_time_are_fail_closed() {
    for (second, fault) in [
        (raw(104, 16, 0), TraceFault::ShortDeselect),
        (raw(100, 0, 0), TraceFault::Clock),
        (raw(99, 0, 0), TraceFault::Clock),
        (raw(250101, 0, 0), TraceFault::Gap),
    ] {
        let mut trace = monitor();
        assert!(trace.observe(raw(100, 0, 0)).unwrap().is_none());
        assert_eq!(trace.observe(second).unwrap_err(), fault);
    }
    let mut trace = monitor();
    for sample in [raw(0, 0, 0), raw(5, 16, 0), raw(14, 16, 24)] {
        assert!(trace.observe(sample).unwrap().is_none());
    }
    assert_eq!(
        trace.observe(raw(15, 0, 512)).unwrap_err(),
        TraceFault::MissingDeselect
    );
}

#[test]
fn wrap_and_index_edges_stay_in_one_continuous_selection() {
    let mut trace = monitor();
    let origin = u32::MAX - 19;
    // Establish idle before selecting. The first edge occurs before wrap.
    // The active pulse spans wrap and the next edge is 200 ms later.
    trace.observe(raw(origin, 0, 0)).unwrap();
    let mut sample = |offset, low_b| {
        trace
            .observe(raw(origin.wrapping_add(offset), 16, low_b))
            .unwrap()
    };
    assert!(sample(5, 0).is_none());
    assert!(sample(14, 1024).is_none());
    let first = sample(15, 16).unwrap();
    assert_eq!((first.unit, first.selected_us), (0, 10));
    assert!(first.track_zero && !first.protected);
    let edge = sample(18, 1024).unwrap();
    assert!(edge.index_edge);
    assert_eq!(edge.period_us, None);
    assert!(!sample(19, 1024).unwrap().index_edge);
    assert_eq!(sample(25, 0).unwrap().pulse_us, Some(7));
    assert_eq!(sample(200018, 1024).unwrap().period_us, Some(200000));
    assert!(!sample(450018, 1024).unwrap().index_edge);
    let mut next = |offset, low_b| {
        trace
            .observe(raw(origin.wrapping_add(offset), 0, low_b))
            .unwrap()
    };
    assert!(next(450019, 0).is_none());
    assert!(next(450024, 512).is_none());
    let other = next(450034, 512 | 1024 | 8).unwrap();
    assert_eq!(other.unit, 1);
    assert!(other.protected && !other.track_zero && !other.index_edge);
    assert_eq!(next(450035, 512).unwrap().pulse_us, None);
    let first_edge = next(450036, 512 | 1024).unwrap();
    assert!(first_edge.index_edge);
    assert_eq!(first_edge.period_us, None);
}

#[test]
fn sampled_connector_cannot_authorize_a_write_even_with_permissive_policy() {
    let mut trace = monitor();
    trace.observe(raw(0, 0, 0)).unwrap();
    trace.observe(raw(5, 0, 512)).unwrap();
    let settled = trace.observe(raw(15, 0, 512 | 16)).unwrap().unwrap();
    let pins = settled.pins();
    assert_eq!(
        (
            settled.unit,
            pins.track_zero_n,
            pins.protected_n,
            pins.enable_n
        ),
        (1, 0, 1, 1)
    );
    let mut bus = started();
    let mut units = BOTH;
    units[settled.unit] = pins;
    let (job, result) = run(&mut bus, 2025, GOOD, units, begin(WRITE));
    assert_eq!(result, Err(Denied::Unsafe));
    assert_eq!(job.transfer, 0);
    #[cfg(mw_phy_abi)]
    assert_eq!(
        dispatch(
            Job {
                motors: 2,
                select: 2,
                transfer: 2,
                ..OFF
            },
            units
        ),
        OFF
    );
}

#[test]
fn end_of_trace_requires_an_idle_tail_and_preserves_first_fault() {
    assert_eq!(monitor().finish(), Err(TraceFault::Incomplete));
    for (end, expected) in [
        (raw(4, 0, 0), Err(TraceFault::Incomplete)),
        (raw(5, 0, 0), Ok(())),
        (raw(5, 16, 0), Err(TraceFault::Incomplete)),
        (raw(6, 0, 128), Err(TraceFault::WriteGate)),
    ] {
        let mut trace = monitor();
        trace.observe(raw(0, 0, 0)).unwrap();
        assert_eq!(
            trace.observe(end).err(),
            expected
                .err()
                .filter(|error| *error == TraceFault::WriteGate)
        );
        assert_eq!(trace.finish(), expected);
    }
}
