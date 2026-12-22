// SPDX-License-Identifier: MIT
//! Replay exactly two synthetic partition snapshots from stdin. No device APIs.
mod stage32;
use stage32::{
    ASSET_ATTRIBUTES, PACKET_BYTES, PARTITION_SECTORS, ROOT_ENTRIES, SECTOR_BYTES, STATIC_START,
    Stage,
};
use std::io::{self, Read, Write};

const PART_BYTES: usize = PARTITION_SECTORS * SECTOR_BYTES;
const ROOT_START: usize = 2 * SECTOR_BYTES;
const ENTRY     : usize = 32;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input     = io::stdin().lock();
    let mut original  = [0; PART_BYTES];
    let mut candidate = [0; PART_BYTES];
    input.read_exact(&mut original)?;
    input.read_exact(&mut candidate)?;

    if     input.read(&mut [0])?                                         != 0
        || usize::from(u16::from_le_bytes([original[17], original[18]])) != ROOT_ENTRIES
        || usize::from(u16::from_le_bytes([original[19], original[20]])) != PARTITION_SECTORS
    {
        return Err("expected two 52-sector snapshots with expanded root".into());
    }

    for (index, name, cluster) in [
        (7, b"MWCTRL05ICO", STATIC_START - 2),
        (8, b"AUTORUN INF", PARTITION_SECTORS - 3),
    ] {
        let start = ROOT_START + index * ENTRY;

        if original[start..start + 11] != *name
            || original[start + 11] != ASSET_ATTRIBUTES
            || usize::from(u16::from_le_bytes([
                original[start + 26],
                original[start + 27],
            ])) != cluster
        {
            return Err("unexpected static mapping".into());
        }
    }

    let mut stage   = Stage::empty();
    let     packets = SECTOR_BYTES / PACKET_BYTES;

    for (index, packet) in original.as_chunks::<PACKET_BYTES>().0.iter().enumerate() {
        stage.seed(index / packets, index % packets, packet);
    }

    if !stage.begin(0, PARTITION_SECTORS) {
        return Err("invalid transfer".into());
    }

    for (index, (base, data)) in original
        .as_chunks::<PACKET_BYTES>()
        .0
        .iter()
        .zip(candidate.as_chunks_mut::<PACKET_BYTES>().0)
        .enumerate()
    {
        if !stage.push(u32::try_from(index * PACKET_BYTES)?, base, data) {
            return Err("protected or invalid write".into());
        }
    }

    let mut output = io::stdout().lock();

    for (index, packet) in original.as_chunks::<PACKET_BYTES>().0.iter().enumerate() {
        output.write_all(
            stage
                .read(index / packets, index % packets)
                .unwrap_or(packet),
        )?;
    }

    Ok(())
}
