# SPDX-License-Identifier: MIT
"""Create new ordinary files for diagnostic letter-policy experiments, no mount."""
import argparse
import os
import zlib
from pathlib import Path
import hashlib
import struct
import subprocess
from uuid import uuid4

ROOT = Path(__file__).resolve().parents[3]
SECTORS = 8192
START = 2048


def create(directory, auto_letter, scenario="valid", *, index_markers=False):
    if not __debug__:
        raise RuntimeError("image checks require enabled assertions")
    directory.mkdir(mode=0o700, parents=False, exist_ok=False)
    disk_id, part_id = uuid4(), uuid4()
    raw = subprocess.check_output(
        ["cargo", "run", "--frozen", "--release", "--quiet", "--example",
         "diagnostic_partition", "--", disk_id.bytes_le.hex(), part_id.bytes_le.hex(),
         "auto" if auto_letter else "letterless", scenario], cwd=ROOT / "mountweazle/crates/core")
    assert len(raw) == SECTORS * 512
    if index_markers:
        from index_markers import add_markers
        if scenario != "valid":
            raise ValueError("use a clean generated diagnostic image for indexing tests")
        raw = bytearray(raw)
        root = (START + 2) * 512
        add_markers(memoryview(raw)[root:root + 512])
    disk = directory / "diagnostic.raw"
    with disk.open("xb") as out:
        out.write(raw)
    parts = []
    for lba, alternate in ((1, SECTORS-1), (SECTORS-1, 1)):
        header = bytearray(raw[lba*512:lba*512+92])
        crc, = struct.unpack_from("<I", header, 16)
        struct.pack_into("<I", header, 16, 0)
        assert header[:8] == b"EFI PART" and zlib.crc32(header) == crc
        assert struct.unpack_from("<QQ", header, 24) == (lba, alternate)
        assert header[56:72] == disk_id.bytes_le
        start, count, width, crc = struct.unpack_from("<QIII", header, 72)
        table = raw[start*512:start*512+count*width]
        assert (count, width) == (128, 128) and zlib.crc32(table) == crc
        parts.append(table)
    assert parts[0] == parts[1] and parts[0][16:32] == part_id.bytes_le
    first, last, flags = struct.unpack_from("<QQQ", parts[0], 32)
    part_size = struct.unpack_from("<H", raw, START*512+19)[0]
    assert first == START and last+1-first == part_size
    assert flags == (0 if auto_letter else 1 << 63)
    if os.name != "nt":
        result = subprocess.check_output(["sgdisk", "--verify", disk], text=True)
        if "No problems found" not in result:
            raise ValueError(result)
        subprocess.run(["blkid", "-p", "-O", str(START*512), "-S", str(part_size*512),
                        disk], check=True)
    # Fixed VHD v1.0 footer, big endian (Virtual Hard Disk Image Format).
    # 8192 sectors is in the 4-head, 17-sectors/track CHS geometry range.
    footer = bytearray(512)
    uid = disk_id
    struct.pack_into(">8sIIQI4sI4sQQHBBII16s", footer, 0, b"conectix", 2,
                     0x10000, 0xffffffffffffffff, 0, b"mwte", 0x10000, b"Wi2k",
                     len(raw), len(raw), SECTORS//(4*17), 4, 17, 2, 0, uid.bytes)
    struct.pack_into(">I", footer, 64, (~sum(footer)) & 0xffffffff)
    vhd = directory / "diagnostic.vhd"
    with vhd.open("xb") as out:
        out.write(raw)
        out.write(footer)
    for path in (disk, vhd):
        print(hashlib.sha256(path.read_bytes()).hexdigest(), path)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("new_directory", type=Path)
    parser.add_argument("--auto-letter", action="store_true",
                        help="omit GPT bit 63 for a separate opt-in trial")
    parser.add_argument("--scenario", choices=("valid", "rejected", "broken-chain", "lost-seal"), default="valid")
    parser.add_argument("--index-markers", action="store_true",
                        help="add hidden Linux and experimental Spotlight marker files")
    args = parser.parse_args()
    create(args.new_directory, args.auto_letter, args.scenario, index_markers=args.index_markers)
