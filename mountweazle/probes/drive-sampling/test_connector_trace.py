# SPDX-License-Identifier: MIT
"""Synthetic digital spans, never presented as captured hardware evidence."""
import unittest
from dataclasses import replace

from connector_trace import Span, screen


def trace(pin, release):
    events = [(0, 255), (640_000, 251)]
    if pin == 12:
        events.extend([(1_920_000, 255), (2_560_000, 253)])
    if release < 50_000_000:
        events.append((release, 255))
    elif release > 50_000_000:
        events.append((50_000_000, 123 if pin == 14 else 125))
    events.append((max(50_000_000, release), 127))
    events.append((50_030_000, 255))
    ends = [time for time, _ in events[1:]] + [1_050_030_000]
    return tuple(Span(start, end, mask) for (start, mask), end in zip(events, ends))


class ConnectorTrace(unittest.TestCase):
    def test_release_order(self):
        for pin, start in ((14, 640_000), (12, 2_560_000)):
            for release in (start + 1000, 50_000_000, 50_001_000):
                spans = trace(pin, release)
                self.assertEqual(screen(spans, pin), (release - start, 30_000))
                with self.assertRaises(ValueError):
                    screen(spans, 26 - pin)

    def test_each_line_at_each_stage(self):
        for pin in (14, 12):
            spans = trace(pin, 50_001_000)
            for index, span in enumerate(spans):
                for bit in range(8):
                    damaged = replace(span, high=span.high ^ (1 << bit))
                    with self.subTest(pin=pin, index=index, bit=bit), self.assertRaises(ValueError):
                        screen(spans[:index] + (damaged,) + spans[index + 1:], pin)

    def test_short_reassertion_in_tail(self):
        spans = trace(14, 50_000_000)
        tail = spans[-1]
        for active in (251, 253, 191, 127):
            glitch = (replace(tail, end_ns=60_000_000), Span(60_000_000, 60_000_100, active),
                      replace(tail, start_ns=60_000_100))
            with self.assertRaises(ValueError):
                screen(spans[:-1] + glitch, 14)

    def test_timing_and_coverage(self):
        spans = trace(12, 50_000_000)
        for index, delta in ((1, -150_000), (2, 10_001), (3, -10_001),
                             (4, 20_000), (5, 1_000_000)):
            edge = spans[index].start_ns + delta
            bad = list(spans)
            bad[index - 1] = replace(bad[index - 1], end_ns=edge)
            bad[index] = replace(bad[index], start_ns=edge)
            with self.assertRaises(ValueError):
                screen(tuple(bad), 12)
        for last in (replace(spans[-1], start_ns=50_030_001),
                     replace(spans[-1], start_ns=50_029_999),
                     replace(spans[-1], end_ns=1_050_029_999),
                     replace(spans[-1], high=255.0)):
            with self.assertRaises(ValueError):
                screen(spans[:-1] + (last,), 12)
        for shift in (20_640_000, 20_640_001):
            delayed = tuple(Span(s.start_ns + (shift if i >= 4 else 0),
                                 s.end_ns + (shift if i >= 3 else 0), s.high)
                            for i, s in enumerate(spans))
            if shift == 20_640_000:
                self.assertEqual(screen(delayed, 12), (68_080_000, 30_000))
            else:
                with self.assertRaises(ValueError):
                    screen(delayed, 12)


if __name__ == "__main__":
    unittest.main()
