# SPDX-License-Identifier: MIT
import unittest
import screen_restarts as screen


def row(initial, variation):
    out = bytearray(initial.to_bytes(2, 'little'))
    for i in range(screen.INTERVALS):
        initial = (initial + variation(i)) % 65536
        out.extend(initial.to_bytes(2, 'little'))
    return bytes(out)


class RestartScreen(unittest.TestCase):
    def test_truncation_and_bound(self):
        one = row(0, lambda i: i)
        for raw in (b'', one, one * 2 + b'x', one * (screen.MAX_RESTARTS + 1)):
            with self.assertRaises(ValueError):
                screen.screen(raw)

    def test_phase_offset_cannot_hide_repeated_or_periodic_intervals(self):
        def periodic(i):
            return 5400 + i % 3
        result = screen.screen(row(0, periodic) + row(65535, periodic))
        self.assertEqual(result['min_ticks'], 5400)
        self.assertEqual(result['max_ticks'], 5402)
        self.assertEqual(result['fixed_columns'], screen.INTERVALS)
        self.assertEqual(result['flags'], ['repeated prefix', 'repeated restart',
                                           'short periodic sequence'])

    def test_stuck_or_common_start(self):
        raw = row(3, lambda i: 0) + row(4, lambda i: max(0, i - 100))
        self.assertIn('zero interval', screen.screen(raw)['flags'])
        self.assertIn('repeated prefix', screen.screen(raw)['flags'])

    def test_deterministic_counterexample_never_qualifies(self):
        raw = row(1, lambda i: 5000 + i) + row(23, lambda i: 5001 + i)
        result = screen.screen(raw)
        self.assertEqual(result['flags'], [])
        self.assertEqual(result['qualification'], 'unassessed')
