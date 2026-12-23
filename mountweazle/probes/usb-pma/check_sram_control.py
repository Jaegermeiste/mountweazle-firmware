# SPDX-License-Identifier: MIT
"""Offline identity check for the one padded M1 control. No device access."""
import argparse
import hashlib
from pathlib import Path
import struct

BASE = 0x20022000
MAILBOX = 0x20026000
STACK = 0x20028000
SPANS = 0x20030000
SPANS_END = 0x20031540
VECTORS = struct.Struct("<128I")
WORD_BYTES = 4
PADDING = 8192
IMAGE_BYTES = 14436
IMAGE_SHA256 = "c0d251dc476604a0096cc87b65eddcbab15df97ee68e58344100a22fe3b5fd42"
SPAN_SHA256 = "1b1921c290b09ee656a05b4aa231d752390caac9f2dff9dea3540e7d89bc34b6"


def check_window(image):
    """Check every Thumb vector against executable bytes after the gap."""
    start = BASE + VECTORS.size + PADDING
    end = BASE + len(image)
    if not start < end <= MAILBOX or len(image) % WORD_BYTES:
        raise ValueError("invalid image extent")
    stack, *handlers = VECTORS.unpack_from(image)
    if stack != STACK or any(not (pc & 1 and start <= pc < end) for pc in handlers):
        raise ValueError("invalid stack or handler")


def verify(image, spans):
    check_window(image)
    if len(image) != IMAGE_BYTES or hashlib.sha256(image).hexdigest() != IMAGE_SHA256:
        raise ValueError("unexpected control")
    if len(spans) != SPANS_END - SPANS or hashlib.sha256(spans).hexdigest() != SPAN_SHA256:
        raise ValueError("unexpected span table")


def read_bounded(path, size):
    with path.open("rb") as stream:
        return stream.read(size + 1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path)
    parser.add_argument("spans", type=Path)
    args = parser.parse_args()
    verify(read_bounded(args.image, IMAGE_BYTES), read_bounded(args.spans, SPANS_END - SPANS))
    print("Matched the private padded control and span table. Offline check only.")
