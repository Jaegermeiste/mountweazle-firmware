# SPDX-License-Identifier: MIT
"""Offline CCT7 experiment. No device, executable payload or package file output."""
from hashlib import sha256
from contextlib import redirect_stdout
from io import StringIO
import struct
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, mock_open, patch

import crcmod.predefined
from check_flash_envelope import APP, BASE, FLASH_END, PAGE, PERSIST, APP_SLOT, STOCK_ERASE_LIMIT, erase_end
from forecast_flash import ALIGN, FOOTER, RAW_FORMAT_MAX

KIB = 1024
MODEL = 4
SMALL = 64 * KIB
LARGE = APP_SLOT
# The transfer profile never selects the persistent boundary.
LIMIT = {SMALL: RAW_FORMAT_MAX, LARGE: LARGE}
HEADER = struct.Struct("<4sIII")  # experimental tag, slot, density, transfer size
TAG = b"MWT0"
DENSITY = FLASH_END - BASE
TRAILER = struct.Struct("<2sBBH")
PATTERN = b"SIM!"  # deliberately invalid initial stack and reset vectors


def crc(name, data):
    result = crcmod.predefined.Crc(name)
    result.update(data)
    return result.crcValue


def payload(raw):
    body = PATTERN * (raw // ALIGN) + TRAILER.pack(b"GW", 1, 8, MODEL)
    return body + struct.pack(">H", crc("crc-ccitt-false", body))


def catalogue(*entries):
    body = b"GWUP" + b"".join(struct.pack("<HH", len(e), MODEL) + e for e in entries)
    return body + struct.pack(">I", crc("crc-32-mpeg", body))


def frame(slot, data):
    return HEADER.pack(TAG, slot, DENSITY, len(data)) + data


def preflight(blob, expected_hash, slot, density, protected):
    """Independent simulated target facts and trusted digest required before erase."""
    if slot not in LIMIT or density != DENSITY or protected != PERSIST:
        raise ValueError("unknown geometry or unmigrated store")
    if not HEADER.size + FOOTER < len(blob) <= HEADER.size + LIMIT[slot] + FOOTER:
        raise ValueError("size")
    data = blob[HEADER.size:]
    if HEADER.unpack_from(blob) != (TAG, slot, density, len(data)):
        raise ValueError("header")
    if sha256(blob).digest() != expected_hash:
        raise ValueError("untrusted fixture")
    if TRAILER.unpack_from(data, len(data) - FOOTER) != (b"GW", 1, 8, MODEL):
        raise ValueError("wrong fixture version, type or model")
    if crc("crc-ccitt-false", data):
        raise ValueError("transfer CRC")
    end = erase_end(b"GW", len(data), protected)
    return data, end


class Layouts(unittest.TestCase):
    def test_all_aligned_sizes(self):
        for slot, limit in LIMIT.items():
            protected = PERSIST
            for raw in range(ALIGN, limit + ALIGN, ALIGN):
                length = raw + FOOTER
                last_page = (length - 1) // PAGE
                self.assertEqual(erase_end(b"GW", length, protected),
                                 APP + (last_page + 1) * PAGE)
            with self.assertRaises(ValueError):
                blob = frame(slot, payload(limit + ALIGN))
                preflight(blob, sha256(blob).digest(), slot, DENSITY, protected)
        self.assertEqual(erase_end(b"GW", RAW_FORMAT_MAX + FOOTER, FLASH_END), 0x08014000)
        self.assertEqual(erase_end(b"GW", LARGE + FOOTER, FLASH_END), 0x08024800)
        with self.assertRaises(struct.error):
            catalogue(payload(RAW_FORMAT_MAX + ALIGN))

    def test_reject_before_erase(self):
        for slot in LIMIT:
            protected = PERSIST
            data = payload(PAGE)
            blob = frame(slot, data)
            digest = sha256(blob).digest()
            for size, start in [(0, protected), (DENSITY // 2, protected),
                                (DENSITY, STOCK_ERASE_LIMIT), (DENSITY, APP + SMALL + PAGE),
                                (DENSITY, protected - PAGE)]:
                with self.assertRaises(ValueError):
                    preflight(blob, digest, slot, size, start)
            with self.assertRaises(ValueError):
                preflight(blob, bytes(len(digest)), slot, DENSITY, protected)
            for i in range(HEADER.size + len(PATTERN)):
                bad = bytearray(blob)
                bad[i] ^= 1
                with self.assertRaises(ValueError):
                    preflight(bad, sha256(bad).digest(), slot, DENSITY, protected)
            for bad in (blob[:-1], blob + b"x", frame(slot, b""), frame(slot, data[:-1]),
                        frame(slot, data[:-FOOTER] + b"BL" + data[-6:])):
                with self.assertRaises(ValueError):
                    preflight(bad, sha256(bad).digest(), slot, DENSITY, protected)

    def test_cuts_crc_failure_and_short_rollback(self):
        for slot, limit in LIMIT.items():
            protected = PERSIST
            blob = frame(slot, payload(limit))
            data, end = preflight(blob, sha256(blob).digest(), slot, DENSITY, protected)
            flash = bytearray(b"Z" * DENSITY)
            start, stop = APP - BASE, end - BASE
            outside = flash[:start], flash[stop:]
            for p in range(start, stop, PAGE):
                flash[p:p + PAGE] = b"\xff" * PAGE
                self.assertEqual(flash[start:start + ALIGN], b"\xff" * ALIGN)
            # Walk all halfword prefixes. A partial first word already defeats
            # the bootloader's erased-word check if normal boot is selected.
            for i in range(0, len(data), 2):
                flash[start+i:start+i+2] = data[i:i+2]
                self.assertNotEqual(flash[start:start + ALIGN], b"\xff" * ALIGN)
            self.assertEqual(flash[start:start + len(data)], data)
            flash[start] ^= 1
            self.assertNotEqual(crc("crc-ccitt-false", flash[start:start + len(data)]), 0)
            flash[start:stop] = b"\xff" * (stop - start)
            self.assertEqual(flash[start:stop].count(255), stop - start)
            flash[start:start + len(data)] = data
            short = payload(PAGE)
            old_end = erase_end(b"GW", len(short), protected) - BASE
            flash[start:old_end] = b"\xff" * (old_end - start)
            flash[start:start + len(short)] = short
            self.assertEqual(flash[old_end:old_end + ALIGN], PATTERN)
            self.assertEqual((flash[:start], flash[stop:]), outside)

    def test_linux_cli_catalogue_limit(self):
        # Exercise the installed command entry point. Only RAM files and a
        # mocked unit are visible. No serial constructor, reconnect or network.
        sys.path.append("/usr/lib/python3/dist-packages")
        from greaseweazle import error
        from greaseweazle.tools import update
        small = payload(RAW_FORMAT_MAX)
        large = payload(LARGE)
        unit = SimpleNamespace(hw_model=MODEL, update_mode=True, can_mode_switch=False,
                               jumperless_update=False, version=(1, 6),
                               update_main_firmware=Mock(return_value=0))
        with patch.object(update.serial, "Serial", side_effect=AssertionError), \
             patch.object(update.util, "usb_open", return_value=unit), \
             patch.object(update.util, "usb_reopen", side_effect=AssertionError), \
             patch.object(update.requests, "get", side_effect=AssertionError), \
             redirect_stdout(StringIO()):
            for force in ([], ["--force"]):
                args = ["gw", "update", "--file", "fixture.upd", *force]
                for invalid in (large[:-FOOTER], large, frame(LARGE, large)):
                    unit.update_main_firmware.reset_mock()
                    with patch("builtins.open", mock_open(read_data=invalid)):
                        with self.assertRaisesRegex(error.Fatal, "valid UPD"):
                            update.main(args)
                    unit.update_main_firmware.assert_not_called()
                for valid in (catalogue(small), catalogue(small, payload(PAGE))):
                    unit.update_main_firmware.reset_mock()
                    with patch("builtins.open", mock_open(read_data=valid)):
                        update.main(args)
                    unit.update_main_firmware.assert_called_once_with(small)

    def test_installed_parser_and_mock_transport(self):
        # Optional Debian host tools, required for this test. Never instantiate Unit.
        sys.path.append("/usr/lib/python3/dist-packages")
        from greaseweazle import usb, error
        from greaseweazle.tools import update
        args = SimpleNamespace(bootloader=False, file="RAM")
        stub = SimpleNamespace(hw_model=MODEL, ser=Mock(), _send_cmd=Mock())
        small = payload(RAW_FORMAT_MAX)
        with patch.object(update.serial, "Serial", side_effect=AssertionError), \
             patch.object(update.util, "usb_open", side_effect=AssertionError), \
             patch.object(update.requests, "get", side_effect=AssertionError):
            # Two matching entries are alternatives, not fragments.
            for cat in (catalogue(small), catalogue(small, payload(PAGE))):
                self.assertEqual(update.extract_update(stub, cat, args), ((1, 8), small))
            with self.assertRaises(error.Fatal):
                update.extract_update(stub, frame(LARGE, payload(LARGE)), args)
            # The installed method does not check the count returned by
            # serial.write. This artificial ACK cannot establish success.
            stub.ser.write.return_value = len(small) - ALIGN
            stub.ser.read.return_value = b"\0"
            self.assertEqual(usb.Unit.update_main_firmware(stub, small), 0)
            for slot, limit in LIMIT.items():
                blob = frame(slot, payload(limit))
                data, _ = preflight(blob, sha256(blob).digest(), slot, DENSITY, PERSIST)
                for ack in (0, 1):
                    stub.ser.reset_mock()
                    stub._send_cmd.reset_mock()
                    stub.ser.read.return_value = bytes([ack])
                    stub.ser.write.return_value = len(data)
                    self.assertEqual(usb.Unit.update_main_firmware(stub, data), ack)
                    stub._send_cmd.assert_called_once_with(struct.pack("<BBI", 1, 6, limit + FOOTER))
                    stub.ser.write.assert_called_once_with(data)
                    stub.ser.read.assert_called_once_with(1)


if __name__ == "__main__":
    unittest.main()
