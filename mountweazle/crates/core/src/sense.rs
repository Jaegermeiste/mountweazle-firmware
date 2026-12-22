// SPDX-License-Identifier: MIT
//! Shared SCSI and UFI sense catalogue. Pinned T10 sense key and ASC/ASCQ
//! registries, UFI 1.0 §§4.11 and 5. Only named conditions can be emitted.
use core::fmt;

/// The complete four-bit field. T10 leaves 0Ch unassigned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SenseKey {
    NoSense = 0x00,
    RecoveredError = 0x01,
    NotReady = 0x02,
    MediumError = 0x03,
    HardwareError = 0x04,
    IllegalRequest = 0x05,
    UnitAttention = 0x06,
    DataProtect = 0x07,
    BlankCheck = 0x08,
    VendorSpecific = 0x09,
    CopyAborted = 0x0a,
    AbortedCommand = 0x0b,
    Reserved = 0x0c,
    VolumeOverflow = 0x0d,
    Miscompare = 0x0e,
    Completed = 0x0f,
}

/// Additional sense codes used or reserved by MountWeazle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Asc {
    NoAdditionalInformation = 0,
    LogicalUnitNotReady = 0x04,
    WriteError = 0x0c,
    UnrecoveredRead = 0x11,
    VerifyMiscompare = 0x1d,
    InvalidOpcode = 0x20,
    LbaOutOfRange = 0x21,
    InvalidCommandField = 0x24,
    InvalidParameterField = 0x26,
    WriteProtected = 0x27,
    MediumMayHaveChanged = 0x28,
    Reset = 0x29,
    SavingUnsupported = 0x39,
    MediumAbsent = 0x3a,
    InternalTargetFailure = 0x44,
    MountWeazleReserved = 0x80,
}

/// A qualifier is meaningful only in combination with its ASC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Ascq {
    Unqualified = 0,
    BecomingReady = 1,          // 04h
    InitializationRequired = 2, // 04h
}

pub const FIXED_BYTES: usize = 18;
const CURRENT_FIXED: u8 = 0x70;
const HEADER_BYTES: usize = 8;

/// Keep wire codes separate from diagnostic strings so builds without
/// textual diagnostics can discard the descriptions. Never persist a
/// discriminant or decode host bytes as a Rust enum.
macro_rules! conditions {
    ($($(#[$attr:meta])* $name:ident => $key:ident, $asc:ident, $ascq:ident, $description:literal;)+) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum Sense { $($(#[$attr])* $name,)+ }
        impl Sense {
            pub const ALL: &'static [Self] = &[$(Self::$name,)+];
            pub const fn codes(self) -> (SenseKey, Asc, Ascq) {
                match self {$(Self::$name => (SenseKey::$key, Asc::$asc, Ascq::$ascq),)+}
            }
            pub const fn description(self) -> &'static str {
                match self {$(Self::$name => $description,)+}
            }
        }
    };
}

conditions! {
    #[default]
    NoSense => NoSense, NoAdditionalInformation, Unqualified, "No sense";
    BecomingReady => NotReady, LogicalUnitNotReady, BecomingReady, "Becoming ready";
    NeedsInitialization => NotReady, LogicalUnitNotReady, InitializationRequired, "Initialize required";
    WriteError => MediumError, WriteError, Unqualified, "Write error";
    Unreadable => MediumError, UnrecoveredRead, Unqualified, "Unrecoverable read";
    Miscompare => Miscompare, VerifyMiscompare, Unqualified, "Verify mismatch";
    BadOpcode => IllegalRequest, InvalidOpcode, Unqualified, "Invalid opcode";
    BadAddress => IllegalRequest, LbaOutOfRange, Unqualified, "LBA out of range";
    BadField => IllegalRequest, InvalidCommandField, Unqualified, "Invalid CDB field";
    BadParameter => IllegalRequest, InvalidParameterField, Unqualified, "Bad parameter field";
    Protected => DataProtect, WriteProtected, Unqualified, "Write protected";
    MediaChanged => UnitAttention, MediumMayHaveChanged, Unqualified, "Possible disk change";
    Reset => UnitAttention, Reset, Unqualified, "Device or bus reset";
    NoSavedParameters => IllegalRequest, SavingUnsupported, Unqualified, "Saving unsupported";
    NoMedium => NotReady, MediumAbsent, Unqualified, "No medium";
    InternalFailure => HardwareError, InternalTargetFailure, Unqualified, "Controller failure";
    Aborted => AbortedCommand, NoAdditionalInformation, Unqualified, "Command aborted";
    // Reserved for controlled host experiments. No production error maps here.
    MountWeazleReserved => VendorSpecific, MountWeazleReserved, Unqualified, "MW reserved";
}

impl Sense {
    // Preserve the existing planner and probe API.
    pub const WRITE_ERROR: Self = Self::WriteError;
    pub const PROTECTED: Self = Self::Protected;
    pub const BAD_OPCODE: Self = Self::BadOpcode;
    pub const BAD_FIELD: Self = Self::BadField;
    pub const NO_SAVED_PARAMETERS: Self = Self::NoSavedParameters;
    pub const BAD_ADDRESS: Self = Self::BadAddress;
    pub const ABORTED: Self = Self::Aborted;

    pub const fn bytes(self) -> [u8; 3] {
        let (key, asc, ascq) = self.codes();
        [key as u8, asc as u8, ascq as u8]
    }

    /// Fixed current error, no valid information LBA. Additional length
    /// describes the full reply even when the host truncates the transfer.
    pub fn fixed(self) -> [u8; FIXED_BYTES] {
        let mut data = [0; FIXED_BYTES];
        let [key, asc, ascq] = self.bytes();
        data[0] = CURRENT_FIXED;
        data[2] = key;
        data[7] = (FIXED_BYTES - HEADER_BYTES) as u8;
        data[12] = asc;
        data[13] = ascq;
        data
    }
}

impl fmt::Display for Sense {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [key, asc, ascq] = self.bytes();
        write!(
            output,
            "{key:02X}/{asc:02X}/{ascq:02X} {}",
            self.description()
        )
    }
}
