# SPDX-License-Identifier: MIT
"""Offline observer format and counter rollover tests."""
import unittest

from reset_trace import SLOTS, TIMER_MASK, WORD_MASK, decode


class TraceTests(unittest.TestCase):
    def test_timer_and_heartbeat_rollover(self):
        rows = list(decode([
            "other observer output",
            f"event 64 10 {WORD_MASK} 0 0 0 0x400",
            f"event 65 {TIMER_MASK - 16} 1 0x680 0x280a0180 0x12060080 0xa58400",
        ]))
        self.assertEqual(rows[1], "65 min_us=1.000 turns_mod32=2 daddr=a5 istr=8400 "
                         "setup=80/06 floppy=28/lun1/len10/flags80 diag=12/lun0/len6/flags80")

    def test_gaps_are_never_timed(self):
        first = "event 1 1 2 0 0 0 1024"
        last = "event 4 0 4 0 0 0 1024"
        self.assertIn(" gap ", list(decode([first, last]))[-1])
        for capture in ([], [first, first], [last, first], ["event 1 2"],
                        [first.replace("1024", "0")], [first.replace("1024", "-1")],
                        [f"event {index + 1} 1 2 0 0 0 1024" for index in range(SLOTS + 1)]):
            with self.assertRaises(ValueError):
                list(decode(capture))


if __name__ == "__main__":
    unittest.main()
