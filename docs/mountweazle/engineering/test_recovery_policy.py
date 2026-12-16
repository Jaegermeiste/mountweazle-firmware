"""Host acceptance fixture for the M0 recovery policy. No device I/O."""
import hashlib
from pathlib import Path
import struct
import tempfile
import unittest

from check_flash_envelope import (APP, BASE, FLASH_END, GUARD, PAGE, PERSIST,
                                  STOCK_ERASE_LIMIT, packaged_erase_end)

# Synthetic settings set: schema, board profile, active generation, selected
# mechanism profile and its write-protection flag. No journal or live requests.
SETTINGS = struct.Struct("<BBIBB")
FACTORY_DEFAULT = (1, 4, 0, 1, 1)
CONFIRMATION = "ERASE THIS TEST BOARD AND LOSE LOCAL DATA"


def verified_settings(file, expected_digest):
    """Compare off-device bytes to a digest retained from the approved snapshot."""
    data = file.read_bytes()
    if len(data) != SETTINGS.size or hashlib.sha256(data).digest() != expected_digest:
        raise ValueError("Backup does not match the captured settings set")
    schema, board, generation, profile, protected = SETTINGS.unpack(data)
    if (schema, board) != (1, 4) or profile not in (1, 2) or protected not in (0, 1):
        raise ValueError("Incompatible settings or profile")
    return schema, board, generation, profile, protected


class RecoveryFixture:
    """One synthetic board. Erase and restore act only on in-memory state."""

    def __init__(self):
        self.settings = (1, 4, 7, 2, 1)
        self.pending = ["synthetic request"]
        self.owner = "native"

    def prepare_planned_erase(self, file):
        digest = hashlib.sha256(SETTINGS.pack(*self.settings)).digest()
        verified_settings(file, digest)
        self.erase()
        return digest

    def factory_reset(self, confirmation):
        if confirmation != CONFIRMATION:
            raise ValueError("Explicit loss confirmation required")
        self.erase()

    def erase(self):
        self.settings = FACTORY_DEFAULT
        self.pending.clear()
        self.owner = None

    def restore(self, file, digest):
        self.settings = verified_settings(file, digest)


class LayoutTests(unittest.TestCase):
    def test_layout(self):
        self.assertEqual((APP-BASE, GUARD-APP, PERSIST-GUARD), (16384, 131072, 2048))
        self.assertEqual(PERSIST, 0x08024800)
        self.assertEqual(STOCK_ERASE_LIMIT, 0x08010800)
        self.assertEqual(FLASH_END-PERSIST, 55*PAGE)
        self.assertEqual(packaged_erase_end(b"GW", 49152+8), STOCK_ERASE_LIMIT)
        self.assertEqual(packaged_erase_end(b"GW", 49152), 0x08010000)
        self.assertEqual(packaged_erase_end(b"BL", 16384), APP)
        for role, size in [(b"GW", 49164), (b"GW", 49159), (b"GW", 8),
                           (b"BL", 16388), (b"??", 12)]:
            with self.subTest(role=role, size=size), self.assertRaises(ValueError):
                packaged_erase_end(role, size)


class SettingsTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.file = Path(directory.name) / "settings.bin"
        self.board = RecoveryFixture()
        self.original = self.board.settings
        self.snapshot = SETTINGS.pack(*self.original)

    def test_round_trip(self):
        self.file.write_bytes(self.snapshot)
        digest = self.board.prepare_planned_erase(self.file)
        self.assertEqual(self.board.settings, FACTORY_DEFAULT)
        self.board.restore(self.file, digest)
        self.assertEqual(self.board.settings, self.original)
        self.assertEqual(self.board.pending, [])
        self.assertIsNone(self.board.owner)

    def test_refuse_erase_without_current_readable_backup(self):
        with self.assertRaises(FileNotFoundError):
            self.board.prepare_planned_erase(self.file)
        for invalid in [self.snapshot[:-1], self.snapshot + b"x", SETTINGS.pack(1, 4, 6, 2, 1)]:
            self.file.write_bytes(invalid)
            with self.assertRaises(ValueError):
                self.board.prepare_planned_erase(self.file)
        self.assertEqual(self.board.settings, self.original)
        self.assertEqual(self.board.pending, ["synthetic request"])

    def test_restore_rechecks_digest_and_semantics(self):
        self.file.write_bytes(self.snapshot)
        digest = self.board.prepare_planned_erase(self.file)
        self.file.write_bytes(SETTINGS.pack(1, 4, 6, 2, 1))
        with self.assertRaises(ValueError):
            self.board.restore(self.file, digest)
        for invalid in [(2, 4, 7, 2, 1), (1, 5, 7, 2, 1), (1, 4, 7, 3, 1), (1, 4, 7, 2, 2)]:
            data = SETTINGS.pack(*invalid)
            self.file.write_bytes(data)
            with self.assertRaises(ValueError):
                self.board.restore(self.file, hashlib.sha256(data).digest())
        self.assertEqual(self.board.settings, FACTORY_DEFAULT)
        self.assertEqual(self.board.pending, [])

    def test_reset_requires_explicit_loss_confirmation(self):
        for reply in [None, "", "yes"]:
            with self.assertRaises(ValueError):
                self.board.factory_reset(reply)
        self.assertEqual(self.board.settings, self.original)
        self.board.factory_reset(CONFIRMATION)
        self.assertEqual(self.board.settings, FACTORY_DEFAULT)
        self.assertIsNone(self.board.owner)
        self.assertEqual(self.board.pending, [])


if __name__ == "__main__":
    unittest.main()
