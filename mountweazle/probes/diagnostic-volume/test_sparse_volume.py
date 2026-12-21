# SPDX-License-Identifier: MIT
import unittest

from sparse_replay import MUTABLE, Overlay, quotas
from sparse_volume import BASE, SECTOR, WRITABLE


class SparseTests(unittest.TestCase):
    def test_full_overlay_and_reset(self):
        original = bytes(BASE + 70 * SECTOR)
        overlay = Overlay(original)
        for index in MUTABLE:
            overlay.write(index, bytes([index]) * SECTOR)
        self.assertEqual(len(overlay.pages), 26)
        for index in MUTABLE:
            self.assertEqual(overlay.read(index), bytes([index]) * SECTOR)
        for index in (-1, 0, 3, 7, 16, 25, 42, 48, 69, 70):
            with self.assertRaises(ValueError):
                overlay.write(index, bytes(SECTOR))
        for length in (0, 511, 513):
            with self.assertRaises(ValueError):
                overlay.write(1, bytes(length))
        self.assertEqual(len(overlay.pages), 26)
        overlay.write(1, bytes(SECTOR))
        self.assertEqual(len(overlay.pages), 25)
        self.assertEqual(Overlay(original).read(2), bytes(SECTOR))

    def test_noncontiguous_quotas(self):
        groups = [WRITABLE[offset::3] for offset in range(3)]
        self.assertEqual(quotas(*groups), 0)
        self.assertEqual(quotas(groups[0], groups[1], groups[2][2:]), 2)
        for group in range(3):
            oversized = [(), (), ()]
            oversized[group] = WRITABLE[:9]
            with self.assertRaises(ValueError):
                quotas(*oversized)
        for invalid in ((8,), (9, 9), (42,)):
            with self.assertRaises(ValueError):
                quotas((8,), (), invalid)


if __name__ == "__main__":
    unittest.main()
