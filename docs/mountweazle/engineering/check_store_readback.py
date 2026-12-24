# SPDX-License-Identifier: MIT
"""Verify one committed page or an unchanged private M1 transaction in saved CCT7 images, offline."""
import argparse
import hashlib
from pathlib import Path
import struct
import sys
import zlib

from check_flash_envelope import BASE, PAGE, PERSIST
from check_stock_backups import MAIN_BYTES, read_dump

STORE = PERSIST - BASE
ERASED = b"\xff" * PAGE
HEADER = struct.Struct("<4sHHI")
TRAILER = struct.Struct("<IH")
BODY = PAGE - TRAILER.size
EVENT = struct.Struct("<HIIQ")
# Store-relative page numbers and fixed single-event fixtures in split_store.rs.
RINGS = {"critical": (8, 4, 3), "routine": (12, 41, 2)}
OPERATIONS = ("install", "recover-first", "replace", *RINGS)


def record(page, magic):
    """A torn page cannot supply a generation. Never guess a newer format."""
    checksum, marker = TRAILER.unpack_from(page, BODY)
    if marker or page[:4] != magic or zlib.crc32(page[:BODY]) != checksum:
        return None
    _, version, length, generation = HEADER.unpack_from(page)
    if version != 1:
        raise ValueError("unknown record version")
    if not generation or length > BODY - HEADER.size:
        return None
    return generation, page[HEADER.size:HEADER.size + length]


def successor(generation):
    if generation == 0xffffffff:
        raise ValueError("generation exhausted")
    return generation + 1


def ring_target(pages, first, count):
    # Reconstruct history backwards from the maximum, independently of the
    # firmware's forward scan. Ignore torn pages, including an erased oldest.
    ring = pages[first:first + count]
    history = {}
    for slot, page in enumerate(ring):
        item = record(page, b"MWEV")
        if item:
            generation, _ = item
            if generation in history:
                raise ValueError("duplicate journal generation")
            history[generation] = slot
    if not history:
        if ERASED not in ring:
            raise ValueError("no readable record or erased page")
        return first + ring.index(ERASED), 1
    newest = max(history)
    for generation, slot in history.items():
        distance = newest - generation
        if distance >= count or slot != (history[newest] - distance) % count:
            raise ValueError("ambiguous journal history")
    return first + (history[newest] + 1) % count, successor(newest)


def settings_target(slots, operation, expected):
    if operation == "install":
        if slots != [ERASED, ERASED]:
            raise ValueError("installation requires two erased slots")
        return 0, 1
    if operation == "recover-first":
        # Compare complete halfwords through the last programmed pair.
        source, spare = slots
        end = (len(source.rstrip(b"\xff")) + 1) & ~1
        if not end or end > PAGE - 2 or spare != ERASED or source[:end] != expected[:end]:
            raise ValueError("incompatible interrupted installation")
        return 1, 1
    left, right = (record(page, b"MWCF") for page in slots)
    if left and right and left[0] == right[0] and left[1] != right[1]:
        raise ValueError("conflicting settings")
    if left and (not right or left[0] >= right[0]):
        return 1, successor(left[0])
    if right:
        return 0, successor(right[0])
    raise ValueError("no active settings")


def verify(before, after, operation, index, generation, payload):
    """Require an independent plan and exact payload, never inferred from after."""
    if len(before) != MAIN_BYTES or len(after) != MAIN_BYTES:
        raise ValueError("full images required")
    if operation not in OPERATIONS or not 1 <= generation <= 0xffffffff:
        raise ValueError("invalid operation or generation")
    if not 0 < len(payload) <= BODY - HEADER.size:
        raise ValueError("invalid payload size")
    pages = [before[pos:pos + PAGE] for pos in range(STORE, MAIN_BYTES, PAGE)]
    magic = b"MWEV" if operation in RINGS else b"MWCF"
    body = (HEADER.pack(magic, 1, len(payload), generation) + payload).ljust(BODY, b"\xff")
    expected = body + TRAILER.pack(zlib.crc32(body), 0)
    if operation in RINGS:
        first, count, kind = RINGS[operation]
        if payload != EVENT.pack(kind, 2, 1, 0):
            raise ValueError("wrong journal event")
        destination = ring_target(pages, first, count)
    else:
        destination = settings_target(pages[:2], operation, expected)
    if (index, generation) != destination:
        raise ValueError("plan disagrees with prior history")
    start = STORE + index * PAGE
    end = start + PAGE
    if before[:start] != after[:start] or before[end:] != after[end:]:
        raise ValueError("change outside planned page")
    if after[start:end] != expected or before[start:end] == expected:
        raise ValueError("missing or incorrect committed page")
    return BASE + start


def check_files(before, after, payload, operation, index, generation):
    plan = (index, generation, payload)
    paths = [*before, *after]
    if operation == "unchanged":
        if any(value is not None for value in plan):
            raise ValueError("unchanged comparison forbids a write plan")
    else:
        if None in plan:
            raise ValueError("provide index, generation and payload")
        paths.append(payload)
    if len(before) != 2 or len(after) != 2 or not all(path.is_file() for path in paths):
        raise ValueError("expected two pairs of reads and regular files")
    stats = [p.stat() for p in paths]
    if len({(s.st_dev, s.st_ino) for s in stats}) != len(paths):
        raise ValueError("use distinct files")
    initial, final = read_dump(before[0]), read_dump(after[0])
    if initial != read_dump(before[1]) or final != read_dump(after[1]):
        raise ValueError("duplicate reads disagree")
    if operation == "unchanged":
        if initial != final:
            raise ValueError("expected unchanged images")
        address = None
    else:
        with payload.open("rb") as stream:
            data = stream.read(PAGE)
        address = verify(initial, final, operation, index, generation, data)
    return address, hashlib.sha256(initial).hexdigest(), hashlib.sha256(final).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=(*OPERATIONS, "unchanged"))
    parser.add_argument("--index", type=int, help="planned store-relative page")
    parser.add_argument("--generation", type=int, help="planned new generation")
    parser.add_argument("--payload", type=Path, help="independent expected payload")
    for name in ("before", "after"):
        parser.add_argument("--" + name, type=Path, nargs=2, required=True)
    args = parser.parse_args()
    try:
        address, before, after = check_files(**vars(args))
    except OSError:
        print("STOP. Read failure. Review the private files locally.", file=sys.stderr)
        return 1
    except ValueError as error:
        print(f"STOP. {error}.", file=sys.stderr)
        return 1
    result = "Unchanged image" if address is None else f"Single-page comparison passed at {address:#010x}"
    print(f"{result}. Private SHA-256 before {before} after {after}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
