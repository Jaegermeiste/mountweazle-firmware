# SPDX-License-Identifier: MIT
"""Instruction-level stack budgets for the split Mount-mode ARM link."""
from bisect import bisect_right
import json
import os
from pathlib import Path

THREAD_BYTES = 4096
IRQ_BYTES = 1024
GUARD_BYTES = 64
WARN_PERCENT = 70
FAIL_PERCENT = 80


def budget(used, capacity):
    if not 0 <= used <= capacity or capacity <= 0:
        raise ValueError("invalid stack measurement")
    if used * 100 >= capacity * FAIL_PERCENT:
        return "error"
    if used * 100 >= capacity * WARN_PERCENT:
        return "warning"
    return "ok"


# Model a basic eight-word frame plus at most one alignment word. No
# floating-point context, tail chaining or measured silicon latency implied.
FRAME_BYTES = 8 * 4
ALIGN_BYTES = 4


def interrupt_budget(thread_peak, handlers, *, alignment=ALIGN_BYTES):
    """First exception stacks on PSP. Nested exceptions stack on MSP."""
    if alignment not in (0, ALIGN_BYTES) or not handlers:
        raise ValueError("expected an interrupt and a valid alignment allowance")
    for used in (thread_peak, *handlers):
        if type(used) is not int or used < 0 or used % 4:
            raise ValueError("invalid SP displacement")
    frame = FRAME_BYTES + alignment
    thread = thread_peak + frame
    irq = sum(handlers) + (len(handlers) - 1) * frame
    if thread > THREAD_BYTES or irq > IRQ_BYTES:
        raise ValueError("modeled interrupt crosses stack guard")
    return dict(depth=len(handlers), frame_bytes=frame, thread_bytes=thread, irq_bytes=irq,
                thread_free=THREAD_BYTES - thread, irq_free=IRQ_BYTES - irq,
                thread_level=budget(thread, THREAD_BYTES), irq_level=budget(irq, IRQ_BYTES))


class Profile:
    """Track live SP decrements. Names describe compiled code, including inlining."""
    def __init__(self, top, listing):
        self.top = top
        self.names = {}
        for row in listing.splitlines():
            parts = row.split(None, 2)
            if len(parts) == 3 and parts[1] in ("t", "T"):
                self.names[int(parts[0], 16)] = parts[2]
        self.addresses = sorted(self.names)
        self.peaks = {}
        self.instructions = {}
        self.handler_bytes = 0
        self.handler_calls = 0
        self.begin()

    def begin(self):
        self.live = []
        self.record = []
        self.previous_pc = None
        self.sp = self.top

    def sample(self, sp, pc):
        if sp != self.sp:
            if not self.top - THREAD_BYTES <= sp <= self.top:
                raise RuntimeError(f"thread SP outside reservation: {sp:#x} at {pc:#x}")
            # A partial unwind keeps the attribution of the surviving bytes.
            owner = self.previous_pc
            while self.live and sp > self.live[-1][0]:
                _, owner = self.live.pop()
            if sp < (self.live[-1][0] if self.live else self.top):
                self.live.append((sp, owner))
            if not self.record or sp < self.record[-1][0]:
                self.record = self.live.copy()
            self.sp = sp
        self.previous_pc = pc

    def finish(self, name):
        last = self.top
        frames = []
        for sp, pc in self.record:
            index = bisect_right(self.addresses, pc) - 1 if pc is not None else -1
            symbol = self.names[self.addresses[index]] if index >= 0 else "unknown"
            if frames and frames[-1][0] == symbol:
                frames[-1][1] += last - sp
            else:
                frames.append([symbol, last - sp])
            last = sp
        used = self.top - last
        if name not in self.peaks or used > self.peaks[name]["bytes"]:
            self.peaks[name] = dict(bytes=used, chain=frames, level=budget(used, THREAD_BYTES))

    def report(self, build, protocol):
        data = dict(build=build, protocol=protocol, thread_bytes=THREAD_BYTES,
                    irq_bytes=IRQ_BYTES, irq_peak=None, entries=self.peaks,
                    emulated_handler_bytes=self.handler_bytes,
                    max_thumb_instructions=self.instructions)
        if folder := os.getenv("MW_IRQ_REPORT") or os.getenv("MW_TRACE_REPORT"):
            peak = max(entry["bytes"] for entry in self.peaks.values())
            models = []
            if self.handler_calls:
                for depth in (1, 2):
                    models.append(interrupt_budget(peak, [self.handler_bytes] * depth))
            row = dict(build=build, protocol=protocol, handler_calls=self.handler_calls,
                       body_bytes=self.handler_bytes if self.handler_calls else None,
                       thread_peak=peak, target_irq_peak=None, models=models,
                       irq_limit=IRQ_BYTES, thread_limit=THREAD_BYTES, guard_bytes=GUARD_BYTES)
            path = Path(folder) / "interrupts"
            path.mkdir(parents=True, exist_ok=True)
            (path / f"{build}-{protocol}.json").write_text(json.dumps(row, indent=2) + "\n")
        print("Stack profile", json.dumps(data))
        if folder := os.getenv("MW_STACK_REPORT"):
            path = Path(folder)
            path.mkdir(parents=True, exist_ok=True)
            (path / f"{build}-{protocol}.json").write_text(json.dumps(data, indent=2) + "\n")
        for name, entry in self.peaks.items():
            level = entry["level"]
            if level != "ok":
                print(f"::{level}::{build} {protocol} {name} stack {entry['bytes']}/{THREAD_BYTES}")
        if any(item["level"] == "error" for item in self.peaks.values()):
            raise RuntimeError("thread stack budget exceeded")
