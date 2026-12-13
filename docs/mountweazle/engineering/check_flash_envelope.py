"""Offline AT32F403A stock UPD erase-envelope check. No device interfaces."""
import argparse
import hashlib
from pathlib import Path
import struct
from zipfile import ZipFile

import crcmod.predefined


BASE = 0x08000000
APP = BASE + 16384
PAGE = 2048
STOCK = "ca2222fc55d84a2d95855086273b48f825383d526f58eba5de2dce526648db2e"
RECOVERY = "14ec9cddb099f00bc9c906c38b5a535a294efcc62a692883eddeb3dc010110b8"


def erase_end(kind, length, limit):
    """Return exclusive end, rejecting a transfer outside the modeled boundary."""
    if length <= 8 or length % 4 or limit % PAGE:
        raise ValueError("Invalid transfer size or page boundary")
    if kind == b"BL":
        if length > APP - BASE:
            raise ValueError("Bootloader transfer exceeds reservation")
        end = APP  # Main firmware erases the entire bootloader reservation.
    elif kind == b"GW":
        end = APP + (length + PAGE - 1) // PAGE * PAGE
    else:
        raise ValueError("Unknown entry type")
    if end > limit:
        raise ValueError("Erase crosses boundary")
    return end


def inspect(path, expected):
    with path.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
            raise ValueError("Archive digest mismatch")
    with ZipFile(path) as archive:
        for name in archive.namelist():
            if not name.endswith(".upd"):
                continue
            data = archive.read(name)
            if data[:4] != b"GWUP" or crcmod.predefined.mkPredefinedCrcFun("crc-32-mpeg")(data):
                raise ValueError("Invalid UPD container")
            offset = 4
            while offset < len(data) - 4:
                length, model = struct.unpack_from("<HH", data, offset)
                offset += 4
                entry = data[offset:offset + length]
                offset += length
                if length < 8 or offset > len(data)-4 or crcmod.predefined.mkPredefinedCrcFun("crc-ccitt-false")(entry):
                    raise ValueError("Invalid entry")
                kind, major, minor, footer_model = struct.unpack("<2sBBH", entry[-8:-2])
                if model != footer_model:
                    raise ValueError("Model mismatch")
                if model == 4:
                    end = erase_end(kind, length, BASE + 256 * 1024)
                    print(name, kind.decode(), f"{major}.{minor}", length, hex(end))


def boundaries():
    # Independent page walk matching erase_old_firmware for every packable
    # nonempty longword-aligned application through the stock linker limit.
    for raw in range(4, 49153, 4):
        length = raw + 8
        pages = range(APP, APP + length, PAGE)
        assert erase_end(b"GW", length, BASE + 256*1024) == pages[-1] + PAGE
    for limit in (BASE+65536, BASE+65536+PAGE, BASE+256*1024):
        maximum = limit - APP
        assert erase_end(b"GW", maximum, limit) == limit
        for invalid in (maximum+4, maximum-1, 0):
            try:
                erase_end(b"GW", invalid, limit)
            except ValueError:
                continue
            raise AssertionError(invalid)
    assert erase_end(b"BL", 16384, APP) == APP
    try:
        erase_end(b"BL", 16392, APP)
    except ValueError:
        return
    raise AssertionError("Oversized bootloader transfer accepted")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stock", type=Path)
    parser.add_argument("recovery", type=Path)
    args = parser.parse_args()
    boundaries()
    inspect(args.stock, STOCK)
    inspect(args.recovery, RECOVERY)
