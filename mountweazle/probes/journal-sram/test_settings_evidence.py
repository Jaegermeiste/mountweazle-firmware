# SPDX-License-Identifier: MIT
"""Host-only checks for the private ARM evidence container."""
import contextlib
import hashlib
import io
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch
import zlib

import settings_evidence as evidence

BLANK = b"\xff" * 2048
FIRST = b"MW" + BLANK[2:]
SECOND = b"MWCFprivate" + BLANK[11:]


def pair(first=FIRST, second=SECOND, *, magic=b"MWTE", version=1, page=2048):
    body = struct.pack("<4sHH", magic, version, page) + first + second
    return body + struct.pack("<I", zlib.crc32(body))


class Evidence(unittest.TestCase):
    def test_exact_framing_even_with_valid_checksum(self):
        sample = pair()
        self.assertEqual(evidence.decode(sample), (FIRST, SECOND))
        for invalid in (sample[:-1], sample + b"\0", pair(magic=b"MWBK"), pair(magic=b"MWEV"),
                        pair(version=2), pair(page=1024), pair(BLANK), pair(second=BLANK)):
            with self.assertRaises(ValueError):
                evidence.decode(invalid)

    def test_both_markers_must_be_erased(self):
        for marker in (b"\0\0", b"\xff\0", b"\0\xff"):
            damaged = FIRST[:-2] + marker
            for invalid in (pair(damaged), pair(second=damaged)):
                with self.assertRaises(ValueError):
                    evidence.decode(invalid)

    def test_corruption_in_either_page_or_checksum(self):
        for offset in (8, 2055, 2056, 4103, 4104, 4107):
            damaged = bytearray(pair())
            damaged[offset] ^= 1
            with self.assertRaises(ValueError):
                evidence.decode(damaged)

    def test_preserve_once_and_display_only_digests(self):
        with tempfile.TemporaryDirectory() as directory, patch.dict("os.environ", MW_EVIDENCE_DIR=directory):
            path = Path(directory) / "prod-interrupted.mwte"
            with self.assertRaises(ValueError):
                evidence.preserve("prod", b"invalid")
            self.assertFalse(path.exists())
            evidence.preserve("prod", pair())
            with self.assertRaises(FileExistsError):
                evidence.preserve("prod", pair(SECOND, FIRST))
            with patch.object(sys, "argv", ["inspect", str(path)]), contextlib.redirect_stdout(io.StringIO()) as output:
                evidence.main()
            self.assertEqual(output.getvalue().splitlines(), [
                f"slot {i}  2048 bytes  SHA-256 {hashlib.sha256(data).hexdigest()}"
                for i, data in enumerate((FIRST, SECOND))
            ])
            self.assertEqual(path.read_bytes(), pair())


if __name__ == "__main__":
    unittest.main()
