// SPDX-License-Identifier: MIT
//! USB MSC Bulk-Only Transport 1.0, sections 5.1 and 6.2.

/// BOT 1.0 §5.1, bCBWLUN occupies four bits.
pub const MAX_LUN   : u8    = 0x0f;

/// Start of CBWCB in a validated command wrapper (BOT §5.1).
pub const CDB_OFFSET: usize = 15;

/// The host's declared data phase, independent of the SCSI command's intent.
#[derive(Debug, PartialEq, Eq)]
pub enum HostTransfer {
    None,
    In(u32),
    Out(u32),
}

/// Decoded wrapper. The caller retains the completed USB receive buffer.
#[derive(Debug, PartialEq, Eq)]
pub struct Command<'a> {
    /// Opaque bytes to echo in the command status wrapper.
    pub tag     : [u8; 4],
    pub transfer: HostTransfer,
    pub lun     : u8,
    /// Only the declared command bytes, excluding wrapper padding.
    pub cdb     : &'a [u8],
}

/// Framing errors require transport reset recovery. Field errors describe
/// a correctly framed wrapper that cannot be dispatched as supplied.
#[derive(Debug, PartialEq, Eq)]
pub enum DecodeError {
    InvalidFraming,
    ReservedFlags,
    UnsupportedLun,
    InvalidCommandLength,
}

/// Decode a complete CBW received in the command phase. `max_lun` is the
/// inclusive highest supported LUN. The caller must enforce phase ordering,
/// subclass-specific CDB semantics and transfer limits before dispatch.
/// This function borrows the packet, performs no I/O and allocates no memory.
pub fn decode(packet: &[u8], max_lun: u8) -> Result<Command<'_>, DecodeError> {
    let bytes: &[u8; 31] = packet.try_into().map_err(|_| DecodeError::InvalidFraming)?;

    if &bytes[..4] != b"USBC" {
        return Err(DecodeError::InvalidFraming);
    }

    let flags = bytes[12];

    if flags & 0x7f != 0 {
        return Err(DecodeError::ReservedFlags);
    }

    let lun = bytes[13];

    if lun > MAX_LUN || lun > max_lun {
        return Err(DecodeError::UnsupportedLun);
    }

    let command_length = usize::from(bytes[14]);

    if !(1..=16).contains(&command_length) {
        return Err(DecodeError::InvalidCommandLength);
    }

    let length = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);

    let transfer = match (length, flags) {
        (0, _)    => HostTransfer::None,
        (_, 0x80) => HostTransfer::In(length),
        _         => HostTransfer::Out(length),
    };

    Ok(Command {
        tag: [bytes[4], bytes[5], bytes[6], bytes[7]],
        transfer,
        lun,
        cdb: &bytes[CDB_OFFSET..CDB_OFFSET + command_length],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inquiry() -> [u8; 31] {
        let mut cbw = [0; 31];
        cbw[..16].copy_from_slice(b"USBC\x12\x34\x00\xff\x24\x00\x00\x00\x80\x00\x06\x12");
        cbw[19] = 36;
        cbw
    }

    #[test]
    fn decodes_inquiry_and_ignores_padding() {
        let mut bytes = inquiry();
        bytes[21..].fill(0xff);
        let command = decode(&bytes, 0).unwrap();
        assert_eq!(command.tag,       [0x12, 0x34, 0, 0xff]);
        assert_eq!(command.transfer,  HostTransfer::In(36));
        assert_eq!(command.cdb,      &[0x12, 0, 0, 0, 36, 0]);
    }

    #[test]
    fn checks_framing_before_fields() {
        let mut bytes = inquiry();
        bytes[14] = 0;

        for size in 0..31 {
            assert_eq!(decode(&bytes[..size], 0), Err(DecodeError::InvalidFraming));
        }

        let mut long = [0; 32];
        long[..31].copy_from_slice(&inquiry());
        assert_eq!(decode(&long, 0), Err(DecodeError::InvalidFraming));
        bytes[3] = b'S';
        assert_eq!(decode(&bytes, 0), Err(DecodeError::InvalidFraming));
    }

    #[test]
    fn checks_each_command_length_and_lun_encoding() {
        let mut bytes = inquiry();

        for value in 0..=255 {
            bytes[14] = value;

            if (1..=16).contains(&value) {
                assert_eq!(decode(&bytes, 0).unwrap().cdb.len(), usize::from(value));
            } else {
                assert_eq!(decode(&bytes, 0), Err(DecodeError::InvalidCommandLength));
            }
        }

        bytes[14] = 6;

        for max_lun in 0..=15 {
            for lun in 0..=255 {
                bytes[13] = lun;
                assert_eq!(decode(&bytes, max_lun).is_ok(), lun <= max_lun);
            }
        }
    }

    #[test]
    fn preserves_data_length_and_checks_all_flags() {
        let mut bytes = inquiry();

        for length in [0, 0x12345678u32, u32::MAX] {
            bytes[8..12].copy_from_slice(&length.to_le_bytes());

            for flags in 0..=255 {
                bytes[12] = flags;

                let expected = match (flags, length) {
                    (0 | 0x80, 0)          => Ok(HostTransfer::None),
                    (0, transfer_bytes)    => Ok(HostTransfer::Out(transfer_bytes)),
                    (0x80, transfer_bytes) => Ok(HostTransfer::In(transfer_bytes)),
                    _                      => Err(DecodeError::ReservedFlags),
                };

                assert_eq!(decode(&bytes, 0).map(|command| command.transfer), expected);
            }
        }
    }
}
