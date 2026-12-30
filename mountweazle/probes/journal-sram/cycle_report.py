# SPDX-License-Identifier: MIT
"""Validate a complete timing batch from a private capture, without device access."""
import argparse
import json
from pathlib import Path
import statistics
import struct
import zlib

LENGTHS = (64, 65, 66, 67, 128, 512, 2042, 2048)
SAMPLE = struct.Struct("<5I")
COUNT = 96
HEADER = struct.Struct("<2I")


def summary(header, data):
    """Return raw and bracket-adjusted cycles. Caller supplies capture provenance."""
    if len(header) != HEADER.size or HEADER.unpack(header) != (0x43524300, COUNT):
        raise ValueError("incomplete timing batch or device error")
    if len(data) != COUNT * SAMPLE.size:
        raise ValueError("missing or extra timing samples")
    pattern = bytes((i * 37 + 11) % 256 for i in range(2051))
    groups = {}
    capabilities = SAMPLE.unpack_from(data)[0]
    for index, (flags, overhead, software, peripheral, checksum) in enumerate(SAMPLE.iter_unpack(data)):
        length = LENGTHS[(index // 4) % len(LENGTHS)]
        offset = (index // 2) % 2
        if flags != capabilities or flags & (1 << 25):
            raise ValueError("invalid or changed DWT capabilities")
        if not 0 < overhead < min(software, peripheral):
            raise ValueError("counter did not advance beyond sampling overhead")
        if checksum != zlib.crc32(pattern[offset:offset + length]):
            raise ValueError("CRC mismatch")
        groups.setdefault((length, offset), []).append({
            "first": "hardware" if index & 1 else "software", "overhead": overhead,
            "software": software, "hardware": peripheral})
    return [{"bytes": length, "offset": offset, "raw": rows,
             "net_median_cycles": {key: statistics.median(r[key] - r["overhead"] for r in rows)
                                   for key in ("software", "hardware")}}
            for (length, offset), rows in groups.items()]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("header", type=Path, help="eight bytes at 0x20025900")
    parser.add_argument("samples", type=Path, help="1920 bytes at 0x20026000")
    args = parser.parse_args()
    print(json.dumps(summary(args.header.read_bytes(), args.samples.read_bytes()), indent=2))
