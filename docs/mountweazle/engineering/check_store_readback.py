# SPDX-License-Identifier: MIT
"""Verify one committed page or an unchanged private M1 transaction in saved CCT7 images, offline."""
import argparse
import hashlib
from pathlib import Path
import sys

from check_flash_envelope import BASE, PAGE, PERSIST
from check_stock_backups import MAIN_BYTES, read_dump
from store_plan import OPERATIONS, prepare

STORE = PERSIST - BASE


def verify(before, after, operation, index, generation, payload, *, boot_id=None):
    """Require an independent plan and exact payload, never inferred from after."""
    if len(before) != MAIN_BYTES or len(after) != MAIN_BYTES:
        raise ValueError("full images required")
    target, expected = prepare(before[STORE:], operation, generation, payload, boot_id=boot_id)
    if type(index) is not int or index != target:
        raise ValueError("plan disagrees with prior history")
    start = STORE + index * PAGE
    end = start + PAGE
    if before[:start] != after[:start] or before[end:] != after[end:]:
        raise ValueError("change outside planned page")
    if after[start:end] != expected or before[start:end] == expected:
        raise ValueError("missing or incorrect committed page")
    return BASE + start


def check_files(before, after, payload, operation, index, generation, boot_id=None, previous=None):
    plan = (index, generation, payload)
    paths = [*before, *after]
    if previous is not None:
        if len(previous) != 2:
            raise ValueError("expected the last accepted pair")
        paths.extend(previous)
    if operation == "unchanged":
        if boot_id is not None or any(value is not None for value in plan):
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
    # A locally valid page transition can still start from the wrong
    # device state. Compare the complete prefix and store across sessions.
    if previous is not None and any(read_dump(path) != initial for path in previous):
        raise ValueError("baseline differs from last accepted pair")
    if operation == "unchanged":
        if initial != final:
            raise ValueError("expected unchanged images")
        address = None
    else:
        with payload.open("rb") as stream:
            data = stream.read(PAGE)
        address = verify(initial, final, operation, index, generation, data, boot_id=boot_id)
    return address, hashlib.sha256(initial).hexdigest(), hashlib.sha256(final).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=(*OPERATIONS, "unchanged"))
    parser.add_argument("--index", type=int, help="planned store-relative page")
    parser.add_argument("--generation", type=int, help="planned new generation")
    parser.add_argument("--payload", type=Path, help="independent expected payload")
    parser.add_argument("--boot-id", type=int, help="required for batches, default 2 for single events, omit for crash or settings")
    parser.add_argument("--previous", type=Path, nargs=2,
                        help="require both prior accepted images to match the two fresh before reads")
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
