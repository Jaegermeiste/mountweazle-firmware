# SPDX-License-Identifier: MIT
import struct
import unittest

from shared_icons import ASSET_ATTRIBUTES, FRAMES, read, views
from sparse_volume import BASE, POOL, ICON_INFO, SECTOR, expand, icon, sector
from sparse_replay import Overlay
from metadata import CHILDREN, DIRECTORY, ENTRY, entry, link
from wide_replay import TEMP, allocation, project, replay_deleted, replay_low_space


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

    def test_fragmented_temporary_chain(self):
        raw = bytearray(BASE + 52 * SECTOR)
        chain = [40, 13, 25, 14, 34, 26, 39, 32]
        for cluster, following in zip(chain, chain[1:] + [0xfff], strict=True):
            link(raw, cluster, following)
        self.assertEqual(allocation(raw, chain[0], POOL), chain)
        for count in (0, POOL - 1, POOL + 1):
            with self.assertRaises(ValueError):
                allocation(raw, chain[0], count)
        for cluster in chain:
            for invalid in (0, 1, 2, 15, 24, 41, 0xff7, chain[0], 0xfff):
                saved = link(raw, cluster, invalid)
                if saved != invalid:
                    with self.assertRaises(ValueError):
                        allocation(raw, chain[0], POOL)
                link(raw, cluster, saved)

    def replacement(self):
        before = bytearray(BASE + 52 * SECTOR)
        profile = 8
        replacement = 40
        entry(sector(before, 2), 6, b"BENCH   INI", 32, profile, 17)
        link(before, profile, 0xfff)
        after = bytearray(before)
        root = memoryview(after)[BASE + 2 * SECTOR:BASE + 4 * SECTOR]
        entry(root, 11, b"SYSTEM~1   ", 0x16, 10, 0, DIRECTORY)
        directory = sector(after, 12)
        entry(directory, 0, b".          ", 16, 10)
        entry(directory, 1, b"..         ", 16, 0)
        entry(directory, 4, b"INDEXE~1   ", 32, 11, 76, CHILDREN[0])
        entry(directory, 7, b"WPSETT~1DAT", 32, 12, 12, CHILDREN[1])
        for cluster in (10, 11, 12):
            link(after, cluster, 0xfff)
        chain = [25, 32, 26, 31, 27, 30, 28, 29]
        entry(root, 20, b"MOUNTW~1TMP", 32, chain[0], POOL * SECTOR, TEMP)
        for cluster, following in zip(chain, chain[1:] + [0xfff], strict=True):
            link(after, cluster, following)
            sector(after, cluster + 2)[:] = b"x" * SECTOR
        edited = b"head_settle_ms=5\n".ljust(SECTOR, b"\0")
        sector(after, profile + 2)[:] = edited
        return before, after, profile, replacement, chain, edited

    def test_replacement_requires_complete_fat_and_directory(self):
        before, after, profile, replacement, chain, edited = self.replacement()
        root = memoryview(after)[BASE + 2 * SECTOR:BASE + 4 * SECTOR]
        expected, _, free = project(before, after, before)
        self.assertEqual(free, 10)
        sector(after, profile + 2)[:] = bytes(SECTOR)
        sector(after, replacement + 2)[:] = edited
        with self.assertRaises(ValueError):
            project(before, after, before)
        link(after, replacement, 0xfff)
        with self.assertRaises(ValueError):
            project(before, after, before)
        entry(root, 6, b"BENCH   INI", 32, replacement, 17)
        with self.assertRaises(ValueError):
            project(before, after, before)
        link(after, profile, 0)
        self.assertEqual(project(before, after, before)[0], expected)
        link(after, chain[-2], replacement)
        with self.assertRaisesRegex(ValueError, "ownership"):
            project(before, after, before)

    def test_deleted_test_files_need_independent_evidence(self):
        before, after, *_ = self.replacement()
        expected = project(before, after, before)
        history = [(b"TESTFILLTMP", 33, SECTOR), (b"TESTSAVETMP", 0, 0)]
        root = memoryview(after)[BASE + 2 * SECTOR:BASE + 4 * SECTOR]
        root[14 * ENTRY:23 * ENTRY] = bytes(root[12 * ENTRY:21 * ENTRY])
        for slot, (alias, cluster, length) in enumerate(history, 12):
            entry(root, slot, b"\xe5" + alias[1:], 32, cluster, length)
        residuals = {33: b"z" * SECTOR}
        sector(after, 35)[:] = residuals[33]
        captured = bytes(after)
        with self.assertRaises(ValueError):
            project(before, after, before)
        self.assertEqual(replay_deleted(before, after, before, history, residuals), expected)
        self.assertEqual(after, captured)
        for bad in ({}, {33: bytes(SECTOR)}, {25: b"x" * SECTOR}, {1: bytes(SECTOR)}):
            with self.assertRaises(ValueError):
                replay_deleted(before, after, before, history, bad)
        for offset in (12 * ENTRY, 12 * ENTRY + 11, 13 * ENTRY + 28, 14 * ENTRY, 23 * ENTRY):
            root[offset] ^= 1
            with self.assertRaises(ValueError):
                replay_deleted(before, after, before, history, residuals)
            root[offset] ^= 1

    def test_low_space_and_overlap_replay(self):
        before, after, *_ = self.replacement()
        expected = project(before, after, before)
        root = memoryview(after)[BASE + 2 * SECTOR:BASE + 4 * SECTOR]
        root[19 * ENTRY:28 * ENTRY] = bytes(root[12 * ENTRY:21 * ENTRY])
        for slot, size in zip((12, 14, 16), (8192, 8704, 9216), strict=True):
            entry(root, slot, b"\xe5ESTFILLTMP", 32, 25, size)
        entry(root, 13, b"\xe5ESTSAVETMP", 32, 13, 513)
        for slot in (15, 17):
            entry(root, slot, b"\xe5ESTSAVETMP", 32, 0, 0)
        entry(root, 18, b"\xe5VERLAP TMP", 32, 13, 3170)
        for cluster in range(33, 41):
            sector(after, cluster + 2)[:] = (bytes(range(13, 256)) + bytes(range(13))) * 2
        stream = bytearray()
        for size in (1, 2, 31, 63, 64, 65, 127, 128, 129, 511):
            stream.extend((size + offset * 37) % 256 for offset in range(size))
        after[BASE + 15 * SECTOR:BASE + 17 * SECTOR] = stream[:2 * SECTOR]
        self.assertEqual(replay_low_space(before, after, before), expected)
        for cluster in (13, 14, *range(33, 41)):
            index = cluster + 2
            sector(after, index)[-1] ^= 1
            with self.assertRaisesRegex(ValueError, "unknown residual"):
                replay_low_space(before, after, before)
            sector(after, index)[-1] ^= 1

    def test_partial_root_and_protected_data(self):
        base = bytes(BASE + 52 * SECTOR)
        for index in (3, 4, 8, 17, 26, 43, 51):
            trial = bytearray(base)
            sector(trial, index)[0] = 1
            with self.assertRaises(ValueError):
                project(base, trial, base)


if __name__ == "__main__":
    unittest.main()
