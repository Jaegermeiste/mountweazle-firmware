# SPDX-License-Identifier: MIT
"""Offline probes must never pass after Python removes their checks."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


PROBES = Path(__file__).resolve().parents[3] / "mountweazle" / "probes"


class ProbeAssertions(unittest.TestCase):
    def test_optimized_erase_boundaries(self):
        result = subprocess.run(
            [sys.executable, "-B", "-O", "-c",
             "from check_flash_envelope import boundaries; boundaries()"],
            cwd=Path(__file__).resolve().parent, capture_output=True,
            text=True, timeout=10,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("erase boundary checks require enabled assertions", result.stderr)

    def test_optimized_interpreter_stops_before_build(self):
        with tempfile.TemporaryDirectory() as root:
            output = Path(root) / "image"
            for script, args in (
                ("diagnostic-volume/image.py", [str(output)]),
                ("journal-sram/probe_window.py", []),
                ("journal-sram/probe_window.py", ["--compare-size"]),
                ("journal-sram/probe_window.py", ["--emulate"]),
            ):
                with self.subTest(script=script, args=args):
                    result = subprocess.run(
                        [sys.executable, "-B", "-O", PROBES / script, *args],
                        cwd=root, capture_output=True, text=True, timeout=10,
                    )
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn("require enabled assertions", result.stderr)
                    self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
