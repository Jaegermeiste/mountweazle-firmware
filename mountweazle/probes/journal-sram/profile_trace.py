# SPDX-License-Identifier: MIT
"""Opt-in profiling of paired Thumb replays. Never serialize guest data."""
from bisect import bisect_right
from collections import Counter, deque
from functools import lru_cache
import json
from pathlib import Path
import time

import unicorn as uc
from unicorn import arm_const as arm

CONTEXT = 16
MAX_TARGETS = 64
MAX_PATHS = 2048
MAX_DEPTH = 64
MAX_WRITES = 32_768
REGISTERS = [arm.UC_ARM_REG_R0 + index for index in range(13)] + [
    arm.UC_ARM_REG_LR, arm.UC_ARM_REG_SP, arm.UC_ARM_REG_PC, arm.UC_ARM_REG_XPSR,
    arm.UC_ARM_REG_MSP, arm.UC_ARM_REG_PSP, arm.UC_ARM_REG_CONTROL,
    arm.UC_ARM_REG_PRIMASK, arm.UC_ARM_REG_BASEPRI, arm.UC_ARM_REG_FAULTMASK]


class Divergence(RuntimeError):
    """Only safe field names, never the compared values."""


class Symbols:
    """Resolve only covered instructions from nm -nSC. Gaps are unknown."""
    def __init__(self, listing):
        self.functions = {}
        for line in listing.splitlines():
            fields = line.split(None, 3)
            if len(fields) == 4 and fields[2] in ("t", "T"):
                start, size = (int(number, 16) for number in fields[:2])
                if size:
                    self.functions[start] = (start + size, fields[3][:128])
        self.starts = sorted(self.functions)

    def lookup(self, pc):
        index = bisect_right(self.starts, pc) - 1
        if index >= 0:
            start = self.starts[index]
            end, name = self.functions[start]
            if pc < end:
                return start, name
        return None, "unknown"


class Trace:
    """Charge each observed instruction once, including across recursive calls."""
    def __init__(self, symbols):
        self.symbols = symbols
        self.recent = deque(maxlen=CONTEXT)
        self.flags = set()
        self.blocks = Counter()
        self.calls = Counter()
        self.own = Counter()
        self.inclusive = Counter()
        self.traffic = Counter()
        self.heat = {}
        self.stack = []
        self.path_ids = {}
        self.paths = []
        self.unattributed = 0
        self.site = None
        self.ret = None
        self.total = 0
        self.last = None
        self.phase = Counter()
        self.current_phase = "compute"
        self.delay_us = 0
        self.watchdog_units = 0
        self.access = "off"

    def install(self, cpu, regions, access):
        # Cache disassembly only within this immutable-code trial. Thumb BL
        # and BLX register are the linking branches used by this M-class link.
        @lru_cache(maxsize=8192)
        def decode(pc, size):
            start, name = self.symbols.lookup(pc)
            raw = int.from_bytes(cpu.mem_read(pc, size), "little")
            link = (size == 4 and raw & 0xd000f800 == 0xd000f000 or
                    size == 2 and raw & 0xff87 == 0x4780)
            return start, name, pc + size if link else None

        def instruction(machine, pc, size, data):
            self.last = pc
            self.recent.append(pc)
            if size not in (2, 4):
                self.flags.add("invalid-width")
                return
            start, name, following = decode(pc, size)
            self.visit(pc, start, name, following)

        def block(machine, pc, size, data):
            self.blocks[pc] += 1

        def memory(machine, access, address, size, value, region):
            owner = self.stack[-1][1] if self.stack else "unknown"
            action = "read" if access == uc.UC_MEM_READ else "write"
            first, length, stride, bins = self.heat[region]
            # Split cross-bin accesses. Only count bytes inside the selected range.
            offset, end = max(0, address - first), min(length, address + size - first)
            while offset < end:
                index = offset // stride
                stop = min(end, (index + 1) * stride)
                bins[action][index] += stop - offset
                self.traffic[owner, region, action] += stop - offset
                offset = stop

        cpu.hook_add(uc.UC_HOOK_CODE, instruction)
        cpu.hook_add(uc.UC_HOOK_BLOCK, block)
        mask = {"read": uc.UC_HOOK_MEM_READ, "write": uc.UC_HOOK_MEM_WRITE,
                "both": uc.UC_HOOK_MEM_READ | uc.UC_HOOK_MEM_WRITE}[access]
        for label, start, size in regions:
            if not 0 < size <= 4096 or start < 0 or start + size > 2**32:
                raise ValueError("expected a narrow mapped region")
            if label in self.heat or len(self.heat) >= 16:
                raise ValueError("expected up to 16 distinct memory region labels")
            stride = (size + 63) // 64
            count = (size + stride - 1) // stride
            bins = {mode: [0] * count for mode in ("read", "write") if access in ("both", mode)}
            self.heat[label] = start, size, stride, bins
            cpu.hook_add(mask, memory, label,
                         begin=start, end=start + size - 1)

    def enter(self, start, name, return_pc, kind):
        # Keep call sites distinct even for two calls to the same outlined helper.
        parent = self.stack[-1][4] if self.stack else None
        site = self.site if kind == "call" else None
        key = parent, start, site, kind
        index = self.path_ids.get(key)
        if index is None:
            if parent == -1 or len(self.paths) >= MAX_PATHS:
                self.flags.add("path-limit")
                index = -1
            else:
                index = self.path_ids[key] = len(self.paths)
                self.paths.append(dict(parent=parent, symbol=name, address=start, site=site,
                                       kind=kind, entries=0, exclusive=0, inclusive=0))
        if index >= 0:
            self.paths[index]["entries"] += 1
        self.stack.append((start, name, return_pc, self.total, index))

    def visit(self, pc, start, name, following):
        if start is None:
            self.flags.add("unknown-symbol")
        if not self.stack or self.ret is not None:
            if len(self.stack) >= MAX_DEPTH:
                raise RuntimeError("call depth limit")
            self.enter(start, name, self.ret, "call" if self.stack else "root")
            self.calls[name] += 1
        elif self.stack[-1][2] == pc:
            self.close()
        if self.stack and start != self.stack[-1][0]:
            # A non-link transfer to a different function replaces the
            # current frame. Do not manufacture an ordinary call edge.
            self.flags.add("tail-or-unresolved")
            return_pc = self.stack[-1][2]
            self.close()
            self.enter(start, name, return_pc, "unresolved")
        index = self.stack[-1][4]
        if index >= 0:
            self.paths[index]["exclusive"] += 1
        else:
            self.unattributed += 1
        self.site = pc if following is not None else None
        self.own[name] += 1
        self.phase[self.current_phase] += 1
        self.total += 1
        self.ret = following

    def close(self):
        _, name, _, first, index = self.stack.pop()
        if index >= 0:
            self.paths[index]["inclusive"] += self.total - first
        self.inclusive[name] += self.total - first

    def report(self, complete):
        if not complete or len(self.stack) > 1 or self.ret is not None:
            self.flags.add("partial")
        while self.stack:
            self.close()
        if max(len(self.own), len(self.blocks), len(self.traffic)) > MAX_TARGETS:
            self.flags.add("truncated")
        return dict(memory_access=self.access, instructions=self.total, last_pc=self.last, recent=list(self.recent),
                    flags=sorted(self.flags), phases=dict(self.phase),
                    paths=self.paths, unattributed=self.unattributed,
                    regions=[dict(name=label, base=start, size=size, stride=stride, bins=bins)
                             for label, (start, size, stride, bins) in self.heat.items()],
                    model_flash_us=self.delay_us, watchdog_wait_units=self.watchdog_units,
                    block_visits=sum(self.blocks.values()), blocks=self.blocks.most_common(MAX_TARGETS),
                    functions=[dict(symbol=name, exclusive=count, inclusive=self.inclusive[name],
                                    calls=self.calls[name]) for name, count in self.own.most_common(MAX_TARGETS)],
                    traffic=[dict(symbol=name, region=region, access=action, bytes=count)
                             for (name, region, action), count in self.traffic.most_common(MAX_TARGETS)])


class Sample:
    """Comparable final state stays in process. Both runs observe model writes."""
    def __init__(self, symbols=None):
        self.trace = Trace(symbols) if symbols is not None else None
        self.writes = []
        self.state = {}
        self.elapsed = None

    def write(self, address, size, value):
        if len(self.writes) >= MAX_WRITES:
            raise RuntimeError("write history limit")
        self.writes.append((address, size, value))

    def execute(self, cpu, start, stop, steps, regions=(), *, access="both"):
        if self.trace:
            self.trace.install(cpu, regions, access)
            self.trace.access = access if regions else "off"
        begin = time.perf_counter_ns()
        try:
            cpu.emu_start(start | 1, stop, count=steps)
        finally:
            self.elapsed = time.perf_counter_ns() - begin
            self.pc = cpu.reg_read(arm.UC_ARM_REG_PC)

    def finish(self, cpu, store, effects):
        self.state = dict(output=cpu.reg_read(arm.UC_ARM_REG_R0),
                          registers=cpu.reg_read_batch(REGISTERS), effects=effects,
                          writes=self.writes, store=bytes(store),
                          memory=[bytes(cpu.mem_read(first, last - first + 1))
                                  for first, last, mode in cpu.mem_regions() if mode & uc.UC_PROT_WRITE])


def paired(folder, build, operation, symbols, run):
    """Each run constructs its own CPU. Never retry a failed control."""
    control, traced = Sample(), Sample(symbols)
    row = dict(build=build, operation=operation, status="control-failed")
    current = control
    try:
        run(control)
        current = traced
        row["status"] = "trace-failed"
        run(traced)
        if not control.state or not traced.state:
            raise RuntimeError("missing terminal state")
        for field, value in control.state.items():
            if value != traced.state[field]:
                row.update(status="divergence", field=field)
                if field == "registers":
                    labels = [f"r{i}" for i in range(13)] + [
                        "lr", "sp", "pc", "xpsr", "msp", "psp", "control", "primask", "basepri", "faultmask"]
                    if isinstance(traced.state[field], tuple):
                        row["changed_registers"] = [name for name, first, second in
                            zip(labels, value, traced.state[field], strict=True) if first != second]
                raise Divergence(field)
        row.update(status="matched", control_ns=control.elapsed, traced_ns=traced.elapsed,
                   model_writes=len(control.writes))
    except uc.UcError as error:
        row["unicorn_errno"] = error.errno
        raise
    finally:
        row["terminal_pc"] = getattr(current, "pc", None)
        if current.trace:
            row.update(current.trace.report(row["status"] == "matched"))
        folder = Path(folder)
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f"{build}-{operation}.json").write_text(json.dumps(row, indent=2) + "\n")
    return row
