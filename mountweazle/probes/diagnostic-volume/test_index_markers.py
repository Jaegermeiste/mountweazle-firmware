# SPDX-License-Identifier: MIT
"""Inspect FAT12 marker records independently of the writer."""
import unittest

from index_markers import add_markers


class IndexMarkerTests(unittest.TestCase):
    @staticmethod
    def root(slots):
        root = bytearray(512)
        for index in range(slots):
            root[index * 32] = ord("A")
        root[96:108] = b"MOUNTWEAZLE\x08"
        return root

    def test_long_names_and_zero_clusters(self):
        root = self.root(7)
        prefix = root[:224]
        add_markers(root)
        self.assertEqual(root[:224], prefix)
        offset = 224
        for name, count in ((".nomedia", 1), (".trackerignore", 2), (".metadata_never_index", 2)):
            records = [root[pos:pos + 32] for pos in range(offset, offset + count * 32, 32)]
            offset += count * 32
            short = root[offset:offset + 32]
            offset += 32
            self.assertEqual(short[11], 0x07)
            self.assertEqual(short[26:], bytes(6))
            checksum = 0
            for byte in short[:11]:
                checksum = ((checksum // 2) + (checksum % 2) * 128 + byte) % 256
            payload = bytearray()
            for ordinal, record in enumerate(reversed(records), 1):
                self.assertEqual(record[0], ordinal + (64 if ordinal == count else 0))
                self.assertEqual(record[11:14], bytes((15, 0, checksum)))
                payload.extend(record[1:11] + record[14:26] + record[28:32])
            self.assertEqual(payload.decode("utf-16le").split("\0")[0], name)
        self.assertEqual(root[offset:], bytes(32))
        with self.assertRaises(ValueError):
            add_markers(root)

    def test_refuse_ambiguous_or_full_root_without_modification(self):
        gap = self.root(7)
        gap[160] = 0
        for root in (self.root(8), gap, bytearray(512)):
            original = bytes(root)
            with self.assertRaises(ValueError):
                add_markers(root)
            self.assertEqual(root, original)


if __name__ == "__main__":
    unittest.main()
