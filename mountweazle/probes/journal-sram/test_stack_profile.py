# SPDX-License-Identifier: MIT
"""Run directly with Python, without a device or emulator."""
import unittest
from contextlib import redirect_stdout
from io import StringIO
from stack_profile import Profile, THREAD_BYTES, budget


class StackTests(unittest.TestCase):
    def test_inclusive_limits(self):
        self.assertEqual([budget(percent, 100) for percent in (69, 70, 79, 80, 100)],
                         ["ok", "warning", "warning", "error", "error"])
        with self.assertRaises(ValueError):
            budget(0, 0)

    def test_peak_survives_unwind_and_sibling(self):
        trace = Profile(THREAD_BYTES, "00000100 T entry\n00000200 t child")
        for used, pc in [(0, 256), (20, 258), (8, 512), (40, 514), (0, 256), (32, 258)]:
            trace.sample(THREAD_BYTES - used, pc)
        trace.finish("entry")
        self.assertEqual(trace.peaks["entry"]["chain"], [["entry", 8], ["child", 32]])
        trace.begin()
        trace.sample(THREAD_BYTES, 256)
        trace.finish("entry")
        self.assertEqual(trace.peaks["entry"]["bytes"], 40)
        for sp in (-1, THREAD_BYTES + 1):
            with self.assertRaises(RuntimeError):
                trace.sample(sp, 256)

    def test_over_budget_fails_build(self):
        trace = Profile(THREAD_BYTES, "00000100 T entry")
        trace.sample(THREAD_BYTES, 256)
        trace.sample(0, 258)
        trace.finish("entry")
        with redirect_stdout(StringIO()), self.assertRaisesRegex(RuntimeError, "budget"):
            trace.report("test", "boundary")


if __name__ == "__main__":
    unittest.main()
