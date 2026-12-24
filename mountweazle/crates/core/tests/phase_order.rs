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

        In(transfer_bytes) => {
            cbw[12] = 0x80;
            transfer_bytes
        }

        Out(transfer_bytes) => transfer_bytes,
    };

    cbw[8..12].copy_from_slice(&bytes.to_le_bytes());
    cbw[14] = 6;
    cbw
}

#[test]
fn thirteen_bot_phase_cases() {
    use Pipe::{In as InPipe, Out as OutPipe};
    // BOT Table 6.1 order. Independent expected data, halt, residue and status.
    let cases = [
        (NoData, NoData,  0, None,          0, 0),
        (NoData, In(4),   0, None,          0, 2),
        (NoData, Out(4),  0, None,          0, 2),
        (In(8),  NoData,  0, Some(InPipe),  8, 0),
        (In(8),  In(4),   4, Some(InPipe),  4, 0),
        (In(8),  In(8),   8, None,          0, 0),
        (In(8),  In(12),  0, Some(InPipe),  8, 2),
        (In(8),  Out(8),  0, Some(InPipe),  8, 2),
        (Out(8), NoData,  0, Some(OutPipe), 8, 0),
        (Out(8), In(8),   0, Some(OutPipe), 8, 2),
        (Out(8), Out(4),  4, Some(OutPipe), 4, 0),
        (Out(8), Out(8),  8, None,          0, 0),
        (Out(8), Out(12), 0, Some(OutPipe), 8, 2),
    ];

    for (host, device, count, halt, residue, code) in cases {
        let mut transport = Transport::default();
        transport.command(&wrapper(host), 0).unwrap();
        assert_eq!(transport.take_status(), Err(Error::WrongPhase));
        transport.plan(device).unwrap();

        if code == 0 {
            if count > 0 {
                let Phase::Transfer(pipe) = transport.phase() else {
                    panic!("expected data")
                };
                assert_eq!(transport.finish(true), Err(Error::IncompleteData));
                transport.progress(pipe, count).unwrap();
            }

            transport.finish(true).unwrap();
        }

        if let Some(pipe) = halt {
            assert_eq!(transport.phase(),       Phase::HaltForStatus(pipe));
            assert_eq!(transport.take_status(), Err(Error::WrongPhase));
            transport.clear_halt(pipe).unwrap();
        }

        let csw = transport.take_status().unwrap();
        assert_eq!(&csw[..8],                                           b"USBStag!");
        assert_eq!( u32::from_le_bytes(csw[8..12].try_into().unwrap()), residue);
        assert_eq!( csw[12],                                            code);
        assert_eq!( transport.take_status(),                            Err(Error::WrongPhase));
        transport.status_sent().unwrap();
        assert_eq!(
            transport.phase(),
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

        let mut transport = Transport::default();
        transport.command(&wrapper(transfer()), 0).unwrap();
        transport.plan(transfer()).unwrap();
        assert_eq!(transport.progress(other, 1), Err(Error::WrongPhase));
        transport.progress(pipe, 2).unwrap();
        assert_eq!(transport.progress(pipe, u32::MAX), Err(Error::InvalidCount));
        transport.progress(pipe, 3).unwrap();
        transport.finish(false).unwrap();
        assert_eq!(transport.clear_halt(other), Err(Error::WrongPhase));
        assert_eq!(transport.take_status(),     Err(Error::WrongPhase));
        transport.clear_halt(pipe).unwrap();
        let csw = transport.take_status().unwrap();
        assert_eq!( csw[12],     1);
        assert_eq!(&csw[8..12], &(u32::MAX - 5).to_le_bytes());
        transport.status_sent().unwrap();
        assert_eq!(transport.phase(), Phase::AwaitCommand);
    }
}

#[test]
fn invalid_or_premature_wrapper_requires_reset() {
    let mut transport = Transport::default();
    assert!(matches!(
        transport.command(&[0; 31], 0),
        Err(Error::Wrapper(_))
    ));
    assert_eq!(transport.phase(),              Phase::HaltBoth);
    assert_eq!(transport.clear_halt(Pipe::In), Err(Error::WrongPhase));
    transport.bulk_reset();
    transport.clear_halt(Pipe::In).unwrap();
    transport.clear_halt(Pipe::Out).unwrap();
    transport.command(&wrapper(NoData), 0).unwrap();
    transport.plan(NoData).unwrap();
    transport.finish(true).unwrap();
    transport.take_status().unwrap();
    assert_eq!(
        transport.command(&wrapper(NoData), 0),
        Err(Error::WrongPhase)
    );
    assert_eq!(transport.status_sent(), Err(Error::WrongPhase));
    assert_eq!(transport.phase(),       Phase::HaltBoth);
}

#[test]
fn reset_cancels_every_active_stage_and_requires_ordered_clears() {
    for stage in 0..6 {
        let mut transport = Transport::default();

        if stage > 0 {
            transport.command(&wrapper(In(4)), 0).unwrap();
        }

        if stage > 1 {
            transport.plan(In(4)).unwrap();
            transport.progress(Pipe::In, 1).unwrap();
        }

        if stage > 2 {
            transport.finish(false).unwrap();
        }

        if stage > 3 {
            transport.clear_halt(Pipe::In).unwrap();
        }

        if stage > 4 {
            transport.take_status().unwrap();
        }

        transport.bulk_reset();
        assert_eq!(transport.status_sent(),         Err(Error::WrongPhase));
        assert_eq!(transport.take_status(),         Err(Error::WrongPhase));
        assert_eq!(transport.progress(Pipe::In, 1), Err(Error::WrongPhase));
        assert_eq!(transport.clear_halt(Pipe::Out), Err(Error::WrongPhase));
        transport.clear_halt(Pipe::In).unwrap();
        transport.bulk_reset();
        assert_eq!(transport.clear_halt(Pipe::Out), Err(Error::WrongPhase));
        transport.clear_halt(Pipe::In).unwrap();
        assert_eq!(
            transport.command(&wrapper(NoData), 0),
            Err(Error::WrongPhase)
        );
        transport.clear_halt(Pipe::Out).unwrap();
        let mut fresh = wrapper(NoData);
        fresh[4..8].copy_from_slice(b"new!");
        transport.command(&fresh, 0).unwrap();
        transport.plan(NoData).unwrap();
        transport.finish(true).unwrap();
        assert_eq!(&transport.take_status().unwrap()[4..], b"new!\0\0\0\0\0");
    }
}

#[test]
fn seeded_wrapper_mutations_cannot_bypass_recovery_or_read_only_planners() {
    use mountweazle_core::scsi::{self, Medium, Operation, REPLY_BYTES, Sense};

    // Reproducible byte mutations. Preserve enough wrappers to reach both
    // planners for every opcode and declared length, including padding.
    let mut seed      = 0x2450_1398u32;
    let mut transport = Transport::default();
    let mut reply     = [0; REPLY_BYTES];

    for opcode in 0..=u8::MAX {
        for width in 1..=16 {
            for mutation in 0..8 {
                let mut wire = wrapper(In(u32::MAX));

                for byte in &mut wire[16..] {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    *byte = seed as u8;
                }

                wire[14] = width;
                wire[15] = opcode;
                let mut length = wire.len();

                match mutation {
                    0 => wire[16..].fill(0),
                    1 => {}
                    2 => wire[0] ^= 1,
                    3 => wire[12] |= 1 << (seed % 7),
                    4 => wire[13] = 2 + (seed % 254) as u8,
                    5 => wire[14] = 0,
                    6 => wire[14] = 17 + (seed % 239) as u8,
                    _ => length = seed as usize % 31,
                }

                let decoded = transport.command(&wire[..length], 1);

                if mutation < 2 {
                    let command = decoded.unwrap();
                    assert_eq!(command.cdb.len(), usize::from(width));

                    for prepare in [scsi::prepare, scsi::prepare_ufi_read] {
                        let medium = Medium::Synthetic1440;

                        match prepare(command.cdb, Sense::default(), medium, &mut reply) {
                            Ok(Operation::Write { .. }) => panic!("write on read-only media"),

                            Ok(Operation::Read { start, bytes }) => {
                                assert!(start + bytes <= medium.blocks() as usize * scsi::BLOCK);
                            }

                            Ok(Operation::Reply(bytes) | Operation::Sense(bytes)) => {
                                assert!(bytes <= reply.len());
                            }

                            Ok(Operation::Ready) | Err(_) => {}
                        }
                    }
                } else {
                    assert!(matches!(decoded, Err(Error::Wrapper(_))));
                    assert_eq!(transport.phase(),      Phase::HaltBoth);
                    assert_eq!(transport.plan(NoData), Err(Error::WrongPhase));
                }

                transport.bulk_reset();
                transport.clear_halt(Pipe::In).unwrap();
                transport.clear_halt(Pipe::Out).unwrap();
                assert_eq!(transport.phase(), Phase::AwaitCommand);
            }
        }
    }
}
