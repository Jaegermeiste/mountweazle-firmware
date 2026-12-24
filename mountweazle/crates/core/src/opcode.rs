// SPDX-License-Identifier: MIT
//! Command bytes shared by the synthetic SCSI and UFI planners.
//! Keep the independent vectors in command-compliance.csv and the host tests.
use super::Sense;

pub(super) const CDB_6                 : usize =  6;
pub(super) const CDB_10                : usize = 10;
pub(super) const CDB_12                : usize = 12;
pub(super) const CDB_16                : usize = 16;
pub(super) const UFI_BYTES             : usize = 12;

pub(super) const TEST_UNIT_READY       : u8    = 0x00;
pub(super) const REZERO_UNIT           : u8    = 0x01;
pub(super) const REQUEST_SENSE         : u8    = 0x03;
pub(super) const FORMAT_UNIT           : u8    = 0x04;
pub(super) const INQUIRY               : u8    = 0x12;
pub(super) const MODE_SENSE_6          : u8    = 0x1a;
pub(super) const START_STOP_UNIT       : u8    = 0x1b;
pub(super) const SEND_DIAGNOSTIC       : u8    = 0x1d;
pub(super) const PREVENT_ALLOW_REMOVAL : u8    = 0x1e;
pub(super) const READ_FORMAT_CAPACITIES: u8    = 0x23;
pub(super) const READ_CAPACITY_10      : u8    = 0x25;
pub(super) const READ_10               : u8    = 0x28;
pub(super) const WRITE_10              : u8    = 0x2a;
pub(super) const SEEK_10               : u8    = 0x2b;
pub(super) const WRITE_AND_VERIFY_10   : u8    = 0x2e;
pub(super) const VERIFY_10             : u8    = 0x2f;
pub(super) const SYNCHRONIZE_CACHE_10  : u8    = 0x35;
pub(super) const MODE_SELECT_10        : u8    = 0x55;
pub(super) const MODE_SENSE_10         : u8    = 0x5a;
pub(super) const READ_12               : u8    = 0xa8;
pub(super) const WRITE_12              : u8    = 0xaa;

/// Meaningful bytes in a complete-transfer command. UFI requires a
/// 12-byte packet with zero padding after these bytes (UFI 1.0 §3).
/// The restricted read planners keep their own opcode allowlists.
pub(super) fn command_width(opcode: u8, ufi: bool) -> Result<usize, Sense> {
    Ok(match opcode {
          TEST_UNIT_READY
        | REZERO_UNIT
        | REQUEST_SENSE
        | INQUIRY
        | START_STOP_UNIT
        | SEND_DIAGNOSTIC
        | PREVENT_ALLOW_REMOVAL        => CDB_6,

          MODE_SENSE_6 if !ufi         => CDB_6,

          READ_FORMAT_CAPACITIES
        | READ_CAPACITY_10
        | READ_10
        | WRITE_10
        | SEEK_10
        | WRITE_AND_VERIFY_10
        | VERIFY_10
        | MODE_SELECT_10
        | MODE_SENSE_10                => CDB_10,

          SYNCHRONIZE_CACHE_10 if !ufi => CDB_10,
        // USB floppy descriptor form on both profiles. No implicit SBC format.
          FORMAT_UNIT
        | READ_12
        | WRITE_12                     => CDB_12,
          _                            => return Err(Sense::BAD_OPCODE),
    })
}
