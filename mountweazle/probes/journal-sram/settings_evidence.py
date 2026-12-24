# SPDX-License-Identifier: MIT
"""Inspect a synthetic torn-settings evidence pair without displaying its contents."""
import argparse
import hashlib
import os
from pathlib import Path
import struct
import zlib

PAGE = 2048
HEADER = struct.Struct("<4sHH")
CRC = struct.Struct("<I")
LENGTH = HEADER.size + 2 * PAGE + CRC.size


def decode(data):
    """Validate framing and integrity only. This format is never a backup."""
    if len(data) != LENGTH or HEADER.unpack_from(data) != (b"MWTE", 1, PAGE):
        raise ValueError("invalid evidence size, type, version or page size")
    if CRC.unpack_from(data, LENGTH - CRC.size)[0] != zlib.crc32(data[:-CRC.size]):
        raise ValueError("evidence checksum mismatch")
    start = HEADER.size
    slots = data[start:start + PAGE], data[start + PAGE:-CRC.size]
    for page in slots:
        if page == b"\xff" * PAGE or page[-2:] != b"\xff\xff":
            raise ValueError("expected two unfinished settings pages")
    return slots


def preserve(build, data):
    """Opt-in persistence of verified emulator output. Never overwrite evidence."""
    decode(data)
    if directory := os.environ.get("MW_EVIDENCE_DIR"):
        path = Path(directory) / f"{build}-interrupted.mwte"
        with path.open("xb") as stream:
            stream.write(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file", type=Path)
    args = parser.parse_args()
    try:
        with args.file.open("rb") as stream:
            slots = decode(stream.read(LENGTH + 1))
    except (OSError, ValueError) as error:
        parser.error(str(error))
    for index, page in enumerate(slots):
        print(f"slot {index}  {len(page)} bytes  SHA-256 {hashlib.sha256(page).hexdigest()}")


if __name__ == "__main__":
    main()
