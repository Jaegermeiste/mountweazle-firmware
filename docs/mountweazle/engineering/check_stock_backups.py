# SPDX-License-Identifier: MIT
"""Offline only. Compare two private CCT7 main-flash reads with pinned stock 1.6."""
import argparse
import hashlib
from pathlib import Path
import sys

from check_flash_envelope import APP, BASE, FLASH_END, RECOVERY, inspect

MAIN_BYTES = FLASH_END - BASE


def read_dump(path):
    if not path.is_file() or path.stat().st_size != MAIN_BYTES:
        raise ValueError("Expected a full CCT7 main-flash file")
    with path.open("rb") as stream:
        data = stream.read(MAIN_BYTES + 1)
    if len(data) != MAIN_BYTES:
        raise ValueError("Incomplete read")
    return data


def check_pair(first, second, payloads, *, pristine=False):
    if first.samefile(second):
        raise ValueError("Same file")
    image = read_dump(first)
    if image != read_dump(second):
        raise ValueError("Full reads differ")
    # Combined HEX and UPD share raw code. Transport footers and unused
    # bytes can differ between factory programming and an in-place update.
    for kind, start, end in ((b"BL", BASE, APP), (b"GW", APP, FLASH_END)):
        code = payloads["release", kind]
        offset = start - BASE
        if not 0 < len(code) <= end - start or image[offset:offset + len(code)] != code:
            raise ValueError("Stock code differs")
        # Only the explicit stock baseline requires erased gaps. An ordinary
        # application update can legitimately leave earlier records behind.
        if pristine and image[offset + len(code):end - BASE].strip(b"\xff"):
            raise ValueError("Unexpected bytes outside pinned stock payloads")
    return hashlib.sha256(image).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("recovery", "first", "second"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--pristine", action="store_true",
                        help="also require erased padding, guard and storage outside both stock payloads")
    args = parser.parse_args()
    try:
        if not args.recovery.is_file():
            raise ValueError("Missing recovery archive")
        payloads = inspect(args.recovery, RECOVERY)
        digest = check_pair(args.first, args.second, payloads, pristine=args.pristine)
    except (OSError, ValueError, KeyError):
        print("STOP. Review archive, full reads and stock code privately.", file=sys.stderr)
        return 1
    result = "Pristine stock image" if args.pristine else "Matching reads and stock code"
    print(result + ". Private full-read SHA-256", digest)
    return 0


if __name__ == "__main__":
    sys.exit(main())
