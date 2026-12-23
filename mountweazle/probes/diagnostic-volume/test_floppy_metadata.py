# SPDX-License-Identifier: MIT
"""Verify the private sector patches without opening any device."""
import unittest
import uuid

from floppy_metadata import SECTOR, patches


class FloppyMetadataTests(unittest.TestCase):
    def test_controls(self):
        for drive in (0, 1):
            for case in ("blank", "locked"):
                (boot,) = patches(drive, case)
                self.assertEqual(boot[:2], (0, 39))
                self.assertEqual(len(boot[2]), 4)
        for drive, case in ((2, "blank"), (0, "other")):
            with self.assertRaises(ValueError):
                list(patches(drive, case))

    def test_seeded_volumes(self):
        for drive, mirror, root, start, stride in ((0, 10, 19, 33, 1), (1, 4, 7, 14, 2)):
            for case, attributes in (("seeded", 0x26), ("protected", 0x27)):
                sectors = {}
                for lba, offset, data in patches(drive, case):
                    self.assertNotIn(lba, sectors)
                    self.assertLessEqual(offset + len(data), SECTOR)
                    sectors[lba] = bytes(offset) + data
                self.assertEqual(sectors[1], sectors[mirror])
                fat = int.from_bytes(sectors[1], "little")
                self.assertEqual([(fat >> (12 * n)) & 0xfff for n in range(2, 6)],
                                 [0xfff, 0xfff, 0xfff, 0])
                self.assertEqual(sectors[root][75], 0x16)
                self.assertEqual(sectors[root][90:92], b"\x02\x00")
                directory = sectors[start]
                for slot, cluster, length in ((4, 3, 76), (7, 4, 12)):
                    record = directory[slot * 32:(slot + 1) * 32]
                    self.assertEqual(record[11], attributes)
                    self.assertEqual(int.from_bytes(record[26:28], "little"), cluster)
                    self.assertEqual(int.from_bytes(record[28:], "little"), length)
                    self.assertEqual(len(sectors[start + stride * (cluster - 2)]), length)
                self.assertEqual(uuid.UUID(sectors[start + stride].decode("utf-16le")).version, 4)


if __name__ == "__main__":
    unittest.main()
