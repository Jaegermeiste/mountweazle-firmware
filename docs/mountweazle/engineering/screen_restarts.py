# SPDX-License-Identifier: MIT
"""Reject obvious defects in offline LICK capture files. Never qualifies a source."""
import argparse
from array import array
import hashlib
import json
from pathlib import Path
import sys

# Local capture interchange format and analysis bounds, not entropy thresholds.
INTERVALS = 1024
COUNTER_BYTES = 2
MODULUS = 1 << (8 * COUNTER_BYTES)
ROW_BYTES = (INTERVALS + 1) * COUNTER_BYTES
MAX_RESTARTS = 4096
SHORT_PERIOD_LIMIT = 32
PREFIX_INTERVALS = 32


def screen(raw):
    count, remainder = divmod(len(raw), ROW_BYTES)
    if remainder or not 2 <= count <= MAX_RESTARTS:
        raise ValueError("expected 2 to 4096 whole restart rows")
    flags = set()
    prefixes = set()
    rows = set()
    first = None
    changed = [False] * INTERVALS
    minimum, maximum = MODULUS, 0
    for start in range(0, len(raw), ROW_BYTES):
        row = array('H', raw[start:start+ROW_BYTES])
        if row.itemsize != COUNTER_BYTES:
            raise ValueError("requires 16-bit unsigned shorts")
        if sys.byteorder != 'little':
            row.byteswap()
        # The acquisition side must independently reject missed edges, timeout
        # and intervals spanning a full counter cycle. Modulo cannot detect them.
        intervals = tuple((b - a) % MODULUS for a, b in zip(row, row[1:]))
        minimum = min(minimum, min(intervals))
        maximum = max(maximum, max(intervals))
        if not min(intervals):
            flags.add("zero interval")
        if any(intervals[p:] == intervals[:-p] for p in range(1, SHORT_PERIOD_LIMIT + 1)):
            flags.add("short periodic sequence")
        if first is None:
            first = intervals
        for i, delta in enumerate(intervals):
            changed[i] |= delta != first[i]
        key = intervals[:PREFIX_INTERVALS]
        if key in prefixes:
            flags.add("repeated prefix")
        prefixes.add(key)
        # Compare deltas, ignoring different initial timer phases.
        fingerprint = hashlib.sha256(array('H', intervals).tobytes()).digest()
        if fingerprint in rows:
            flags.add("repeated restart")
        rows.add(fingerprint)
    return dict(sha256=hashlib.sha256(raw).hexdigest(), restarts=count,
                min_ticks=minimum, max_ticks=maximum,
                fixed_columns=changed.count(False), flags=sorted(flags),
                qualification="unassessed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    path = parser.parse_args().capture
    try:
        if not path.is_file():
            raise ValueError("regular capture file required")
        with path.open("rb") as handle:
            result = screen(handle.read(MAX_RESTARTS * ROW_BYTES + 1))
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(json.dumps(result, sort_keys=True))
    return int(bool(result["flags"]))


if __name__ == "__main__":
    sys.exit(main())
