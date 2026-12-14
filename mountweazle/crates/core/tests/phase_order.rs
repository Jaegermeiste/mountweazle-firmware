// SPDX-License-Identifier: MIT
use mountweazle_core::{
    bot::HostTransfer::{self, In, None as NoData, Out},
    transport::{Error, Phase, Pipe, Transport},
};

fn wrapper(host: HostTransfer) -> [u8; 31] {
    let mut cbw = [0; 31];
    cbw[..8].copy_from_slice(b"USBCtag!");
    let bytes = match host {
        NoData => 0,
        In(n) => {
            cbw[12] = 0x80;
            n
        }
        Out(n) => n,
    };
    cbw[8..12].copy_from_slice(&bytes.to_le_bytes());
    cbw[14] = 6;
    cbw
}

#[test]
fn thirteen_bot_phase_cases() {
    use Pipe::{In as I, Out as O};
    // BOT Table 6.1 order. Independent expected data, halt, residue and status.
    let cases = [
        (NoData, NoData, 0, None, 0, 0),
        (NoData, In(4), 0, None, 0, 2),
        (NoData, Out(4), 0, None, 0, 2),
        (In(8), NoData, 0, Some(I), 8, 0),
        (In(8), In(4), 4, Some(I), 4, 0),
        (In(8), In(8), 8, None, 0, 0),
        (In(8), In(12), 0, Some(I), 8, 2),
        (In(8), Out(8), 0, Some(I), 8, 2),
        (Out(8), NoData, 0, Some(O), 8, 0),
        (Out(8), In(8), 0, Some(O), 8, 2),
        (Out(8), Out(4), 4, Some(O), 4, 0),
        (Out(8), Out(8), 8, None, 0, 0),
        (Out(8), Out(12), 0, Some(O), 8, 2),
    ];
    for (host, device, count, halt, residue, code) in cases {
        let mut t = Transport::default();
        t.command(&wrapper(host), 0).unwrap();
        assert_eq!(t.take_status(), Err(Error::WrongPhase));
        t.plan(device).unwrap();
        if code == 0 {
            if count > 0 {
                let Phase::Transfer(pipe) = t.phase() else {
                    panic!("expected data")
                };
                assert_eq!(t.finish(true), Err(Error::IncompleteData));
                t.progress(pipe, count).unwrap();
            }
            t.finish(true).unwrap();
        }
        if let Some(pipe) = halt {
            assert_eq!(t.phase(), Phase::HaltForStatus(pipe));
            assert_eq!(t.take_status(), Err(Error::WrongPhase));
            t.clear_halt(pipe).unwrap();
        }
        let csw = t.take_status().unwrap();
        assert_eq!(&csw[..8], b"USBStag!");
        assert_eq!(u32::from_le_bytes(csw[8..12].try_into().unwrap()), residue);
        assert_eq!(csw[12], code);
        assert_eq!(t.take_status(), Err(Error::WrongPhase));
        t.status_sent().unwrap();
        assert_eq!(
            t.phase(),
            if code == 2 {
                Phase::HaltBoth
            } else {
                Phase::AwaitCommand
            }
        );
    }
}

#[test]
fn partial_failure_accounts_only_relevant_bytes() {
    for pipe in [Pipe::In, Pipe::Out] {
        let transfer = || {
            if pipe == Pipe::In {
                In(u32::MAX)
            } else {
                Out(u32::MAX)
            }
        };
        let other = if pipe == Pipe::In {
            Pipe::Out
        } else {
            Pipe::In
        };
        let mut t = Transport::default();
        t.command(&wrapper(transfer()), 0).unwrap();
        t.plan(transfer()).unwrap();
        assert_eq!(t.progress(other, 1), Err(Error::WrongPhase));
        t.progress(pipe, 2).unwrap();
        assert_eq!(t.progress(pipe, u32::MAX), Err(Error::InvalidCount));
        t.progress(pipe, 3).unwrap();
        t.finish(false).unwrap();
        assert_eq!(t.clear_halt(other), Err(Error::WrongPhase));
        assert_eq!(t.take_status(), Err(Error::WrongPhase));
        t.clear_halt(pipe).unwrap();
        let csw = t.take_status().unwrap();
        assert_eq!(csw[12], 1);
        assert_eq!(&csw[8..12], &(u32::MAX - 5).to_le_bytes());
        t.status_sent().unwrap();
        assert_eq!(t.phase(), Phase::AwaitCommand);
    }
}

#[test]
fn invalid_or_premature_wrapper_requires_reset() {
    let mut t = Transport::default();
    assert!(matches!(t.command(&[0; 31], 0), Err(Error::Wrapper(_))));
    assert_eq!(t.phase(), Phase::HaltBoth);
    assert_eq!(t.clear_halt(Pipe::In), Err(Error::WrongPhase));
    t.bulk_reset();
    t.clear_halt(Pipe::In).unwrap();
    t.clear_halt(Pipe::Out).unwrap();
    t.command(&wrapper(NoData), 0).unwrap();
    t.plan(NoData).unwrap();
    t.finish(true).unwrap();
    t.take_status().unwrap();
    assert_eq!(t.command(&wrapper(NoData), 0), Err(Error::WrongPhase));
    assert_eq!(t.status_sent(), Err(Error::WrongPhase));
    assert_eq!(t.phase(), Phase::HaltBoth);
}

#[test]
fn reset_cancels_every_active_stage_and_requires_ordered_clears() {
    for stage in 0..6 {
        let mut t = Transport::default();
        if stage > 0 {
            t.command(&wrapper(In(4)), 0).unwrap();
        }
        if stage > 1 {
            t.plan(In(4)).unwrap();
            t.progress(Pipe::In, 1).unwrap();
        }
        if stage > 2 {
            t.finish(false).unwrap();
        }
        if stage > 3 {
            t.clear_halt(Pipe::In).unwrap();
        }
        if stage > 4 {
            t.take_status().unwrap();
        }
        t.bulk_reset();
        assert_eq!(t.status_sent(), Err(Error::WrongPhase));
        assert_eq!(t.take_status(), Err(Error::WrongPhase));
        assert_eq!(t.progress(Pipe::In, 1), Err(Error::WrongPhase));
        assert_eq!(t.clear_halt(Pipe::Out), Err(Error::WrongPhase));
        t.clear_halt(Pipe::In).unwrap();
        t.bulk_reset();
        assert_eq!(t.clear_halt(Pipe::Out), Err(Error::WrongPhase));
        t.clear_halt(Pipe::In).unwrap();
        assert_eq!(t.command(&wrapper(NoData), 0), Err(Error::WrongPhase));
        t.clear_halt(Pipe::Out).unwrap();
        let mut fresh = wrapper(NoData);
        fresh[4..8].copy_from_slice(b"new!");
        t.command(&fresh, 0).unwrap();
        t.plan(NoData).unwrap();
        t.finish(true).unwrap();
        assert_eq!(&t.take_status().unwrap()[4..], b"new!\0\0\0\0\0");
    }
}
