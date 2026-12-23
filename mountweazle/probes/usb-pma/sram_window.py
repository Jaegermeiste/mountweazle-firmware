# SPDX-License-Identifier: MIT
"""M1 96 KiB SRAM payload policy. Offline only. No probe access or CPU release."""
import argparse
from hashlib import sha256
from pathlib import Path

from check_sram_control import MAILBOX, SPAN_SHA256, SPANS, SPANS_END, STACK, VECTORS, WORD_BYTES, read_bounded

BASE = 0x2000E000
WINDOW = MAILBOX - BASE
CONTROL = "015d6df6c0a48cbd14ea44f6ae003ef7c550b92a8513c881ae1ca7d0c145b999"
INTEGRATED = "6b993d2433f5ed3c5a8f799e619ecfcaeb1308c6fcc3172655752e2998e2bc32"
CONTROL_CODE = 0x20024000
CONTROL_BYTES = 7476
INTEGRATED_END = 0x2002242C
GUARD_VALUE = 0x4D573031
CONTROL_GUARD = 0x20027000
INTEGRATED_GUARD = 0x200267FC
COUNTERS_BYTES = 28


def check_vectors(image, start, stop):
    if not BASE + VECTORS.size <= start < stop <= BASE + len(image) <= MAILBOX:
        raise ValueError("bad executable extent")
    stack, *handlers = VECTORS.unpack_from(image)
    if stack != STACK or any(not (pc & 1 and start <= pc < stop) for pc in handlers):
        raise ValueError("bad vector")


def payload(image, spans=None):
    """Construct the entire allowlist before any word can be transferred."""
    image = bytes(image)
    if not VECTORS.size < len(image) <= WINDOW or len(image) % WORD_BYTES:
        raise ValueError("invalid image size")
    regions = [(BASE, image), (MAILBOX, bytes(COUNTERS_BYTES))]
    digest = sha256(image).hexdigest()
    if digest == CONTROL:
        check_vectors(image, CONTROL_CODE + VECTORS.size, CONTROL_CODE + CONTROL_BYTES)
        spans = bytes(spans or b"")
        if len(spans) != SPANS_END - SPANS or sha256(spans).hexdigest() != SPAN_SHA256:
            raise ValueError("missing or incorrect control spans")
        regions.append((SPANS, spans))
        guard = CONTROL_GUARD
    elif digest == INTEGRATED and spans is None:
        check_vectors(image, BASE + VECTORS.size, INTEGRATED_END)
        guard = INTEGRATED_GUARD
    else:
        raise ValueError("unapproved image or extra span table")
    words = {base + i: int.from_bytes(data[i:i + WORD_BYTES], "little")
             for base, data in regions for i in range(0, len(data), WORD_BYTES)}
    words[guard] = GUARD_VALUE
    return words


def launch_pc(reset_vector, observed_pc=None):
    """Convert a validated Thumb reset vector and reject stale PC readback."""
    if not reset_vector & 1:
        raise ValueError("reset vector lacks Thumb bit")
    entry = reset_vector & ~1
    if observed_pc is not None and observed_pc != entry:
        raise ValueError("PC does not match the reset vector")
    return entry


def transfer(image, spans, write_word, read_word):
    """Run only against an isolated, halted adapter. Any error forbids launch."""
    plan = payload(image, spans)
    vector = plan[BASE + WORD_BYTES]
    for address, word in plan.items():
        write_word(address, word)
    for address, word in plan.items():
        if read_word(address) != word:
            raise ValueError(f"readback mismatch at {address:#x}")
    return launch_pc(vector)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path)
    parser.add_argument("spans", nargs="?", type=Path)
    args = parser.parse_args()
    table = read_bounded(args.spans, SPANS_END - SPANS) if args.spans else None
    memory = {}
    transfer(read_bounded(args.image, WINDOW), table, memory.__setitem__, memory.__getitem__)
    print(f"Verified {len(memory)} words in memory only")
