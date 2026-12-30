"""Offline AT32F403A stock UPD erase-envelope check. No device interfaces."""
import argparse
import hashlib
import io
from pathlib import Path
import struct
from zipfile import ZipFile
import zlib


BASE = 0x08000000
APP = BASE + 16384
PAGE = 2048
RAW_APP_LIMIT = 48 * 1024
# The stock linker and packer remain independently constrained.
STOCK_ERASE_LIMIT = APP + RAW_APP_LIMIT + PAGE
APP_SLOT = 128 * 1024
GUARD = APP + APP_SLOT
PERSIST = GUARD + PAGE
FLASH_END = BASE + 256 * 1024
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


def packaged_erase_end(kind, length):
    """Preflight one validated stock entry including its eight-byte footer."""
    if kind == b"GW" and length > RAW_APP_LIMIT + 8:
        raise ValueError("Application exceeds stock package ceiling")
    return erase_end(kind, length, STOCK_ERASE_LIMIT)


def check_full_images(archive, payloads, recovery):
    # Raw bank readers share geometry only. Archive validation still
    # requires both pinned parsers and fails if either is unavailable.
    from intelhex import IntelHex

    for name in archive.namelist():
        if not name.endswith(".hex"):
            continue
        if recovery and not name.endswith("/greaseweazle-firmware-at32f4-1.6.hex"):
            continue
        parts = name.split("/")
        group = "release" if recovery else parts[1]
        roles = [b"BL"] if "bootloader" in parts else [b"BL", b"GW"]
        expected = [(BASE if role == b"BL" else APP, payloads[group, role]) for role in roles]
        image = IntelHex(io.StringIO(archive.read(name).decode("ascii")))
        if image.segments() != [(start, start + len(raw)) for start, raw in expected]:
            raise ValueError(f"HEX address mismatch: {name}")
        for start, raw in expected:
            if image.tobinstr(start, start + len(raw) - 1) != raw:
                raise ValueError(f"HEX payload mismatch: {name}")
        print(name, [(hex(start), hex(start + len(raw))) for start, raw in expected])
        if recovery:
            continue
        dfu = archive.read(name[:-4] + ".dfu")
        prefix = struct.unpack_from("<5sBIB", dfu)
        target, alt, _, _, size, count = struct.unpack_from("<6sBI255s2I", dfu, 11)
        if prefix != (b"DfuSe", 1, len(dfu)-16, 1) or (target, alt, count) != (b"Target", 0, len(expected)):
            raise ValueError("Unexpected DFU configuration")
        elements = b"".join(struct.pack("<II", start, len(raw)) + raw for start, raw in expected)
        suffix = struct.pack("<4H3sB", 0, 0xdf11, 0x2e3c, 0x011a, b"UFD", 16)
        if size != len(elements) or dfu[285:-16] != elements or dfu[-16:-4] != suffix:
            raise ValueError("DFU payload or suffix mismatch")
        if struct.unpack("<I", dfu[-4:])[0] != (~zlib.crc32(dfu[:-4]) & 0xffffffff):
            raise ValueError("DFU checksum mismatch")


def inspect(path, expected):
    import crcmod.predefined

    with path.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
            raise ValueError("Archive digest mismatch")
    with ZipFile(path) as archive:
        payloads = {}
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
                    group = "release" if expected == RECOVERY else name.split("/")[1]
                    payloads[group, kind] = entry[:-8]
                    end = packaged_erase_end(kind, length)
                    print(name, kind.decode(), f"{major}.{minor}", length, hex(end))

        check_full_images(archive, payloads, expected == RECOVERY)
        return payloads


def boundaries():
    if not __debug__:
        raise RuntimeError("erase boundary checks require enabled assertions")
    # Independent page walk matching erase_old_firmware for every packable
    # nonempty longword-aligned application through the stock linker limit.
    for raw in range(4, RAW_APP_LIMIT + 1, 4):
        length = raw + 8
        pages = range(APP, APP + length, PAGE)
        assert packaged_erase_end(b"GW", length) == pages[-1] + PAGE <= STOCK_ERASE_LIMIT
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
