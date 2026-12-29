# SPDX-License-Identifier: MIT
"""Bounded USB replay chronology. Counters describe the named source only."""
from collections import Counter, deque
from copy import deepcopy
import json
from pathlib import Path

EVENT_LIMIT = 256
START_EVENTS = 64
MODULUS = 1 << 32


class ServiceTimes:
    """Summarize complete synchronous IRQ calls before the raw window rolls over."""
    def __init__(self):
        self.recent = deque(maxlen=3)
        self.endpoints = {}

    def observe(self, event):
        self.recent.append(event)
        if event["kind"] != "foreground" or len(self.recent) < 3:
            return
        irq, published, done = self.recent
        ep = irq["endpoint"]
        if (irq["kind"] != "irq" or published["kind"] != "published"
                or ep is None or ep != published["endpoint"] or ep != done["endpoint"]
                or irq["sequence"] + 1 != published["sequence"]
                or published["sequence"] + 1 != done["sequence"]):
            return
        start, middle, end = (row["wrap"] * MODULUS + row["counter"] for row in self.recent)
        entry = self.endpoints.setdefault(str(ep), {"samples": 0})
        entry["samples"] += 1
        for name, ticks in (("handler", middle - start), ("service", end - middle),
                            ("combined", end - start)):
            stats = entry.setdefault(name, dict(total=0, minimum=ticks, maximum=ticks))
            stats["total"] += ticks
            stats["minimum"] = min(stats["minimum"], ticks)
            stats["maximum"] = max(stats["maximum"], ticks)


class Timeline:
    def __init__(self, source="thumb-instructions"):
        self.source = source
        self.start = []
        self.records = deque(maxlen=EVENT_LIMIT - START_EVENTS)
        self.counts = Counter()
        self.service = ServiceTimes()
        self.sequence = self.ticks = self.wraps = self.lost = 0

    def advance(self, elapsed):
        if not 0 <= elapsed < MODULUS:
            raise ValueError("ambiguous elapsed time")
        wraps, self.ticks = divmod(self.ticks + elapsed, MODULUS)
        self.wraps += wraps

    def emit(self, kind, elapsed=0, endpoint=None, setup=None, missed=0):
        if not 0 <= elapsed < MODULUS or missed < 0:
            raise ValueError("ambiguous elapsed time or loss")
        if endpoint is not None and not 0 <= endpoint <= 15:
            raise ValueError("invalid endpoint")
        if setup is not None and (endpoint != 0 or len(setup) != 2 or
                                  any(type(byte) is not int or not 0 <= byte <= 255 for byte in setup)):
            raise ValueError("expected request type and code on EP0")
        self.sequence += 1 + missed
        self.lost += missed + int(len(self.records) == self.records.maxlen)
        self.advance(elapsed)
        self.counts[kind] += 1
        window = self.start if len(self.start) < START_EVENTS else self.records
        event = dict(sequence=self.sequence, kind=kind, endpoint=endpoint,
                     setup=setup, counter=self.ticks, wrap=self.wraps, gap=missed)
        self.service.observe(event)
        window.append(event)

    def report(self):
        return dict(source=self.source, host_time=None, bits=32, lost=self.lost,
                    service=deepcopy(self.service.endpoints),
                    counts=dict(self.counts), events=self.start + list(self.records))

    def save(self, folder, build):
        folder = Path(folder)
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"{build}-usb.json").write_text(json.dumps(dict(build=build, **self.report()), indent=2) + "\n")
