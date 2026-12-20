#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Offline MountWeazle package and update rehearsal. No device discovery or live transport."""
import argparse
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import re
import struct
import sys

import crcmod.predefined
from greaseweazle import error, usb

KIB = 1024
BASE = 0x08000000
FLASH = 256 * KIB
APP = 16 * KIB
LIMIT = 128 * KIB
PAGE = 2 * KIB
STORE = APP + LIMIT + PAGE
SRAM = 0x20000000
SRAM_SIZE = 224 * KIB
MODEL = 4
SUBMODEL = 2
VERSION = (1, 8)
SHA = hashlib.sha256
CRC = crcmod.predefined.mkPredefinedCrcFun("crc-ccitt-false")
# Experimental offline-only, little endian. Length includes the normal GW footer.
HEADER = struct.Struct("<4sBB16sIIIII32s32s")
FOOTER = struct.Struct("<2sBBH")
TAIL = FOOTER.size + 2
MAX_PACKAGE = HEADER.size + LIMIT + TAIL
PART = b"AT32F403ACCT7"
COMMAND = struct.Struct("<BBI")


class Rejected(ValueError):
    """Stop. Never restart the simulated application on uncertain completion."""


def require(condition, message):
    if not condition:
        raise Rejected(message)


@dataclass(frozen=True)
class Target:
    model: int = MODEL
    submodel: int = SUBMODEL
    part: bytes = PART
    density: int = FLASH
    origin: int = BASE + APP
    page: int = PAGE
    store: int = BASE + STORE


def validate_image(raw):
    require(8 <= len(raw) <= LIMIT and len(raw) % 4 == 0, "invalid application length")
    sp, pc = struct.unpack_from("<II", raw)
    require(SRAM < sp <= SRAM + SRAM_SIZE and sp % 8 == 0, "invalid initial stack")
    require(pc & 1 and BASE + APP + 8 <= pc - 1 < BASE + APP + len(raw),
            "reset vector outside application")


def product(text):
    require(re.fullmatch(r"1[.]8-mw[.][1-9][0-9]*(?:-dev|-(?:alpha|beta|rc)[.][1-9][0-9]*)?", text)
            and len(text) <= 32, "expected bounded 1.8-mw.N version")
    return text.encode("ascii")


def pack(raw, version):
    validate_image(raw)
    entry = raw + FOOTER.pack(b"GW", *VERSION, MODEL)
    entry += struct.pack(">H", CRC(entry))
    return HEADER.pack(b"MWU1", MODEL, SUBMODEL, PART, FLASH, BASE + APP, PAGE,
                       BASE + STORE, len(entry), product(version), SHA(entry).digest()) + entry


def inspect(blob, trusted, target=Target()):
    require(target == Target(), "unknown target or unmigrated storage")
    require(HEADER.size + TAIL < len(blob) <= MAX_PACKAGE, "package size")
    package_digest = SHA(blob).hexdigest()
    require(package_digest == trusted, "package SHA-256 mismatch")
    magic, model, sub, part, density, origin, page, store, size, label, digest = HEADER.unpack_from(blob)
    require((magic, model, sub, part, density, origin, page, store) ==
            (b"MWU1", target.model, target.submodel, target.part.ljust(16, b"\0"),
             target.density, target.origin, target.page, target.store), "target or layout mismatch")
    version = label.rstrip(b"\0").decode("ascii")
    product(version)
    entry = blob[HEADER.size:]
    require(size == len(entry) and SHA(entry).digest() == digest, "length or entry SHA-256")
    require(FOOTER.unpack_from(entry, size - TAIL) == (b"GW", *VERSION, MODEL)
            and CRC(entry) == 0, "application footer or CRC")
    validate_image(entry[:-TAIL])
    end = origin + (size + page - 1) // page * page
    require(end <= store, "erase overlaps persistence")
    return dict(offline=True, version=version, target=PART.decode(), raw_bytes=size-TAIL,
                transfer_bytes=size, erase_end=hex(end), store_base=hex(store),
                sha256=package_digest, image_sha256=SHA(entry[:-TAIL]).hexdigest())


class MemoryPort:
    """Single-use bootloader model. Reject unexpected serial calls and partial writes."""
    def __init__(self, entry, fault=None):
        self.entry = entry
        self.fault = fault
        self.memory = bytearray(b"Z" * FLASH)
        self.phase = "command"
        self.end = APP + (len(entry) + PAGE - 1) // PAGE * PAGE

    def write(self, data):
        # Unit ignores serial.write's count. Check it at the port boundary.
        count = self._write(data)
        require(count == len(data), "short serial write")
        return count

    def _write(self, data):
        if self.phase == "command":
            require(data == COMMAND.pack(1, COMMAND.size, len(self.entry)), "unexpected command")
            require(self.end <= STORE, "protected pages")
            self.phase = "command ack"
            if self.fault != "reject":
                for offset in range(APP, self.end, PAGE):
                    self.memory[offset:offset+PAGE] = b"\xff" * PAGE
                    require(self.fault != ("erase", offset), "interrupted erase")
        else:
            require(self.phase == "body" and data == self.entry, "unexpected payload")
            self.phase = "final ack"
            length = len(data)
            if self.fault == "short":
                length -= 2
            if isinstance(self.fault, tuple) and self.fault[0] == "cut":
                length = self.fault[1]
                require(0 <= length <= len(data) and length % 2 == 0, "bad cut")
            self.memory[APP:APP+length] = data[:length]
            if self.fault == "short":
                return length
            require(self.fault != ("cut", length), "interrupted write")
            if self.fault == "crc":
                self.memory[APP] ^= 1
        return len(data)

    def read(self, byte_count):
        if self.phase == "command ack" and byte_count == 2:
            self.phase = "body"
            if self.fault == "wrong_echo":
                return b"\x02\x00"
            if self.fault == "lost_command_ack":
                return b""
            return bytes([1, int(self.fault == "reject")])
        require(self.phase == "final ack" and byte_count == 1, "unexpected response")
        self.phase = "finished"
        if self.fault == "timeout":
            raise TimeoutError("simulated lost ACK")
        if CRC(self.memory[APP:APP+len(self.entry)]):
            self.memory[APP:self.end] = b"\xff" * (self.end - APP)
            return b"\x01"
        if self.fault == "truncated":
            return b""
        if self.fault == "readback":
            self.memory[APP] ^= 1
        return b"\0"


class OfflineUnit:
    # Bind only these two library methods. Never construct usb.Unit or open a port.
    _send_cmd = usb.Unit._send_cmd
    transfer = usb.Unit.update_main_firmware

    def __init__(self, entry, fault):
        self.ser = MemoryPort(entry, fault)


def simulate(blob, trusted, target=Target(), fault=None, *, memory=None):
    report = inspect(blob, trusted, target)
    entry = blob[HEADER.size:]
    unit = OfflineUnit(entry, fault)
    port = unit.ser
    if memory is not None:
        require(type(memory) is bytearray and len(memory) == FLASH, "RAM fixture size")
        port.memory = memory
    before = bytes(port.memory)
    try:
        try:
            ack = unit.transfer(entry)
        except (error.Fatal, usb.CmdError, TimeoutError, struct.error) as exc:
            raise Rejected("missing or failed command acknowledgement") from exc
        require(ack == 0 and port.phase == "finished", "failed data acknowledgement")
        require(port.memory[APP:APP+len(entry)] == entry, "simulated readback failed")
    finally:
        require(port.memory[:APP] == before[:APP] and port.memory[port.end:] == before[port.end:],
                "unexpected mutation outside application erase span")
    return dict(report, simulated_readback="matched", physical_verification="not performed")


def read_file(path, limit):
    require(path.is_file(), "regular file required")
    with path.open("rb") as f:
        data = f.read(limit + 1)
    require(len(data) <= limit, "oversized input")
    return data


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    actions = parser.add_subparsers(dest="action", required=True)
    make = actions.add_parser("pack")
    make.add_argument("image", type=Path)
    make.add_argument("output", type=Path)
    make.add_argument("--version", required=True)
    for name in ("inspect", "simulate"):
        cmd = actions.add_parser(name)
        cmd.add_argument("package", type=Path)
        cmd.add_argument("--sha256", required=True, help="independently trusted package digest")
    actions.add_parser("self-test")
    args = parser.parse_args(argv)
    try:
        if args.action == "pack":
            blob = pack(read_file(args.image, LIMIT), args.version)
            report = inspect(blob, SHA(blob).hexdigest())
            with args.output.open("xb") as out:
                require(out.write(blob) == len(blob), "short package write")
            require(read_file(args.output, MAX_PACKAGE) == blob, "package readback failed")
        elif args.action == "self-test":
            raw = struct.pack("<II", SRAM + 1024, BASE + APP + 9) + bytes(LIMIT - 8)
            blob = pack(raw, "1.8-mw.1-dev")
            report = simulate(blob, SHA(blob).hexdigest())
        else:
            action = inspect if args.action == "inspect" else simulate
            report = action(read_file(args.package, MAX_PACKAGE), args.sha256)
        print(json.dumps(report, sort_keys=True))
        return 0
    except (OSError, ValueError) as exc:
        print(f"Offline check failed: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
