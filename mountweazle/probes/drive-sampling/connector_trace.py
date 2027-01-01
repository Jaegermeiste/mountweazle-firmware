# SPDX-License-Identifier: MIT
"""Offline screen for complete, run-length encoded controller-side captures."""
from dataclasses import dataclass

# Bits 0..6 are J1 pins 10, 12, 14, 16, 20, 22, 24. Bit 7 is NRST.
IDLE, SELECT_14, SELECT_12, RESET = 0xFF, 0xFB, 0xFD, 0x7F
# Provisional bounds in ns for this fixture, not mechanism specifications.
LEAD, DEADLINE, TAIL = 500_000, 70_000_000, 1_000_000_000


@dataclass(frozen=True)
class Span:
    start_ns: int
    end_ns: int
    high: int


def screen(spans, interrupted_pin):
    """Return observed select-low and reset-low durations in integer ns."""
    if type(interrupted_pin) is not int or interrupted_pin not in (12, 14):
        raise ValueError("expected controller select pin")
    if type(spans) is not tuple or not 4 <= len(spans) <= 7:
        raise ValueError("expected complete, merged trace")

    end = 0
    for span in spans:
        if (type(span) is not Span or type(span.start_ns) is not int
                or type(span.end_ns) is not int or type(span.high) is not int
                or span.start_ns != end or not end < span.end_ns <= 10_000_000_000):
            raise ValueError("incomplete or unordered time coverage")
        end = span.end_ns

    # Pin 12 follows a completed pin 14 selection and a dead interval.
    prefix = (IDLE,) if interrupted_pin == 14 else (IDLE, SELECT_14, IDLE)
    if tuple(s.high for s in spans[:len(prefix)]) != prefix or spans[0].end_ns < LEAD:
        raise ValueError("initial idle or select order")
    if interrupted_pin == 12:
        for span, nominal in ((spans[1], 1_280_000), (spans[2], 640_000)):
            if abs(span.end_ns - span.start_ns - nominal) > 10_000:
                raise ValueError("first selection or handoff timing")

    # No other line can go low. An exception can release before reset,
    # or reset itself can remove selection. Require idle by reset release.
    select = SELECT_14 if interrupted_pin == 14 else SELECT_12
    rest = spans[len(prefix):]
    levels = tuple(s.high for s in rest)
    if levels == (select, IDLE, RESET, IDLE):
        released, reset = rest[1].start_ns, rest[2].start_ns
    elif levels == (select, RESET, IDLE):
        released = reset = rest[1].start_ns
    elif levels == (select, select & RESET, RESET, IDLE):
        released, reset = rest[2].start_ns, rest[1].start_ns
    else:
        raise ValueError("unsafe line, missing release or extra transition")

    if max(reset, released) - spans[1].start_ns > DEADLINE:
        raise ValueError("late reset or release")
    pulse = rest[-1].start_ns - reset
    if not 20_000 <= pulse <= 1_000_000 or end - rest[-1].start_ns < TAIL:
        raise ValueError("reset pulse or idle tail")
    return released - rest[0].start_ns, pulse
