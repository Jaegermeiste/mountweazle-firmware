# SPDX-License-Identifier: MIT
"""Account for differences in detached synthetic captures. Never activate settings."""
import argparse
import json
from pathlib import Path
import struct

from sparse_volume import BASE, CASES, POOL, SECTOR, WRITABLE, digest, link, sector

MUTABLE = (1, 2, *WRITABLE)  # FAT, root, data. Metadata remains untrusted.


class Overlay:
    def __init__(self, original, *, wide=False):
        self.mutable = (1, 2, 3, *(index + 1 for index in WRITABLE)) if wide else MUTABLE
        self.original = original
        self.pages = {}

    def write(self, index, payload):
        if index not in self.mutable or len(payload) != SECTOR:
            raise ValueError("outside writable sectors")
        if payload == sector(self.original, index):
            self.pages.pop(index, None)
        else:
            self.pages[index] = bytes(payload)

    def read(self, index):
        if index in self.pages:
            return self.pages[index]
        return bytes(sector(self.original, index))


def quotas(project, editor, metadata):
    # At freeze only. The production validator must independently prove each owner.
    claimed = set()
    for group in (project, editor, metadata):
        if len(group) > POOL:
            raise ValueError("quota exceeded")
        for index in group:
            if index in claimed or index not in WRITABLE:
                raise ValueError("invalid ownership")
            claimed.add(index)
    return len(WRITABLE) - len(claimed)


def measure(before, after):
    if len(before) != len(after) or before[:BASE] != after[:BASE] or before[-SECTOR:] != after[-SECTOR:]:
        raise ValueError("different disk or footer")
    overlay = Overlay(before)
    for index in range((len(after) - BASE) // SECTOR - 1):
        if sector(before, index) != sector(after, index):
            overlay.write(index, sector(after, index))
            if overlay.read(index) != sector(after, index):
                raise ValueError("replay mismatch")
    for index in WRITABLE[:3]:
        if index in overlay.pages or link(before, index - 1) != link(after, index - 1):
            raise ValueError("changed project data")
    root = bytes(sector(after, 2))
    slots = [offset for offset in range(0, SECTOR, 32) if root[offset:offset+11] == b"MWTEMP  TMP"]
    if len(slots) != 1:
        raise ValueError("missing or duplicate scratch")
    cluster, size = struct.unpack_from("<HI", root, slots[0] + 26)
    scratch = []
    if size != POOL * SECTOR:
        raise ValueError("scratch length")
    for _ in range(POOL):
        index = cluster + 1
        if index not in WRITABLE or overlay.read(index) != b"x" * SECTOR:
            raise ValueError("scratch data")
        scratch.append(index)
        cluster = link(after, cluster)
    if cluster < 0xff8:
        raise ValueError("scratch termination")
    other = [index for index in WRITABLE[3:] if index not in scratch and link(after, index - 1)]
    free = quotas(WRITABLE[:3], scratch, other)
    return len(overlay.pages), other, free


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    directory = parser.parse_args().directory
    rows = json.loads((directory / "cases.json").read_text(encoding="ascii"))
    for case, row in zip(CASES, rows, strict=True):
        before = (directory / case / "before.vhd").read_bytes()
        if row["case"] != case or digest(before) != row["sha"]:
            raise ValueError("unrecognized fixture")
        print(case, measure(before, (directory / case / "trial.vhd").read_bytes()))
