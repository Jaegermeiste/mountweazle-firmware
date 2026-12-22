// SPDX-License-Identifier: MIT
use mountweazle_core::{
    scsi::{self, Medium, Operation, REPLY_BYTES},
    sense::{Asc, Ascq, FIXED_BYTES, Sense, SenseKey},
};

#[test]
fn keys_are_the_complete_four_bit_field() {
    use SenseKey::*;
    let keys = [
        NoSense,
        RecoveredError,
        NotReady,
        MediumError,
        HardwareError,
        IllegalRequest,
        UnitAttention,
        DataProtect,
        BlankCheck,
        VendorSpecific,
        CopyAborted,
        AbortedCommand,
        Reserved,
        VolumeOverflow,
        Miscompare,
        Completed,
    ];
    for (code, key) in keys.into_iter().enumerate() {
        assert_eq!(key as usize, code);
    }
    assert_eq!(size_of::<SenseKey>(), 1);
    assert_eq!(size_of::<Sense>(), 1);
    assert_eq!(Sense::default(), Sense::NoSense);
    assert_eq!(
        Sense::NeedsInitialization.codes(),
        (
            NotReady,
            Asc::LogicalUnitNotReady,
            Ascq::InitializationRequired
        )
    );
}

#[test]
fn golden_fixed_sense_across_both_planners() {
    // Independently specified octets, including the historical planner aliases.
    let cases = [
        (Sense::NoSense, [0, 0, 0]),
        (Sense::BecomingReady, [2, 4, 1]),
        (Sense::NeedsInitialization, [2, 4, 2]),
        (Sense::WRITE_ERROR, [3, 0x0c, 0]),
        (Sense::Unreadable, [3, 0x11, 0]),
        (Sense::Miscompare, [0x0e, 0x1d, 0]),
        (Sense::BAD_OPCODE, [5, 0x20, 0]),
        (Sense::BAD_ADDRESS, [5, 0x21, 0]),
        (Sense::BAD_FIELD, [5, 0x24, 0]),
        (Sense::BadParameter, [5, 0x26, 0]),
        (Sense::PROTECTED, [7, 0x27, 0]),
        (Sense::MediaChanged, [6, 0x28, 0]),
        (Sense::Reset, [6, 0x29, 0]),
        (Sense::NO_SAVED_PARAMETERS, [5, 0x39, 0]),
        (Sense::NoMedium, [2, 0x3a, 0]),
        (Sense::InternalFailure, [4, 0x44, 0]),
        (Sense::ABORTED, [0xb, 0, 0]),
        (Sense::MountWeazleReserved, [9, 0x80, 0]),
    ];
    assert_eq!(cases.len(), Sense::ALL.len());
    for (index, (condition, [key, asc, ascq])) in cases.into_iter().enumerate() {
        assert_eq!(condition, Sense::ALL[index]);
        assert!(
            !cases[..index]
                .iter()
                .any(|entry| entry.1 == [key, asc, ascq])
        );
        let expected = [
            0x70, 0, key, 0, 0, 0, 0, 10, 0, 0, 0, 0, asc, ascq, 0, 0, 0, 0,
        ];
        assert_eq!(condition.fixed(), expected);
        assert_eq!(condition.bytes(), [key, asc, ascq]);
        assert_eq!(
            condition.to_string(),
            format!("{key:02X}/{asc:02X}/{ascq:02X} {}", condition.description())
        );
        for allocation in 0..=u8::MAX {
            let cdb = [3, 0, 0, 0, allocation, 0, 0, 0, 0, 0, 0, 0];
            for ufi in [false, true] {
                let mut reply = [0xa5; REPLY_BYTES];
                let result = if ufi {
                    scsi::prepare_ufi_read(&cdb, condition, Medium::Synthetic1440, &mut reply)
                } else {
                    scsi::prepare(&cdb[..6], condition, Medium::Synthetic1440, &mut reply)
                };
                assert!(
                    matches!(result,Ok(Operation::Sense(length)) if length==FIXED_BYTES.min(allocation.into()))
                );
                assert_eq!(reply[..FIXED_BYTES], expected);
                assert!(reply[FIXED_BYTES..].iter().all(|&byte| byte == 0));
            }
        }
    }
}
