# SPDX-License-Identifier: MIT
"""Read-only virtual file segments over the single indexed PNG bank."""
from pathlib import Path
import struct

# Apply to the short entry of every generated platform asset, even when
# a long name precedes it. Long-name records must retain 0x0f.
READ_ONLY = 0x01
HIDDEN = 0x02
SYSTEM = 0x04
ASSET_ATTRIBUTES = READ_ONLY | HIDDEN | SYSTEM

SIZES = (16, 32, 48, 64)
APPLE = {16: b"icp4", 32: b"icp5", 64: b"icp6"}
FRAMES = Path(__file__).parent / "icons" / "indexed"


def views():
    frames = {size: (FRAMES / f"{size}.png").read_bytes() for size in SIZES}
    directory = bytearray(struct.pack("<HHH", 0, 1, len(frames)))
    offset = 6 + 16 * len(frames)
    for size, data in frames.items():
        directory.extend(struct.pack("<BBBBHHII", size, size, 0, 0, 1, 32, len(data), offset))
        offset += len(data)
    chunks = []
    for size, kind in APPLE.items():
        chunks.extend((struct.pack(">4sI", kind, len(frames[size]) + 8), frames[size]))
    header = struct.pack(">4sI", b"icns", 8 + sum(map(len, chunks)))
    return {"MWCTRL05.ICO": (bytes(directory), *frames.values()),
            ".VolumeIcon.icns": (header, *chunks), "MWCTRL05.PNG": (frames[48],)}


def read(parts, offset, count):
    if offset < 0 or count < 0:
        raise ValueError("invalid range")
    result = bytearray()
    for part in parts:
        if offset < len(part):
            result.extend(part[offset:offset + count - len(result)])
        offset = max(0, offset - len(part))
        if len(result) == count:
            break
    return bytes(result)
