# SPDX-License-Identifier: MIT
"""Independent full-image fixtures for the private M1 layout."""
import contextlib
from io import StringIO
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import zlib

from check_store_readback import main, verify

PAGE = 2048
BASE = 0x08024800
DATA = b"[system]\nschema_version=2\n"
CRITICAL = struct.pack("<HIIQ", 3, 2, 1, 0)
ROUTINE = struct.pack("<HIIQ", 2, 2, 1, 0)


def image():
    return bytes(range(256)) * 584 + b"\xff" * (55 * PAGE)


def encode(payload=DATA, generation=1, magic=b"MWCF", version=1):
    record = struct.pack("<4sHHI", magic, version, len(payload), generation) + payload
    body = record.ljust(2042, b"\xff")
    return body + struct.pack("<I", zlib.crc32(body)) + bytes(2)


def replace(data, index, page):
    start = (73 + index) * PAGE
    return data[:start] + page + data[start + PAGE:]


def flip(data, position):
    changed = bytearray(data)
    changed[position] ^= 1
    return bytes(changed)


class Readback(unittest.TestCase):
    def test_install_and_replace_both_directions(self):
        before = image()
        for generation in (1, 2, 3):
            index = (generation - 1) % 2
            after = replace(before, index, encode(DATA, generation))
            mode = "install" if generation == 1 else "replace"
            self.assertEqual(verify(before, after, mode, index, generation, DATA), BASE + index * PAGE)
            before = after

    def test_recover_matching_halfword_prefix_only(self):
        spare = replace(image(), 1, encode())
        for prefix in (b"MW", encode()[:24], encode()[:-2]):
            before = replace(image(), 0, prefix.ljust(PAGE, b"\xff"))
            after = replace(before, 1, encode())
            self.assertEqual(verify(before, after, "recover-first", 1, 1, DATA), BASE + PAGE)
        for bad in (image(), spare, replace(image(), 0, encode()),
                    replace(image(), 0, b"M".ljust(PAGE, b"\xff")),
                    replace(image(), 0, b"MWXX".ljust(PAGE, b"\xff"))):
            with self.assertRaises(ValueError):
                verify(bad, replace(bad, 1, encode()), "recover-first", 1, 1, DATA)

    def test_unchanged_outside_page(self):
        after = replace(image(), 0, encode())
        for pos in (*range(0, len(after), PAGE), 73 * PAGE - 1, -1):
            if pos == 73 * PAGE:
                continue
            with self.subTest(pos=pos), self.assertRaisesRegex(ValueError, "outside"):
                verify(image(), flip(after, pos), "install", 0, 1, DATA)

    def test_invalid_or_wrong_commits(self):
        after = replace(image(), 0, encode())
        for bad in (image(), after[:-1], after + b"\xff", replace(image(), 0, encode(b"other")),
                    replace(image(), 0, encode(DATA, 2)), replace(image(), 0, encode(DATA, 1, b"MWEV")),
                    *(flip(after, 73 * PAGE + n) for n in (4, 6, 8, 15, 2000, 2042, 2046, 2047))):
            with self.assertRaises(ValueError):
                verify(image(), bad, "install", 0, 1, DATA)

    def test_ambiguous_and_exhausted_settings(self):
        active = replace(image(), 0, encode())
        for bad in (image(), replace(active, 1, encode(b"other")),
                    replace(image(), 0, encode(version=2)), replace(image(), 0, encode(DATA, 0xffffffff))):
            with self.assertRaises(ValueError):
                verify(bad, replace(bad, 1, encode(DATA, 2)), "replace", 1, 2, DATA)

    def test_full_ring_wrap_and_torn_oldest(self):
        for op, first, count, event in (("critical", 8, 4, CRITICAL), ("routine", 12, 41, ROUTINE)):
            before = image()
            for generation in range(1, count + 3):
                index = first + (generation - 1) % count
                if generation == count + 2:
                    before = replace(before, index, b"MW".ljust(PAGE, b"\xff"))
                after = replace(before, index, encode(event, generation, b"MWEV"))
                self.assertEqual(verify(before, after, op, index, generation, event), BASE + index * PAGE)
                before = after

    def test_refuse_mixed_history(self):
        for first, second in ((1, 1), (1, 3), (1, 6), (0xfffffffe, 0xffffffff)):
            before = replace(image(), 8, encode(CRITICAL, first, b"MWEV"))
            before = replace(before, 9, encode(CRITICAL, second, b"MWEV"))
            with self.assertRaisesRegex(ValueError, "duplicate|ambiguous|exhausted"):
                verify(before, replace(before, 10, encode(CRITICAL, 3, b"MWEV")), "critical", 10, 3, CRITICAL)

    def test_wrong_event_and_plan(self):
        for event in (flip(CRITICAL, 2), flip(CRITICAL, 6), flip(CRITICAL, 10)):
            with self.assertRaisesRegex(ValueError, "wrong journal event"):
                verify(image(), replace(image(), 8, encode(event, 1, b"MWEV")), "critical", 8, 1, event)
        active = replace(image(), 0, encode())
        for index, generation in ((0, 2), (1, 3)):
            with self.assertRaisesRegex(ValueError, "plan disagrees"):
                verify(active, replace(active, index, encode(DATA, generation)), "replace", index, generation, DATA)

    def test_no_cross_pool_or_reserved_page(self):
        for index in (0, 2, 7, 9, 12, 52, 53, 54, 55, -1):
            with self.assertRaises(ValueError):
                verify(image(), replace(image(), index, encode(CRITICAL, 1, b"MWEV")),
                       "critical", index, 1, CRITICAL)
        with self.assertRaises(ValueError):
            verify(image(), replace(image(), 8, encode(ROUTINE, 1, b"MWEV")), "critical", 8, 1, ROUTINE)

    def test_unchanged_requires_all_four_reads_and_no_write_plan(self):
        with TemporaryDirectory() as tmp:
            paths = [Path(tmp) / str(i) for i in range(4)]
            for path in paths:
                path.write_bytes(image())
            args = ["check", "unchanged", "--before", *map(str, paths[:2]), "--after", *map(str, paths[2:])]
            output = StringIO()
            with patch.object(sys, "argv", args), contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                self.assertEqual(main(), 0)
                self.assertIn("Unchanged image", output.getvalue())
                args.extend(["--index", "0"])
                self.assertEqual(main(), 1)
                del args[-2:]
                for path in paths[2:]:
                    path.write_bytes(flip(image(), -1))
                    self.assertEqual(main(), 1)
                args[1] = "replace"
                self.assertEqual(main(), 1)

    def test_private_cli_requires_matching_distinct_files(self):
        with TemporaryDirectory() as tmp:
            paths = [Path(tmp) / str(i) for i in range(5)]
            after = replace(image(), 0, encode())
            for path, data in zip(paths, (image(), image(), after, after, DATA)):
                path.write_bytes(data)
            args = ["check", "install", "--index", "0", "--generation", "1",
                    "--before", *map(str, paths[:2]), "--after", *map(str, paths[2:4]),
                    "--payload", str(paths[4])]
            output = StringIO()
            with patch.object(sys, "argv", args), contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                self.assertEqual(main(), 0)
                paths[3].write_bytes(image())
                self.assertEqual(main(), 1)
                paths[3].unlink()
                paths[3].hardlink_to(paths[2])
                self.assertEqual(main(), 1)
            self.assertNotIn("schema_version", output.getvalue())
            self.assertNotIn(tmp, output.getvalue())


if __name__ == "__main__":
    unittest.main()
