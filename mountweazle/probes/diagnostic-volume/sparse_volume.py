# SPDX-License-Identifier: MIT
"""Generate disposable, opt-in sparse layout candidates. Never mount a disk here."""
import argparse
import json
from pathlib import Path
import struct
import subprocess
import uuid
import zlib

import image
from shared_icons import ASSET_ATTRIBUTES
from metadata import BASE, SECTOR, digest, entry, link, sector

ORIGINAL = 26
POOL = 8
WRITABLE = (*range(8, 16), *range(ORIGINAL, ORIGINAL + 2 * POOL))
FIRST_STATIC = ORIGINAL + 2 * POOL
ICON_INFO = b"[autorun]\r\nicon=AUTORUN.ICO\r\n"
CASES = ("plain", "icon", "declared", "large")


def icon(folder, large=False, *, sizes=None):
    if sizes is None:
        sizes = (16, 32, 48, 256) if large else (16, 32, 48)
    header = bytearray(struct.pack("<HHH", 0, 1, len(sizes)))
    pixels = bytearray()
    for size in sizes:
        png = (folder / f"{size}.png").read_bytes()
        if png[:8] != b"\x89PNG\r\n\x1a\n" or struct.unpack_from(">II", png, 16) != (size, size):
            raise ValueError("expected square PNG")
        offset = 6 + 16 * len(sizes) + len(pixels)
        header.extend(struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(png), offset))
        pixels.extend(png)
    return header + pixels


def expand(raw, assets, *, wide=False):
    boot = sector(raw, 0)
    if (struct.unpack_from("<H", boot, 19)[0] != ORIGINAL or
            any(sector(raw, 2)[7 * 32:]) or any(raw[BASE + ORIGINAL * SECTOR:BASE + 340 * SECTOR])):
        raise ValueError("unexpected base layout")
    if wide:
        # One more root sector. Keep cluster numbers and all internal links.
        if struct.unpack_from("<H", boot, 17)[0] != 16:
            raise ValueError("unexpected root")
        struct.pack_into("<H", boot, 17, 32)
        for index in reversed(range(3, ORIGINAL)):
            sector(raw, index + 1)[:] = sector(raw, index)
        sector(raw, 3)[:] = bytes(SECTOR)
    end = FIRST_STATIC + int(wide)
    for slot, (alias, data) in enumerate(assets, 7):
        count = (len(data) + SECTOR - 1) // SECTOR
        if not count or end + count > 340:
            raise ValueError("single FAT12 sector exceeded")
        entry(sector(raw, 2), slot, alias, ASSET_ATTRIBUTES, end - 1 - int(wide), len(data))
        for index in range(count):
            cluster = end + index - 1 - int(wide)
            link(raw, cluster, cluster + 1 if index + 1 < count else 0xfff)
            sector(raw, end + index)[:] = data[index * SECTOR:(index + 1) * SECTOR].ljust(SECTOR, b"\0")
        end += count
    struct.pack_into("<H", boot, 19, end)
    for lba in (1, image.SECTORS - 1):
        header = memoryview(raw)[lba * SECTOR:lba * SECTOR + 92]
        start = struct.unpack_from("<Q", header, 72)[0] * SECTOR
        table = memoryview(raw)[start:start + 16384]
        struct.pack_into("<Q", table, 40, image.START + end - 1)
        struct.pack_into("<I", header, 88, zlib.crc32(table))
        struct.pack_into("<I", header, 16, 0)
        struct.pack_into("<I", header, 16, zlib.crc32(header))
    return end


ICON_NAMES = {"opaque": b"MWBASE01", "transparent": b"MWLOGO01",
              "gear": b"MWGEAR01", "board": b"MWCTRL01"}
WIDE_CASES = tuple(ICON_NAMES)


TILES = {"small": (16, 32), "tile": (16, 32, 48),
         "full": (16, 32, 48, 64), "indexed": (16, 32, 48, 64)}


def create(folder, pngs, *, wide=False, tiles=False):
    folder.mkdir(exist_ok=False)
    rows = []
    series = TILES if tiles else WIDE_CASES if wide else CASES
    for case in series:
        target = folder / case
        image.create(target, True)
        raw = bytearray((target / "diagnostic.vhd").read_bytes())
        assets = []
        if wide:
            frames = pngs if case == "opaque" else Path(__file__).parent / "icons" / case
            if tiles:
                frames = frames.parent / ("indexed" if case == "indexed" else "board")
                name = f"MWCTRL{list(TILES).index(case)+2:02}".encode("ascii")
            else:
                name = ICON_NAMES[case]
            assets = [(name + b"ICO", icon(frames, sizes=TILES.get(case, (16, 32)))),
                      (b"AUTORUN INF", ICON_INFO.replace(b"AUTORUN.", name + b"."))]
        elif case != "plain":
            assets.append((b"AUTORUN ICO", icon(pngs, case == "large")))
        if case in ("declared", "large"):
            assets.append((b"AUTORUN INF", ICON_INFO))
        length = expand(raw, assets, wide=wide)
        disk = target / "expanded.raw"
        with disk.open("xb") as stream:
            stream.write(raw[:-SECTOR])
        if b"No problems found" not in subprocess.check_output(["sgdisk", "--verify", disk]):
            raise ValueError("GPT validation failed")
        for name in ("before.vhd", "trial.vhd"):
            with (target / name).open("xb") as stream:
                stream.write(raw)
        rows.append(dict(case=case, sha=digest(raw), sectors=length,
                         disk=str(uuid.UUID(bytes_le=bytes(raw[568:584]))),
                         part=str(uuid.UUID(bytes_le=bytes(raw[1040:1056])))))
    (folder / "cases.json").write_text(json.dumps(rows, indent=2), encoding="ascii")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("pngs", type=Path)
    parser.add_argument("--wide", action="store_true")
    parser.add_argument("--tiles", action="store_true")
    args = parser.parse_args()
    create(args.directory, args.pngs, wide=args.wide or args.tiles, tiles=args.tiles)
