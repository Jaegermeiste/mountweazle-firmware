// SPDX-License-Identifier: MIT
//! Shared SCSI and UFI sense catalogue. Pinned T10 sense key and ASC/ASCQ
//! registries, UFI 1.0 §§4.11 and 5. Only named conditions can be emitted.
use core::fmt;

/// All four-bit positions. Only keys used by the active catalog compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[rustfmt::skip]
pub enum SenseKey {
               NoSense        = 0x00,
    // UNUSED: RecoveredError = 0x01,
    // UNUSED: NotReady       = 0x02,
               MediumError    = 0x03,
    // UNUSED: HardwareError  = 0x04,
               IllegalRequest = 0x05,
    // UNUSED: UnitAttention  = 0x06,
               DataProtect    = 0x07,
    // UNUSED: BlankCheck     = 0x08,
    // UNUSED: VendorSpecific = 0x09,
    // UNUSED: CopyAborted    = 0x0a,
               AbortedCommand = 0x0b,
    // UNUSED: Reserved       = 0x0c,
    // UNUSED: VolumeOverflow = 0x0d,
               Miscompare     = 0x0e,
    // UNUSED: Completed      = 0x0f,
}

/// T10 ASC/ASCQ index (2024-11-28). Local shorthand for each family.
/// Qualifiers are hexadecimal, grouped by ASC because meanings vary.
/// Active entries use 00. UNUSED lists the remaining defined qualifiers.
/// NN denotes a parameter. Unlisted combinations have no local mapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[rustfmt::skip]
pub enum Asc {
               NoAdditionalInformation    = 0x00, // UNUSED: ASCQ 01-07,11-23
    // UNUSED: MissingIndex               = 0x01, // ASCQ 00
    // UNUSED: SeekIncomplete             = 0x02, // ASCQ 00
    // UNUSED: PeripheralWriteFault       = 0x03, // ASCQ 00-02
    // UNUSED: LogicalUnitNotReady        = 0x04, // ASCQ 00-0E,10-25
    // UNUSED: NoSelection                = 0x05, // ASCQ 00
    // UNUSED: MissingReference           = 0x06, // ASCQ 00
    // UNUSED: MultipleSelection          = 0x07, // ASCQ 00
    // UNUSED: LinkFailure                = 0x08, // ASCQ 00-04
    // UNUSED: TrackingError              = 0x09, // ASCQ 00-05
    // UNUSED: LogOverflow                = 0x0a, // ASCQ 00
    // UNUSED: Warning                    = 0x0b, // ASCQ 00-14
               WriteError                 = 0x0c, // UNUSED: ASCQ 01-12
    // UNUSED: ExternalCopyError          = 0x0d, // ASCQ 00-05
    // UNUSED: BadInformationUnit         = 0x0e, // ASCQ 00-03
    // UNUSED: 0x0f unassigned
    // UNUSED: IdentityCheck              = 0x10, // ASCQ 00-05
               UnrecoveredRead            = 0x11, // UNUSED: ASCQ 01-15
    // UNUSED: MissingIdMark              = 0x12, // ASCQ 00
    // UNUSED: MissingDataMark            = 0x13, // ASCQ 00
    // UNUSED: MissingRecord              = 0x14, // ASCQ 00-07
    // UNUSED: RandomPosition             = 0x15, // ASCQ 00-02
    // UNUSED: SyncMark                   = 0x16, // ASCQ 00-04
    // UNUSED: RecoveredWithoutCorrection = 0x17, // ASCQ 00-09
    // UNUSED: RecoveredWithCorrection    = 0x18, // ASCQ 00-08
    // UNUSED: DefectList                 = 0x19, // ASCQ 00-03
    // UNUSED: ParameterLength            = 0x1a, // ASCQ 00
    // UNUSED: SyncTransfer               = 0x1b, // ASCQ 00
    // UNUSED: MissingDefectList          = 0x1c, // ASCQ 00-02
               VerifyMiscompare           = 0x1d, // UNUSED: ASCQ 01
    // UNUSED: CorrectedId                = 0x1e, // ASCQ 00
    // UNUSED: PartialDefects             = 0x1f, // ASCQ 00
               InvalidOpcode              = 0x20, // UNUSED: ASCQ 01-0F
               LbaOutOfRange              = 0x21, // UNUSED: ASCQ 01-09
    // UNUSED: IllegalFunction            = 0x22, // ASCQ 00
    // UNUSED: InvalidToken               = 0x23, // ASCQ 00-0A
               InvalidCommandField        = 0x24, // UNUSED: ASCQ 01-09
    // UNUSED: UnsupportedLun             = 0x25, // ASCQ 00
               InvalidParameterField      = 0x26, // UNUSED: ASCQ 01-16
               WriteProtected             = 0x27, // UNUSED: ASCQ 01-08
    // UNUSED: MediumMayHaveChanged       = 0x28, // ASCQ 00-03
    // UNUSED: Reset                      = 0x29, // ASCQ 00-07
    // UNUSED: ParametersChanged          = 0x2a, // ASCQ 00-0D,10-16
    // UNUSED: CopyDisconnected           = 0x2b, // ASCQ 00
    // UNUSED: CommandOrder               = 0x2c, // ASCQ 00-13
    // UNUSED: UpdateOverwrite            = 0x2d, // ASCQ 00
    // UNUSED: InsufficientTime           = 0x2e, // ASCQ 00-03
    // UNUSED: CommandsCleared            = 0x2f, // ASCQ 00-03
    // UNUSED: IncompatibleMedium         = 0x30, // ASCQ 00-0A,0C-0D,10-13
    // UNUSED: CorruptFormat              = 0x31, // ASCQ 00-05
    // UNUSED: SpareExhaustion            = 0x32, // ASCQ 00-01
    // UNUSED: TapeLength                 = 0x33, // ASCQ 00
    // UNUSED: Enclosure                  = 0x34, // ASCQ 00
    // UNUSED: EnclosureService           = 0x35, // ASCQ 00-05
    // UNUSED: PrinterSupply              = 0x36, // ASCQ 00
    // UNUSED: Rounding                   = 0x37, // ASCQ 00
    // UNUSED: Notification               = 0x38, // ASCQ 00,02,04,06-09
               SavingUnsupported          = 0x39,
    // UNUSED: MediumAbsent               = 0x3a, // ASCQ 00-04
    // UNUSED: SequentialPosition         = 0x3b, // ASCQ 00-0F,11-1C,20
    // UNUSED: 0x3c unassigned
    // UNUSED: BadIdentify                = 0x3d, // ASCQ 00
    // UNUSED: SelfConfiguration          = 0x3e, // ASCQ 00-04
    // UNUSED: TargetChange               = 0x3f, // ASCQ 00-1A
    // UNUSED: DiagnosticFailure          = 0x40, // ASCQ 00,NN (80-FF component)
    // UNUSED: DataPath                   = 0x41, // ASCQ 00
    // UNUSED: PowerOnTest                = 0x42, // ASCQ 00
    // UNUSED: MessageFailure             = 0x43, // ASCQ 00
    // UNUSED: InternalTargetFailure      = 0x44, // ASCQ 00-01,71
    // UNUSED: Reselection                = 0x45, // ASCQ 00
    // UNUSED: SoftReset                  = 0x46, // ASCQ 00
    // UNUSED: Parity                     = 0x47, // ASCQ 00-06,7F
    // UNUSED: InitiatorError             = 0x48, // ASCQ 00
    // UNUSED: BadMessage                 = 0x49, // ASCQ 00
    // UNUSED: CommandPhase               = 0x4a, // ASCQ 00
    // UNUSED: DataPhase                  = 0x4b, // ASCQ 00-15
    // UNUSED: SelfConfigurationFailure   = 0x4c, // ASCQ 00
    // UNUSED: TaggedOverlap              = 0x4d, // ASCQ NN (task tag)
    // UNUSED: Overlap                    = 0x4e, // ASCQ 00
    // UNUSED: 0x4f unassigned
    // UNUSED: AppendFailure              = 0x50, // ASCQ 00-02
    // UNUSED: EraseFailure               = 0x51, // ASCQ 00-01
    // UNUSED: Cartridge                  = 0x52, // ASCQ 00
    // UNUSED: Loading                    = 0x53, // ASCQ 00-0D
    // UNUSED: HostInterface              = 0x54, // ASCQ 00
    // UNUSED: ResourceFailure            = 0x55, // ASCQ 00-11
    // UNUSED: 0x56 unassigned
    // UNUSED: UnreadableContents         = 0x57, // ASCQ 00
    // UNUSED: MissingGeneration          = 0x58, // ASCQ 00
    // UNUSED: UpdatedBlock               = 0x59, // ASCQ 00
    // UNUSED: OperatorAction             = 0x5a, // ASCQ 00-03
    // UNUSED: LogException               = 0x5b, // ASCQ 00-03
    // UNUSED: ReplicationStatus          = 0x5c, // ASCQ 00-02
    // UNUSED: FailurePrediction          = 0x5d, // ASCQ 00-03,10-1D,20-2C,30-3C,40-4C,50-5C,60-6C,73,FF
    // UNUSED: LowPower                   = 0x5e, // ASCQ 00-0A,41-43,45,47
    // UNUSED: 0x5f unassigned
    // UNUSED: Lamp                       = 0x60, // ASCQ 00
    // UNUSED: VideoCapture               = 0x61, // ASCQ 00-02
    // UNUSED: ScanPosition               = 0x62, // ASCQ 00
    // UNUSED: EndOfUserArea              = 0x63, // ASCQ 00-01
    // UNUSED: TrackMode                  = 0x64, // ASCQ 00-01
    // UNUSED: Voltage                    = 0x65, // ASCQ 00
    // UNUSED: Feeder                     = 0x66, // ASCQ 00-03
    // UNUSED: Configuration              = 0x67, // ASCQ 00-0E
    // UNUSED: UnconfiguredUnit           = 0x68, // ASCQ 00-01
    // UNUSED: DataLoss                   = 0x69, // ASCQ 00-02
    // UNUSED: LogDetails                 = 0x6a, // ASCQ 00
    // UNUSED: StateChange                = 0x6b, // ASCQ 00-02
    // UNUSED: Rebuild                    = 0x6c, // ASCQ 00
    // UNUSED: Recalculation              = 0x6d, // ASCQ 00
    // UNUSED: CommandFailure             = 0x6e, // ASCQ 00
    // UNUSED: KeyExchange                = 0x6f, // ASCQ 00-0A
    // UNUSED: ShortDecompression         = 0x70, // ASCQ NN (algorithm)
    // UNUSED: LongDecompression          = 0x71, // ASCQ 00
    // UNUSED: SessionFixation            = 0x72, // ASCQ 00-07
    // UNUSED: OpticalControl             = 0x73, // ASCQ 00-06,10-11,17
    // UNUSED: Security                   = 0x74, // ASCQ 00-0D,10-12,21,30,40,61-64,6E-6F,71,79
    // UNUSED: 0x75-0x7f unassigned
    // UNUSED: MountWeazleReserved        = 0x80, // ASCQ 00 (local reservation)
    // UNUSED: 0x81-0xff vendor space
}

/// A qualifier is meaningful only in combination with its ASC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
#[rustfmt::skip]
pub enum Ascq {
               Unqualified            = 0,
    // UNUSED: 0x01-0xff by ASC above. Named examples for 04h follow.
    // UNUSED: BecomingReady          = 1,
    // UNUSED: InitializationRequired = 2,
}

pub const FIXED_BYTES  : usize = 18;
    const CURRENT_FIXED: u8    = 0x70;
    const HEADER_BYTES : usize = 8;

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
    NoSense                        => NoSense,        NoAdditionalInformation, Unqualified,            "No sense";
    // UNUSED: BecomingReady       => NotReady,       LogicalUnitNotReady,     BecomingReady,          "Becoming ready";
    // UNUSED: NeedsInitialization => NotReady,       LogicalUnitNotReady,     InitializationRequired, "Initialize required";
    WriteError                     => MediumError,    WriteError,              Unqualified,            "Write error";
    Unreadable                     => MediumError,    UnrecoveredRead,         Unqualified,            "Unrecoverable read";
    Miscompare                     => Miscompare,     VerifyMiscompare,        Unqualified,            "Verify mismatch";
    BadOpcode                      => IllegalRequest, InvalidOpcode,           Unqualified,            "Invalid opcode";
    BadAddress                     => IllegalRequest, LbaOutOfRange,           Unqualified,            "LBA out of range";
    BadField                       => IllegalRequest, InvalidCommandField,     Unqualified,            "Invalid CDB field";
    BadParameter                   => IllegalRequest, InvalidParameterField,   Unqualified,            "Bad parameter field";
    Protected                      => DataProtect,    WriteProtected,          Unqualified,            "Write protected";
    // UNUSED: MediaChanged        => UnitAttention,  MediumMayHaveChanged,    Unqualified,            "Possible disk change";
    // UNUSED: Reset               => UnitAttention,  Reset,                   Unqualified,            "Device or bus reset";
    NoSavedParameters              => IllegalRequest, SavingUnsupported,       Unqualified,            "Saving unsupported";
    // UNUSED: NoMedium            => NotReady,       MediumAbsent,            Unqualified,            "No medium";
    // UNUSED: InternalFailure     => HardwareError,  InternalTargetFailure,   Unqualified,            "Controller failure";
    Aborted                        => AbortedCommand, NoAdditionalInformation, Unqualified,            "Command aborted";
    // Reserved for controlled host experiments. No production error maps here.
    // UNUSED: MountWeazleReserved => VendorSpecific, MountWeazleReserved,     Unqualified,            "MW reserved";
}

impl Sense {
    // Preserve the existing planner and probe API.
    pub const WRITE_ERROR        : Self = Self::WriteError;
    pub const PROTECTED          : Self = Self::Protected;
    pub const BAD_OPCODE         : Self = Self::BadOpcode;
    pub const BAD_FIELD          : Self = Self::BadField;
    pub const NO_SAVED_PARAMETERS: Self = Self::NoSavedParameters;
    pub const BAD_ADDRESS        : Self = Self::BadAddress;
    pub const ABORTED            : Self = Self::Aborted;

    pub const fn bytes(self) -> [u8; 3] {
        let (key, asc, ascq) = self.codes();
        [key as u8, asc as u8, ascq as u8]
    }

    /// Fixed current error, no valid information LBA. Additional length
    /// describes the full reply even when the host truncates the transfer.
    pub fn fixed(self) -> [u8; FIXED_BYTES] {
        fixed_response(self.bytes())
    }
}

fn fixed_response([key, asc, ascq]: [u8; 3]) -> [u8; FIXED_BYTES] {
    let mut data = [0; FIXED_BYTES];
    data[0]  = CURRENT_FIXED;
    data[2]  = key;
    data[7]  = (FIXED_BYTES - HEADER_BYTES) as u8;
    data[12] = asc;
    data[13] = ascq;
    data
}

#[test]
fn fixed_response_preserves_qualified_not_ready_codes() {
    // Exercise nonzero qualifiers without adding a firmware condition.
    for qualifier in [1, 2] {
        let reply = fixed_response([2, 4, qualifier]);
        assert_eq!([reply[2], reply[12], reply[13]], [2, 4, qualifier]);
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
