# SPDX-License-Identifier: MIT
"""Synthetic fixed-VHD variants for offline and disposable Windows trials."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import uuid

import image

SECTOR = 512
BASE = image.START * SECTOR
ENTRY = 32
DIRECTORY = "System Volume Information"
CHILDREN = ("IndexerVolumeGuid", "WPSettings.dat")
CASES = ("scratch", "directory", "empty", "synthetic", "readonly")
FIRST_FREE = 10
LAST = 14


def sector(raw, index):
    start = BASE + index * SECTOR
    return memoryview(raw)[start:start + SECTOR]


def link(raw, cluster, value=None):
    fat = sector(raw, 1)
    offset = 3 * cluster // 2
    shift = 4 * (cluster % 2)
    pair, = struct.unpack_from("<H", fat, offset)
    if value is not None:
        struct.pack_into("<H", fat, offset, (pair & ~(0xfff << shift)) | value << shift)
    return (pair >> shift) & 0xfff


def entry(directory, slot, alias, attributes, cluster, size=0, long_name=None):
    if len(alias) != 11:
        raise ValueError("invalid short name")
    offset = slot * ENTRY
    struct.pack_into("<11sB14xHI", directory, offset, alias, attributes, cluster, size)
    if long_name is None:
        return
    checksum = 0
    for byte in alias:
        checksum = (((checksum >> 1) | (checksum << 7)) + byte) & 255
    name = (long_name + "\0").encode("utf-16le")
    slots = (len(name) + 25) // 26
    if slots > min(slot, 20):
        raise ValueError("insufficient directory slots for long name")
    name = name.ljust(slots * 26, b"\xff")
    for index in range(slots):
        ordinal = index + 1
        if ordinal == slots:
            ordinal |= 0x40
        chunk = name[index * 26:(index + 1) * 26]
        struct.pack_into("<B10sBBB12sH4s", directory, offset - (index + 1) * ENTRY,
                         ordinal, chunk[:10], 15, 0, checksum, chunk[10:22], 0, chunk[22:])


def seed(raw, case):
    if case not in CASES:
        raise ValueError("unknown case")
    if len(raw) != image.SECTORS * SECTOR + SECTOR or raw[-SECTOR:][:8] != b"conectix":
        raise ValueError("expected synthetic fixed VHD")
    root = sector(raw, 2)
    if any(root[7 * ENTRY:]) or any(link(raw, c) for c in range(FIRST_FREE, LAST + 1)):
        raise ValueError("unexpected fixture layout")
    if case == "scratch":
        return
    # This is the observed directory layout, never a captured machine ID.
    entry(root, 9, b"SYSTEM~1   ", 0x16, FIRST_FREE, long_name=DIRECTORY)
    link(raw, FIRST_FREE, 0xfff)
    directory = sector(raw, FIRST_FREE + 1)
    entry(directory, 0, b".          ", 16, FIRST_FREE)
    entry(directory, 1, b"..         ", 16, 0)
    if case == "directory":
        return
    guid = ("{" + str(uuid.uuid4()).upper() + "}").encode("utf-16le")
    # Experimental shape only. No verified schema for the two opaque words.
    settings = struct.pack("<I", 12) + uuid.uuid4().bytes[:8]
    for index, (alias, content) in enumerate(((b"INDEXE~1   ", guid), (b"WPSETT~1DAT", settings))):
        cluster = 0 if case == "empty" else FIRST_FREE + 1 + index
        if cluster:
            link(raw, cluster, 0xfff)
            sector(raw, cluster + 1)[:len(content)] = content
        entry(directory, 4 + 3 * index, alias, 0x21 if case == "readonly" else 0x20,
              cluster, len(content) if cluster else 0, CHILDREN[index])


def digest(data):
    return hashlib.sha256(data).hexdigest()


def create(folder):
    folder.mkdir(exist_ok=False)
    rows = []
    for case in CASES:
        target = folder / case
        image.create(target, True)
        vhd = target / "diagnostic.vhd"
        raw = bytearray(vhd.read_bytes())
        seed(raw, case)
        # Only the newly generated disposable file is a mount candidate.
        with (target / "before.vhd").open("xb") as stream:
            stream.write(raw)
        with (target / "trial.vhd").open("xb") as stream:
            stream.write(raw)
        rows.append(dict(case=case, sha=digest(raw), disk=str(uuid.UUID(bytes_le=bytes(raw[568:584]))),
                         part=str(uuid.UUID(bytes_le=bytes(raw[1040:1056])))))
    (folder / "cases.json").write_text(json.dumps(rows, indent=2), encoding="ascii")


def checked_files(original, raw):
    # Check all original data sectors, including reports and staged commands.
    # Only the profile digit and FAT timestamps may differ in these files.
    for index in (0, *range(3, 11), *range(17, 26)):
        expected = bytes(sector(original, index))
        if index == 9:
            expected = expected.replace(b"head_settle_ms=4", b"head_settle_ms=5")
        if sector(raw, index) != expected:
            raise ValueError(f"unexpected data in sector {index}")
    for index, slots in ((2, 7), (16, 16)):
        for offset in range(0, slots * ENTRY, ENTRY):
            for field in (slice(0, 12), slice(20, 22), slice(26, 32)):
                if sector(raw, index)[offset:][field] != sector(original, index)[offset:][field]:
                    raise ValueError("unexpected name, attributes, extent or length")
    if any(link(raw, cluster) != link(original, cluster)
           for cluster in (*range(10), *range(15, 25))):
        raise ValueError("unexpected original cluster link")


def changed(first, second):
    return [index for index in range(26) if sector(first, index) != sector(second, index)]


def analyze(folder, replay):
    rows = json.loads((folder / "cases.json").read_text(encoding="ascii"))
    if tuple(row["case"] for row in rows) != CASES:
        raise ValueError("unexpected case manifest")
    for row in rows:
        case = row["case"]
        target = folder / case
        original = (target / "diagnostic.raw").read_bytes()
        before, first, second = [(target / name).read_bytes()
                                 for name in ("before.vhd", "after-1.vhd", "after-2.vhd")]
        if digest(before) != row["sha"]:
            raise ValueError("changed seed")
        if len(original) != image.SECTORS * SECTOR or len(before) != len(original) + SECTOR:
            raise ValueError("wrong seed length")
        outcomes = []
        free = []
        for raw in (first, second):
            if (len(raw) != len(before) or raw[568:584] != uuid.UUID(row["disk"]).bytes_le
                    or raw[1040:1056] != uuid.UUID(row["part"]).bytes_le):
                raise ValueError("wrong image")
            checked_files(original, raw)
            free.append(sum(link(raw, c) == 0 for c in range(FIRST_FREE, LAST + 1)))
            stage = b"".join(sector(raw, i) for i in (1, 2, *range(8, 16)))
            result = subprocess.run([replay, raw[568:584].hex(), raw[1040:1056].hex(),
                                     "auto", "editor"], input=stage, capture_output=True)
            if result.returncode == 0:
                if len(result.stdout) != len(original):
                    raise ValueError("wrong replay length")
                checked_files(original, result.stdout)
                outcomes.append("restored")
            elif (result.returncode == 1 and not result.stdout and
                  b"invalid editor directory" in result.stderr):
                outcomes.append("refused")
            else:
                raise RuntimeError("unexpected editor replay result")
        print(json.dumps(dict(case=case, initial_delta=changed(before, first),
                              remount_delta=changed(first, second), replay=outcomes,
                              free_clusters=free,
                              recycle=b"$RECYCLEBIN" in bytes(sector(second, 2)),
                              payloads_unchanged=all(sector(before, i) == sector(raw, i)
                                                     for raw in (first, second) for i in (12, 13)))))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--report", action="store_true", help="inspect detached copies and replay")
    args = parser.parse_args()
    if args.report:
        build = subprocess.check_output(
            ["cargo", "build", "--release", "--frozen", "--message-format=json",
             "--example", "diagnostic_partition"], cwd=image.ROOT / "mountweazle/crates/core")
        artifacts = map(json.loads, build.splitlines())
        executable, = (item["executable"] for item in artifacts if item.get("executable")
                       and item["target"]["name"] == "diagnostic_partition")
        analyze(args.directory, executable)
    else:
        create(args.directory)
