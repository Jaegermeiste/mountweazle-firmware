// SPDX-License-Identifier: MIT
use mountweazle_core::diagnostic_fat::Sector;

pub fn fat12(fat: &mut Sector, cluster: usize, next_cluster: u16) {
    let at = cluster * 3 / 2;

    if cluster.is_multiple_of(2) {
        fat[at]     = next_cluster as u8;
        fat[at + 1] = (fat[at + 1] & 0xf0) | ((next_cluster >> 8) as u8);
    } else {
        fat[at]     = (fat[at] & 0xf) | ((next_cluster << 4) as u8);
        fat[at + 1] = (next_cluster >> 4) as u8;
    }
}

pub fn file(directory: &mut [u8], name: &[u8; 11], first_cluster: u16, file_bytes: u32) {
    directory[..32].fill(0);
    directory[..11].copy_from_slice(name);
    directory[11] = 0x20;
    directory[26..28].copy_from_slice(&first_cluster.to_le_bytes());
    directory[28..32].copy_from_slice(&file_bytes.to_le_bytes());
}
