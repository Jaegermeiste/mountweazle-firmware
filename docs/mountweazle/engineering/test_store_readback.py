# SPDX-License-Identifier: MIT
"""Independent full-image fixtures for the private M1 layout."""
import contextlib
from io import StringIO
from pathlib import Path
import re
import struct
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import zlib

from check_store_readback import check_files, main, verify
from store_plan import KINDS, prepare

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
    def test_event_dictionary_matches_private_pool_allowlist(self):
        source = Path(__file__).resolve().parents[3] / "mountweazle/crates/core/src/events.rs"
        table = source.read_text(encoding="utf-8").split("dictionary! {", 1)[1].split("}", 1)[0]
        pools = {"critical": set(), "routine": set()}
        for row in table.splitlines():
            if not row.strip() or row.lstrip().startswith("//"):
                continue
            match = re.fullmatch(r"\s*\w+\s*=\s*(0x\w+|\d+),\s*(\w+),\s*(\w+);\s*", row)
            self.assertIsNotNone(match, row)
            number, subsystem, level = match.groups()
            if subsystem != "Journal" and level not in ("Trace", "Debug"):
                pool = "critical" if level == "Critical" else "routine"
                pools[pool].add(int(number, 0))
        self.assertEqual(pools, KINDS)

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

    def test_later_boot_is_independent_of_page_generation(self):
        for operation, first, kind in (("critical", 8, 3), ("routine", 12, 2)):
            for boot in (1, 3, 4, 0xffffffff):
                event = struct.pack("<HIIQ", kind, boot, 1, 0)
                page = encode(event, 1, b"MWEV")
                self.assertEqual(prepare(image()[73 * PAGE:], operation, 1, event, boot_id=boot),
                                 (first, page))
                after = replace(image(), first, page)
                self.assertEqual(verify(image(), after, operation, first, 1, event, boot_id=boot),
                                 BASE + first * PAGE)
                for bad in (None, 0, -1, True, 2, 0x100000000):
                    with self.assertRaises(ValueError):
                        verify(image(), after, operation, first, 1, event, boot_id=bad)

    def test_plan_requires_whole_store_and_typed_intent(self):
        store = image()[73 * PAGE:]
        for incomplete in (store[1:], store + b"x"):
            with self.assertRaises(ValueError):
                prepare(incomplete, "install", 1, DATA)
        with self.assertRaises(ValueError):
            prepare(store, "install", 1, DATA, boot_id=2)
        with self.assertRaises(ValueError):
            prepare(store, "install", True, DATA)
        with self.assertRaises(ValueError):
            verify(image(), replace(image(), 0, encode()), "install", False, 1, DATA)

    def test_grouped_cold_readback(self):
        # Construct independent expected reads. Only an event batch carries
        # a boot argument. Settings return to the old values at generation 3.
        edited = DATA + b"[diagnostics]\nvisibility=Letterless\n"
        crash = b"MWC1" + b"CRITICAL Rust panic fixture\r\nsynthetic fault\r\n".ljust(192, bytes(1))
        critical = CRITICAL + struct.pack("<HIIQ", 3, 2, 2, 1)
        routine = ROUTINE + struct.pack("<HIIQ", 2, 2, 3, 2)
        operations = (
            ("install", 0, 1, DATA, None),
            ("critical-batch", 8, 1, critical, 2),
            ("routine-batch", 12, 1, routine, 2),
            ("replace", 1, 2, edited, None),
            ("crash", 9, 2, crash, None),
            ("replace", 0, 3, DATA, None),
        )
        with TemporaryDirectory() as tmp:
            def pair(name, data):
                files = [Path(tmp) / (name + suffix) for suffix in ("-a", "-b")]
                for path in files:
                    path.write_bytes(data)
                return files

            current = image()
            previous = pair("baseline", current)
            for number, (operation, slot, generation, data, boot) in enumerate(operations):
                before = pair(f"before-{number}", current)
                payload = Path(tmp) / f"payload-{number}"
                payload.write_bytes(data)
                page = encode(data, generation, b"MWCF" if slot < 2 else b"MWEV")
                current = replace(current, slot, page)
                after = pair(f"after-{number}", current)
                address, _, _ = check_files(before, after, payload, operation, slot, generation,
                                            boot_id=boot, previous=previous)
                self.assertEqual(address, BASE + slot * PAGE)
                previous = after
            before, cold = pair("warm", current), pair("cold", current)
            args = before, cold, None, "unchanged", None, None
            self.assertIsNone(check_files(*args, previous=previous)[0])
            # A plausible cold record with the previous generation is still
            # a change, even if both cold reads agree.
            for path in cold:
                path.write_bytes(replace(current, 0, encode(DATA, 1)))
            with self.assertRaisesRegex(ValueError, "expected unchanged"):
                check_files(*args, previous=previous)

    def test_continuity_between_operations(self):
        with TemporaryDirectory() as tmp:
            paths = [Path(tmp) / str(i) for i in range(7)]
            previous, before, after = paths[:2], paths[2:4], paths[4:6]
            active = replace(image(), 0, encode())
            final = replace(active, 8, encode(CRITICAL, 1, b"MWEV"))
            for path, data in zip(paths, (active, active, active, active, final, final, CRITICAL)):
                path.write_bytes(data)
            args = before, after, paths[6], "critical", 8, 1
            self.assertEqual(check_files(*args, previous=previous)[0], BASE + 8 * PAGE)
            with self.assertRaisesRegex(ValueError, "distinct files"):
                check_files(*args, previous=before)
            # A matching pair of wrong baselines can pass a single step.
            for position in (0, 72 * PAGE, 73 * PAGE, len(active) - 1):
                for path in previous:
                    path.write_bytes(flip(active, position))
                    with self.assertRaisesRegex(ValueError, "last accepted"):
                        check_files(*args, previous=previous)
                for path in previous:
                    path.write_bytes(active)

    def test_cli_pins_later_boot(self):
        with TemporaryDirectory() as tmp:
            paths = [Path(tmp) / str(i) for i in range(5)]
            event = struct.pack("<HIIQ", 3, 3, 1, 0)
            after = replace(image(), 8, encode(event, 1, b"MWEV"))
            for path, data in zip(paths, (image(), image(), after, after, event)):
                path.write_bytes(data)
            args = ["check", "critical", "--index", "8", "--generation", "1",
                    "--payload", str(paths[4]), "--before", *map(str, paths[:2]),
                    "--after", *map(str, paths[2:4])]
            output = StringIO()
            with patch.object(sys, "argv", args), contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                self.assertEqual(main(), 1)
                args.extend(["--boot-id", "3"])
                self.assertEqual(main(), 0)
                args[-1] = "4"
                self.assertEqual(main(), 1)

    def test_wrong_event_and_plan(self):
        for event in (flip(CRITICAL, 2), flip(CRITICAL, 6), flip(CRITICAL, 10)):
            with self.assertRaisesRegex(ValueError, "wrong journal event"):
                verify(image(), replace(image(), 8, encode(event, 1, b"MWEV")), "critical", 8, 1, event)
        active = replace(image(), 0, encode())
        for index, generation in ((0, 2), (1, 3)):
            with self.assertRaisesRegex(ValueError, "plan disagrees"):
                verify(active, replace(active, index, encode(DATA, generation)), "replace", index, generation, DATA)

    def test_event_batches_check_every_row_and_all_other_pages(self):
        for op, index, kind in (("critical-batch", 8, 3), ("routine-batch", 12, 2)):
            def event(sequence, code=kind, boot=3, uptime=100):
                return struct.pack("<HIIQ", code, boot, sequence, uptime)

            payload = b"".join(event(2 * i + 1) for i in range(31))
            after = replace(image(), index, encode(payload, 1, b"MWEV"))
            self.assertEqual(verify(image(), after, op, index, 1, payload, boot_id=3),
                             BASE + index * PAGE)
            with self.assertRaises(ValueError):
                verify(image(), after, op, index, 1, payload)
            for offset in range(0, len(after), PAGE):
                with self.assertRaises(ValueError):
                    verify(image(), flip(after, offset), op, index, 1, payload, boot_id=3)
            for middle in (event(1), event(0), event(2, boot=4), event(2, uptime=99),
                           *(event(2, code) for code in (5 - kind, 4, 7, 8, 0x101, 0x301, 0xffff))):
                bad = event(1) + middle + event(3)
                with self.assertRaises(ValueError):
                    verify(image(), replace(image(), index, encode(bad, 1, b"MWEV")),
                           op, index, 1, bad, boot_id=3)
            for bad in (event(1)[:-1], event(1) * 113):
                with self.assertRaises(ValueError):
                    prepare(image()[73 * PAGE:], op, 1, bad, boot_id=3)

    def test_crash_requires_whole_critical_record(self):
        # The retained RAM checksum is separate from the envelope on flash.
        for kind in (b"panic", b"assert"):
            text = b"CRITICAL Rust " + kind + b" fixture\r\nsynthetic fault\r\n"
            payload = b"MWC1" + text.ljust(192, b"\0")
            after = replace(image(), 8, encode(payload, 1, b"MWEV"))
            self.assertEqual(verify(image(), after, "crash", 8, 1, payload), BASE + 8 * PAGE)
            for bad in (payload[:-1], payload + bytes(4), flip(payload, 0), flip(payload, 4),
                        flip(payload, -1), payload.replace(b"fault", b"fa\x00lt"),
                        payload.replace(b"fault", b"fa\rlt"), payload.replace(b"\r\n", b"  ")):
                with self.assertRaises(ValueError):
                    verify(image(), replace(image(), 8, encode(bad, 1, b"MWEV")), "crash", 8, 1, bad)
            with self.assertRaises(ValueError):
                verify(image(), after, "crash", 8, 1, payload, boot_id=2)
            with self.assertRaises(ValueError):
                verify(image(), replace(image(), 12, encode(payload, 1, b"MWEV")), "crash", 12, 1, payload)
            with self.assertRaises(ValueError):
                verify(image(), after, "critical-batch", 8, 1, payload, boot_id=2)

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
                args.extend(["--boot-id", "2"])
                self.assertEqual(main(), 1)
                args[-2:] = ["--index", "0"]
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
