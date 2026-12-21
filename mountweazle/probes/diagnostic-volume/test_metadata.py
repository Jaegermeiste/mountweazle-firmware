# SPDX-License-Identifier: MIT
"""Ordinary byte arrays only. No mount or disk access."""
import unittest
import uuid

import metadata


class MetadataTests(unittest.TestCase):
    @staticmethod
    def fixture():
        raw = bytearray((metadata.image.SECTORS + 1) * metadata.SECTOR)
        raw[-512:-504] = b"conectix"
        metadata.sector(raw, 9)[:17] = b"head_settle_ms=4\n"
        return raw

    def test_layout_and_cluster_boundaries(self):
        for case, cost in zip(metadata.CASES, (0, 1, 1, 3, 3), strict=True):
            with self.subTest(case=case):
                raw = self.fixture()
                for neighbor in (9, 15):
                    metadata.link(raw, neighbor, 0xabc)
                metadata.seed(raw, case)
                for neighbor in (9, 15):
                    self.assertEqual(metadata.link(raw, neighbor), 0xabc)
                self.assertEqual([metadata.link(raw, n) for n in range(10, 15)],
                                 [0xfff] * cost + [0] * (5 - cost))
                if cost:
                    root = metadata.sector(raw, 2)
                    self.assertEqual(root[288:300], b"SYSTEM~1   " + bytes([0x16]))
                    self.assertEqual(root[237], 0x72)
                    with self.assertRaises(ValueError):
                        metadata.seed(raw, case)
                if cost == 3:
                    folder = metadata.sector(raw, 11)
                    for position, checksum in ((77, 0xff), (173, 0xce)):
                        self.assertEqual(folder[position], checksum)
                    for position in (139, 235):
                        self.assertEqual(folder[position], 33 if case == "readonly" else 32)
                    guid = bytes(metadata.sector(raw, 12)[:76]).decode("utf-16le")
                    self.assertEqual(uuid.UUID(guid).version, 4)
                    self.assertEqual(metadata.sector(raw, 13)[:4], (12).to_bytes(4, "little"))

    def test_reject_foreign_layout_and_unexpected_changes(self):
        raw = self.fixture()
        with self.assertRaises(ValueError):
            metadata.seed(raw[:-1], "empty")
        with self.assertRaises(ValueError):
            metadata.seed(raw, "unknown")
        metadata.link(raw, 14, 0xfff)
        with self.assertRaises(ValueError):
            metadata.seed(raw, "synthetic")
        edited = raw.copy()
        metadata.sector(edited, 9)[15] = ord("5")
        metadata.checked_files(raw, edited)
        for index in (0, 1, 2, 4, 9, 16, 23):
            changed = edited.copy()
            metadata.sector(changed, index)[0] ^= 1
            with self.assertRaises(ValueError):
                metadata.checked_files(raw, changed)


if __name__ == "__main__":
    unittest.main()
