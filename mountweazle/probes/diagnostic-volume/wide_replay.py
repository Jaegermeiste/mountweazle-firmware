# SPDX-License-Identifier: MIT
"""Strict replay of the disposable long-name trial. Never import general FAT volumes."""
import argparse
import json
from pathlib import Path
import struct
import subprocess

from metadata import CHILDREN, DIRECTORY, ENTRY, checked_files
from sparse_replay import Overlay, quotas
from sparse_volume import BASE, POOL, SECTOR, TILES, WIDE_CASES, WRITABLE, digest, link, sector

TEMP = "MountWeazle diagnostic editor temporary replacement file for testing a second directory sector.tmp"
DATA_OFFSET = 2  # One FAT and two root sectors after the boot sector. Cluster 2 starts at 4.
PROFILE = 8
PROFILE_SLOT = 6
TEMP_SLOT = 20
INDEX_DIR = 10
WORKSPACE = (1, 2, *range(8, 16))


def record(directory, slot, alias, attributes, cluster, length, name=None):
    offset = slot * ENTRY
    actual = directory[offset:offset + ENTRY]
    if (actual[:12] != alias + bytes([attributes]) or actual[20:22] != bytes(2)
            or struct.unpack_from("<HI", actual, 26) != (cluster, length)):
        raise ValueError(f"unexpected directory entry {slot}")
    if not name:
        return
    checksum = 0
    for byte in alias:
        checksum = (((checksum >> 1) | (checksum << 7)) + byte) & 255
    encoded = (name + "\0").encode("utf-16le")
    count = (len(encoded) + 25) // 26
    for index in range(count):
        offset -= ENTRY
        part = encoded[index*26:index*26 + 26].ljust(26, b"\xff")
        ordinal = index + 1 + (64 if index + 1 == count else 0)
        expected = struct.pack("<B10sBBB12sH4s", ordinal, part[:10], 15, 0, checksum,
                               part[10:22], 0, part[22:])
        if directory[offset:offset + ENTRY] != expected:
            raise ValueError("unexpected long name")


def allocation(raw, first, count):
    """Follow one exact-length FAT12 chain, bounded by the staging quota."""
    if not 1 <= count <= POOL:
        raise ValueError("invalid chain length")
    chain = []
    cluster = first
    for _ in range(count):
        # Check ownership before indexing the FAT, even for a corrupt link.
        quotas([], [cluster + 1], [])
        if cluster in chain:
            raise ValueError("cycle")
        chain.append(cluster)
        cluster = link(raw, cluster)
    if cluster != 0xfff:
        raise ValueError("unexpected chain end")
    return chain


FIRST_SCRATCH_SLOT = 12  # Immediately after the last metadata entry.
DELETED = b"\xe5"
ARCHIVE = 0x20
TEST_ALIASES = (b"TESTFILLTMP", b"TESTSAVETMP", b"OVERLAP TMP")


def replay_low_space(before, after, original):
    """Reproduce the recorded Windows low-space and CDC overlap trial only."""
    # The harness wrote up to 18 sectors of TESTFILL, then tried a
    # 513-byte save at two, one and zero free sectors. Two creates failed.
    history = []
    for free in (2, 1, 0):
        history.append((b"TESTFILLTMP", 25, (18 - free) * SECTOR))
        saved = (13, SECTOR + 1) if free == 2 else (0, 0)
        history.append((b"TESTSAVETMP", *saved))
    # Regenerate the exact host patterns independently from the capture.
    sizes = (1, 2, 31, 63, 64, 65, 127, 128, 129, 511, 512, 513, 1024)
    overlap = bytes((size + 37 * offset) & 255 for size in sizes for offset in range(size))
    history.append((b"OVERLAP TMP", 13, len(overlap)))
    filler = bytes((offset + 13) & 255 for offset in range(SECTOR))
    # Eight sectors were reused for the live editor file. All ten
    # remaining free sectors must be independently accounted for.
    residuals = {13: overlap[:SECTOR], 14: overlap[SECTOR:2 * SECTOR]}
    residuals.update(dict.fromkeys(range(33, 41), filler))
    return replay_deleted(before, after, original, history, residuals)


def replay_deleted(before, after, original, history, residuals):
    """Replay a detached fixture using independent test-run evidence only.

    history holds (short alias, first cluster, byte length) in deletion
    slot order. residuals maps free clusters to known final sector bytes.
    Neither may be inferred from the candidate. Never modify the capture.
    """
    slots = len(history)
    root_start = BASE + DATA_OFFSET * SECTOR
    root_bytes = 2 * SECTOR
    if (len(before) != len(after) or len(after) < root_start + root_bytes
            or not 0 < slots <= root_bytes // ENTRY - TEMP_SLOT - 1):
        raise ValueError("invalid deletion history")
    clean = bytearray(after)
    root = memoryview(clean)[root_start:root_start + root_bytes]
    for slot, (alias, cluster, length) in enumerate(history, FIRST_SCRATCH_SLOT):
        if alias not in TEST_ALIASES or not 0 <= length <= len(WRITABLE) * SECTOR:
            raise ValueError("invalid scratch record")
        if cluster:
            quotas([], [cluster + 1], [])
        elif length:
            raise ValueError("missing scratch cluster")
        record(root, slot, DELETED + alias[1:], ARCHIVE, cluster, length)
    # Remove only proven tombstones. The strict projection below still
    # checks the complete moved long name, alias, tail and allocation.
    start = FIRST_SCRATCH_SLOT * ENTRY
    root[start:] = bytes(root[start + slots * ENTRY:]) + bytes(slots * ENTRY)
    for cluster, expected in residuals.items():
        quotas([], [cluster + 1], [])
        if link(before, cluster) or link(after, cluster):
            raise ValueError("claimed residual")
        index = cluster + DATA_OFFSET
        if len(expected) != SECTOR or sector(after, index) != expected:
            raise ValueError("unknown residual")
        sector(clean, index)[:] = sector(before, index)
    return project(before, clean, original)


def project(before, after, original):
    """Check every mutable region before projecting the captured edit into the Rust bank."""
    if (len(before) != len(after) or before[:BASE] != after[:BASE]
            or before[BASE+SECTOR*43:] != after[BASE+SECTOR*43:]):
        raise ValueError("disk or static asset changed")
    overlay = Overlay(before, wide=True)
    for index in range(43):
        if sector(before, index) != sector(after, index):
            overlay.write(index, sector(after, index))
    root = overlay.read(2) + overlay.read(3)
    profile_cluster, = struct.unpack_from("<H", root, PROFILE_SLOT * ENTRY + 26)
    allocation(after, profile_cluster, 1)
    for offset in range(0, 9 * ENTRY, ENTRY):
        # A replacement save may move only the profile's low cluster word.
        tail = 28 if offset == PROFILE_SLOT * ENTRY else 26
        for start, end in ((0, 13), (20, 22), (tail, ENTRY)):
            field = slice(offset + start, offset + end)
            if root[field] != sector(before, 2)[field]:
                raise ValueError("changed project or asset entry")
    record(root, 11, b"SYSTEM~1   ", 0x16, INDEX_DIR, 0, DIRECTORY)
    first, = struct.unpack_from("<H", root, TEMP_SLOT * ENTRY + 26)
    record(root, TEMP_SLOT, b"MOUNTW~1TMP", 0x20, first, POOL * SECTOR, TEMP)
    if any(root[(TEMP_SLOT + 1) * ENTRY:]):
        raise ValueError("unknown root entry")
    directory = overlay.read(INDEX_DIR + DATA_OFFSET)
    record(directory, 0, b".          ", 16, INDEX_DIR, 0)
    record(directory, 1, b"..         ", 16, 0, 0)
    if any(directory[8 * ENTRY:]):
        raise ValueError("unknown metadata child")
    children = {b"INDEXE~1   ": (76, CHILDREN[0]), b"WPSETT~1DAT": (12, CHILDREN[1])}
    metadata = [INDEX_DIR]
    for slot in (4, 7):
        offset = slot * ENTRY
        alias = directory[offset:offset+11]
        if alias not in children:
            raise ValueError("unknown or duplicate child")
        length, name = children.pop(alias)
        cluster, = struct.unpack_from("<H", directory, offset + 26)
        record(directory, slot, alias, 32, cluster, length, name)
        metadata.append(cluster)
    scratch = allocation(after, first, POOL)
    # quotas() uses original partition coordinates, one sector before this layout.
    free = quotas(*[[cluster + 1 for cluster in group]
                    for group in ((7, profile_cluster, 9), scratch, metadata)])
    expected = bytearray(before)
    link(expected, PROFILE, 0)
    link(expected, profile_cluster, 0xfff)
    for cluster in metadata:
        link(expected, cluster, 0xfff)
    for cluster, following in zip(scratch, scratch[1:] + [0xfff], strict=True):
        link(expected, cluster, following)
        if overlay.read(cluster + DATA_OFFSET) != b"x" * SECTOR:
            raise ValueError("incomplete scratch")
    if overlay.read(1) != sector(expected, 1):
        raise ValueError("unexpected FAT")
    if set(overlay.pages) - {1, 2, 3, profile_cluster + DATA_OFFSET,
                            *(cluster + DATA_OFFSET for cluster in (*metadata, *scratch))}:
        raise ValueError("unowned data")
    profile = overlay.read(profile_cluster + DATA_OFFSET)
    if profile != b"head_settle_ms=5\n".ljust(SECTOR, b"\0"):
        raise ValueError("incomplete edit")
    for cluster in (7, PROFILE, 9):
        if sector(before, cluster + DATA_OFFSET) != sector(original, cluster + 1):
            raise ValueError("wrong base")
    bank = b"".join(profile if index == PROFILE + 1 else sector(original, index)
                    for index in WORKSPACE)
    return bank, len(overlay.pages), free


def replay(folder, executable):
    rows = json.loads((folder / "cases.json").read_text(encoding="ascii"))
    series = tuple(row["case"] for row in rows)
    if series not in (WIDE_CASES, tuple(TILES)):
        raise ValueError("unknown series")
    for row in rows:
        case = folder / row["case"]
        before = (case / "before.vhd").read_bytes()
        if digest(before) != row["sha"]:
            raise ValueError("wrong fixture")
        original = (case / "diagnostic.raw").read_bytes()
        after = (case / "trial.vhd").read_bytes()
        bank, dirty, free = project(before, after, original)
        result = subprocess.run([executable, before[568:584].hex(), before[1040:1056].hex(),
                                 "auto", "editor"], input=bank, capture_output=True, check=True)
        if b"candidate settle 5 ms, active unchanged" not in result.stderr:
            raise ValueError("unexpected candidate")
        checked_files(original, result.stdout)
        print(case.name, dirty, free, result.stderr.decode().strip())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("executable", type=Path)
    args = parser.parse_args()
    replay(args.directory, args.executable)
