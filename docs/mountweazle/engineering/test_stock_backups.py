# SPDX-License-Identifier: MIT
import hashlib
from pathlib import Path
import tempfile
import unittest

from check_stock_backups import APP, BASE, MAIN_BYTES, check_pair


class BackupTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.first = Path(folder.name) / "first.bin"
        self.second = self.first.with_name("second.bin")
        self.payloads = {("release", b"BL"): b"boot", ("release", b"GW"): b"firmware"}
        self.image = bytearray(b"\xff" * MAIN_BYTES)
        for (_, kind), data in self.payloads.items():
            offset = 0 if kind == b"BL" else APP - BASE
            self.image[offset:offset + len(data)] = data
        self.first.write_bytes(self.image)

    def test_matching_code_and_arbitrary_tail(self):
        self.image[-1] = 0
        self.first.write_bytes(self.image)
        self.second.write_bytes(self.image)
        self.assertEqual(check_pair(self.first, self.second, self.payloads),
                         hashlib.sha256(self.image).hexdigest())

    def test_pristine_includes_unused_bytes_across_both_regions(self):
        self.second.write_bytes(self.image)
        self.assertEqual(check_pair(self.first, self.second, self.payloads, pristine=True),
                         hashlib.sha256(self.image).hexdigest())
        # A matching pair with one extra programmed bit can still match
        # the code-only check. Exercise every sector including the guard.
        for offset in (4, 16383, 16392, *(2048 * sector + 99 for sector in range(128)), MAIN_BYTES - 1):
            changed = self.image.copy()
            changed[offset] = 0xfe
            self.first.write_bytes(changed)
            self.second.write_bytes(changed)
            with self.subTest(offset=offset), self.assertRaisesRegex(ValueError, "outside"):
                check_pair(self.first, self.second, self.payloads, pristine=True)

    def test_distinct_full_identical_files_required(self):
        with self.assertRaises(ValueError):
            check_pair(self.first, self.first, self.payloads)
        for data in (self.image[:-1], self.image + b"x", self.image[:-1] + b"x"):
            self.second.write_bytes(data)
            with self.assertRaises(ValueError):
                check_pair(self.first, self.second, self.payloads)

    def test_two_matching_wrong_reads(self):
        for offset in (0, APP - BASE):
            changed = self.image.copy()
            changed[offset] ^= 1
            self.first.write_bytes(changed)
            self.second.write_bytes(changed)
            with self.assertRaises(ValueError):
                check_pair(self.first, self.second, self.payloads)


if __name__ == "__main__":
    unittest.main()
