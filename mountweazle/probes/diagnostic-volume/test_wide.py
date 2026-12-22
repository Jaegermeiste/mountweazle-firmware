# SPDX-License-Identifier: MIT
import struct
import unittest

from shared_icons import ASSET_ATTRIBUTES, FRAMES, read, views
from sparse_volume import BASE, ICON_INFO, SECTOR, expand, icon, sector
from sparse_replay import Overlay
from wide_replay import project


class WideTests(unittest.TestCase):
    def test_hidden_generated_assets(self):
        # The FAT short entry owns attributes, including for long-name files.
        self.assertEqual(ASSET_ATTRIBUTES, 7)
        for alias, parts in zip((b"MWCTRL05ICO", b"VOLUME~1ICN", b"MWCTRL05PNG"),
                                views().values(), strict=True):
            raw = bytearray(8192 * SECTOR)
            for header, table in ((1, 2), (8191, 8159)):
                struct.pack_into("<Q", raw, header * SECTOR + 72, table)
            boot = sector(raw, 0)
            struct.pack_into("<HH", boot, 17, 16, 26)
            expand(raw, [(alias, b"".join(parts)), (b"AUTORUN INF", ICON_INFO)], wide=True)
            root = sector(raw, 2)
            self.assertEqual(root[7*32 + 11], 7)
            self.assertEqual(root[8*32 + 11], 7)

    def test_virtual_views(self):
        windows, apple, linux = views().values()
        self.assertEqual(b"".join(windows), icon(FRAMES, sizes=(16, 32, 48, 64)))
        self.assertIs(windows[3], linux[0])
        self.assertEqual(struct.unpack(">4sI", apple[0]), (b"icns", 2685))
        for index, kind, frame in ((1, b"icp4", 1), (3, b"icp5", 2), (5, b"icp6", 4)):
            self.assertIs(apple[index+1], windows[frame])
            self.assertEqual(struct.unpack(">4sI", apple[index]), (kind, len(windows[frame])+8))
        for parts, size in ((windows, 3767), (apple, 2685), (linux, 1044)):
            data = b"".join(parts)
            self.assertEqual(len(data), size)
            for start in range(size + 2):
                self.assertEqual(read(parts, start, SECTOR), data[start:start+SECTOR])
            with self.assertRaises(ValueError):
                read(parts, -1, 1)

    def test_all_writable_addresses(self):
        overlay = Overlay(bytes(BASE + 60 * SECTOR), wide=True)
        for index in (1, 2, 3, *range(9, 17), *range(27, 43)):
            overlay.write(index, bytes([index])*SECTOR)
        self.assertEqual(len(overlay.pages), 27)
        for index in (0, 4, 8, 17, 26, 43, 51):
            with self.assertRaises(ValueError):
                overlay.write(index, bytes(SECTOR))

    def test_partial_root_and_protected_data(self):
        base = bytes(BASE + 52 * SECTOR)
        for index in (3, 4, 8, 17, 26, 43, 51):
            trial = bytearray(base)
            sector(trial, index)[0] = 1
            with self.assertRaises(ValueError):
                project(base, trial, base)


if __name__ == "__main__":
    unittest.main()
