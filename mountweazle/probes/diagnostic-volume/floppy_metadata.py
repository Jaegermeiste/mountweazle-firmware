# SPDX-License-Identifier: MIT
"""Private SRAM comparison only. Generate sparse patches for blank synthetic FAT12."""
import secrets
import struct
import uuid

from metadata import CHILDREN, DIRECTORY, SECTOR, entry

HIDDEN = 0x02
SYSTEM = 0x04
DIRECTORY_BIT = 0x10
ARCHIVE = 0x20
READ_ONLY = 0x01
# FAT sectors, root sectors, sectors per cluster and media byte.
LAYOUTS = ((9, 14, 1, 0xF0), (3, 7, 2, 0xF9))


def patches(drive, case):
    """Yield (LBA, byte offset, data) before the writable overlay is consulted."""
    if drive not in (0, 1) or case not in ("blank", "seeded", "protected", "locked"):
        raise ValueError("unexpected synthetic volume")
    yield 0, 39, secrets.token_bytes(4)
    if case in ("blank", "locked"):
        return
    fat_size, root_size, stride, media = LAYOUTS[drive]
    root = 1 + 2 * fat_size
    data = root + root_size
    # FAT12 entries 2, 3 and 4 each own a single cluster, terminated by FFF.
    for fat in (1, 1 + fat_size):
        yield fat, 0, bytes([media]) + b"\xff" * 6 + b"\x0f"
    directory = bytearray(SECTOR)
    entry(directory, 2, b"SYSTEM~1   ", DIRECTORY_BIT | HIDDEN | SYSTEM,
          2, long_name=DIRECTORY)
    yield root, 0, bytes(directory[:96])
    children = bytearray(SECTOR)
    entry(children, 0, b".          ", DIRECTORY_BIT, 2)
    entry(children, 1, b"..         ", DIRECTORY_BIT, 0)
    attributes = ARCHIVE | SYSTEM | HIDDEN
    if case == "protected":
        attributes |= READ_ONLY
    # Observed shape only. Never copy a real volume identifier or settings record.
    guid = ("{" + str(uuid.uuid4()).upper() + "}").encode("utf-16le")
    settings = struct.pack("<I", 12) + secrets.token_bytes(8)
    for index, (alias, value) in enumerate(((b"INDEXE~1   ", guid), (b"WPSETT~1DAT", settings))):
        entry(children, 4 + 3 * index, alias, attributes, 3 + index,
              len(value), CHILDREN[index])
        yield data + stride * (index + 1), 0, value
    yield data, 0, bytes(children[:256])
