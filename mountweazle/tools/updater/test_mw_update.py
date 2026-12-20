# SPDX-License-Identifier: MIT
import contextlib
import io
from dataclasses import replace
import json
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

import mw_update as mw


def fixture(size=131072):
    return struct.pack("<II", 0x20000400, 0x08004009) + b"\x55" * (size - 8)


def digest(blob):
    return mw.SHA(blob).hexdigest()


class Offline(unittest.TestCase):
    def setUp(self):
        self.blob = mw.pack(fixture(), "1.8-mw.1-dev")
        self.trusted = digest(self.blob)

    def test_library_framing_and_no_hardware(self):
        with patch.object(mw.usb.Unit, "__init__", side_effect=AssertionError):
            for size, end in [(12, 0x08004800), (49152, 0x08010800),
                              (65524, 0x08014000), (65536, 0x08014800),
                              (131072, 0x08024800)]:
                blob = mw.pack(fixture(size), "1.8-mw.2-rc.1")
                result = mw.simulate(blob, digest(blob))
                self.assertEqual(int(result["erase_end"], 16), end)
                self.assertEqual(result["transfer_bytes"], size + 8)
                self.assertEqual(result["image_sha256"], digest(fixture(size)))
                self.assertEqual(result["simulated_readback"], "matched")

    def test_no_erase_before_integrity_and_geometry(self):
        with patch.object(mw, "OfflineUnit", side_effect=AssertionError):
            for field in vars(mw.Target()):
                with self.assertRaises(mw.Rejected):
                    mw.simulate(self.blob, self.trusted, replace(mw.Target(), **{field: 0}))
            for i in range(mw.HEADER.size):
                bad = bytearray(self.blob)
                bad[i] ^= 1
                with self.assertRaises(mw.Rejected):
                    mw.simulate(bad, self.trusted)
            for bad in [self.blob[:-1], self.blob + b"x", b"GWUP", b"", self.blob[::-1]]:
                with self.assertRaises(mw.Rejected):
                    mw.simulate(bad, digest(bad))
            for i in [0, 4, 5, 6, 22, 26, 30, 34, 38, 42, 74, -1, -8, -9]:
                bad = bytearray(self.blob)
                bad[i] ^= 1
                with self.assertRaises(ValueError):
                    mw.simulate(bad, digest(bad))

    def test_footer_rejection_even_with_matching_hash(self):
        for pos in (-1, -8, -6, -4):
            entry = bytearray(self.blob[mw.HEADER.size:])
            entry[pos] ^= 1
            if pos != -1:
                entry[-2:] = struct.pack(">H", mw.CRC(entry[:-2]))
            bad = self.blob[:mw.HEADER.size-32] + mw.SHA(entry).digest() + entry
            with self.assertRaisesRegex(mw.Rejected, "footer"):
                mw.simulate(bad, digest(bad))

    def test_no_retry_on_interruption(self):
        faults = ["short", "timeout", "readback", "reject", "truncated", "crc",
                  "wrong_echo", "lost_command_ack"]
        faults += [("erase", p) for p in range(16384, 149504, 2048)]
        faults += [("cut", n) for n in (0, 2, 4, 8, 65534, 65536, 131072, 131078, 131080)]
        for fault in faults:
            with self.subTest(fault=fault), patch.object(
                    mw, "OfflineUnit", wraps=mw.OfflineUnit) as unit:
                with self.assertRaises(mw.Rejected):
                    mw.simulate(self.blob, self.trusted, fault=fault)
                unit.assert_called_once()

    def test_explicit_shorter_recovery_preserves_stale_tail_and_stores(self):
        short = mw.pack(fixture(49152), "1.8-mw.1-dev")
        memory = bytearray(b"Z" * mw.FLASH)
        mw.simulate(self.blob, self.trusted, memory=memory)
        previous = bytes(memory)
        with self.assertRaises(mw.Rejected):
            mw.simulate(short, digest(short), fault=("cut", 4), memory=memory)
        # The current loader's SP-only handoff test can see a nonblank
        # initial SP with a still-erased reset vector after a torn update.
        self.assertEqual(memory[mw.APP:mw.APP+8], bytes.fromhex("00040020 ffffffff"))
        self.assertEqual(memory[mw.STORE:], previous[mw.STORE:])
        # Separate explicit rehearsal, never an automatic retry.
        mw.simulate(short, digest(short), memory=memory)
        end = 0x08010800 - mw.BASE
        self.assertEqual(memory[end:], previous[end:])
        self.assertEqual(memory[end:end+8], b"\x55" * 8)
        self.assertEqual(memory[:mw.APP], previous[:mw.APP])
        self.assertEqual(memory[mw.APP:mw.APP+49152], fixture(49152))

    def test_image_and_version_bounds(self):
        for raw in [b"", fixture(13), fixture(131076), bytes(16),
                    struct.pack("<II", 0x20000004, 0x08004009) + bytes(4),
                    struct.pack("<II", 0x20000400, 0x0800400d) + bytes(4),
                    struct.pack("<II", 0x20000400, 0x08004008) + bytes(4)]:
            with self.assertRaises(mw.Rejected):
                mw.pack(raw, "1.8-mw.1")
        for label in ["1.9-mw.1", "1.8", "1.8-mw.0", "1.8-mw.1-alpha", "1.8-mw."+"1"*45]:
            with self.assertRaises(mw.Rejected):
                mw.pack(fixture(16), label)

    def test_cli_roundtrip_and_no_clobber(self):
        with tempfile.TemporaryDirectory() as work, contextlib.redirect_stdout(io.StringIO()) as out, \
                contextlib.redirect_stderr(io.StringIO()) as errors:
            raw, pkg = Path(work)/"image.bin", Path(work)/"offline.mwu"
            raw.write_bytes(fixture())
            args = ["pack", str(raw), str(pkg), "--version", "1.8-mw.1-dev"]
            self.assertEqual(mw.main(args), 0)
            self.assertEqual(json.loads(out.getvalue())["sha256"], self.trusted)
            self.assertEqual(mw.main(args), 1)
            self.assertEqual(pkg.read_bytes(), self.blob)
            for action in ["inspect", "simulate"]:
                for sha, code in [(self.trusted, 0), ("0"*64, 1)]:
                    out.seek(0)
                    out.truncate()
                    self.assertEqual(mw.main([action, str(pkg), "--sha256", sha]), code)
                    if code:
                        self.assertEqual(out.getvalue(), "")
                        self.assertNotIn(sha, errors.getvalue())
                    else:
                        self.assertEqual(json.loads(out.getvalue())["sha256"], digest(pkg.read_bytes()))


if __name__ == "__main__":
    unittest.main()
