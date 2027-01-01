# SPDX-License-Identifier: MIT
"""Offline V4.1 PC select lines. No discovery or live adapter for this image."""
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import acquisition as ac
import sampler_adapter
import unicorn as uc
from unicorn import arm_const as arm
from test_acquisition import COUNT
from test_reset_clock import APB, HISTORY, MODES, PORT_A, PORT_B, SOURCE, Transition

# Independently model the two output latches and the disconnected bus.
PORTS = (PORT_A, PORT_B)
CONFIG = (MODES[0], MODES[3])
LATCH = (0x4001080C, 0x40010C0C)
COMMAND = (0x40010810, 0x40010C10)
MASK = (16, 512)
PUSH_PULL = (0x44424444, 0x44444424)
INPUT = 0x44444444


# Dedicated clock model. Keep it independent of DWT and CPU progress.
WDT, DIV, RELOAD, UPDATE = 0x40003000, 0x40003004, 0x40003008, 0x4000300C
DEBUG_CONTROL = 0xE0042004
ARM_SEQUENCE = ((WDT, 0xCCCC), (WDT, 0x5555), (RELOAD, 511), (WDT, 0xAAAA), (WDT, 0))


class Watchdog:
    def __init__(self, probe):
        self.probe = probe
        self.commands = []
        self.lick_history = None
        self.lick_reads = 0
        self.ready_after = 3
        self.pending = 0
        self.remaining = 0
        self.expired = False
        for page in (WDT, DEBUG_CONTROL & ~4095):
            probe.cpu.mem_map(page, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        probe.initial.update({DIV: 0, RELOAD: 4095, UPDATE: 0, DEBUG_CONTROL: 0})
        probe.put(RELOAD, 4095)

    def enable_lick(self, value):
        # CRM_CTRLSTS contains read-only reset flags and a write-one clear.
        # Reject even a write that echoes those flags back to the device.
        if value != 1 or self.lick_history is not None or self.commands:
            raise AssertionError("unsafe LICK enable")
        self.lick_history = self.probe.get(HISTORY)

    def write(self, address, value):
        probe = self.probe
        index = len(self.commands)
        closing_failed_setup = index == 3 and (address, value) == (WDT, 0)
        if (index >= len(ARM_SEQUENCE)
                or (not closing_failed_setup and (address, value) != ARM_SEQUENCE[index])
                or probe.events or any(probe.get(reg) != INPUT for reg in CONFIG)):
            raise AssertionError("unexpected watchdog access")
        self.commands.append((address, value))
        if index == 0:
            if (self.lick_history is None or self.lick_reads < self.ready_after
                    or probe.get(HISTORY) != self.lick_history | 3):
                raise AssertionError("watchdog before LICK ready")
            self.remaining = 4 * 4096
            if probe.inject == "lost-on-start":
                probe.put(HISTORY, self.lick_history)
        if address == RELOAD:
            self.pending = 3
            probe.put(UPDATE, 2)
        if index == 3 and not closing_failed_setup:
            if self.pending:
                raise AssertionError("unsynchronized reload")
            self.remaining = 4 * (probe.get(RELOAD) + 1)

    def read(self, address):
        if address == HISTORY and self.lick_history is not None and not self.commands:
            # Restore the read-only fields after Unicorn stores the bus word.
            self.lick_reads += 1
            status = self.lick_history | 1
            if self.lick_reads >= self.ready_after and self.probe.inject != "no-clock":
                status |= 2
            if self.probe.inject == "enable-lost":
                status &= ~1
            if self.probe.inject == "new-reset":
                status |= 1 << 29
            self.probe.put(HISTORY, status)

        if address in (RELOAD, DIV) and self.pending:
            raise AssertionError("read during update")
        if address == UPDATE and self.pending and self.probe.inject != "busy":
            self.pending -= 1
            if not self.pending:
                self.probe.put(UPDATE, 0)
                if self.probe.inject == "wrong-reload":
                    self.probe.put(RELOAD, 510)

    def advance(self, pulses):
        # Only the reset consequences relevant to selection. No stock boot.
        if (not self.remaining or self.probe.get(DEBUG_CONTROL) & 256
                or self.probe.get(HISTORY) & 3 != 3):
            return
        self.remaining = max(0, self.remaining - pulses)
        if self.remaining:
            return
        self.expired = True
        for mode, latch in zip(CONFIG, LATCH):
            self.probe.put(mode, INPUT)
            self.probe.put(latch, 0)
        self.probe.put(HISTORY, self.probe.get(HISTORY) | (1 << 29))


class Selection(Transition):
    def __init__(self, image, fault=None, phase=1, *, history=0x0C000000, **entry):
        super().__init__(image, post_pll_bits=0x40, history=history, **entry)
        self.drop_release = None
        self.inject = fault
        self.phase = phase
        self.events = []
        self.watch = Watchdog(self)
        self.initial.update(dict.fromkeys(LATCH, 0))

    def enter_exception(self, vector):
        # Model a completed basic exception entry, not stacking faults
        # or vector-fetch latency. Require no further stack or bus reads.
        cpu = self.cpu
        sp = (cpu.reg_read(arm.UC_ARM_REG_SP) & ~7) - 32
        nested = cpu.reg_read(arm.UC_ARM_REG_IPSR) != 0
        if ac.TOP - sp > (144 if nested else 112):
            raise AssertionError("exception stack budget")
        cpu.reg_write(arm.UC_ARM_REG_SP, sp)
        cpu.reg_write(arm.UC_ARM_REG_IPSR, vector)
        cpu.reg_write(arm.UC_ARM_REG_LR, 0xFFFFFFF1 if nested else 0xFFFFFFF9)
        return self.get(ac.BASE + 4 * vector), sp

    def stop_at_count(self, sample):
        cpu = self.cpu

        def interrupt(cpu, access, address, size, value, context):
            if value == sample:
                cpu.emu_stop()

        count = ac.MAIL + 8
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, interrupt, begin=count, end=count)
        _, entry, handler = ac.vectors(self.image)
        cpu.emu_start(entry | 1, handler, count=1500000)

    def run(self):
        # The normal completion breakpoint is deliberately separate from
        # the non-returning emergency vector. Do not accept an exception
        # or an instruction budget stop as normal completion.
        def stop(cpu, interrupt, context):
            cpu.emu_stop()

        self.cpu.hook_add(uc.UC_HOOK_INTR, stop)
        _, entry, handler = ac.vectors(self.image)
        self.cpu.emu_start(entry | 1, handler, count=1500000)
        pc = self.cpu.reg_read(arm.UC_ARM_REG_PC)
        if not ac.BASE <= pc < ac.MAIL or self.cpu.mem_read(pc, 2) != b"\x00\xbe":
            raise ValueError("missed normal stop")
        return self.get(ac.MAIL)

    def write(self, cpu, access, address, size, value, context):
        if size == 4 and address == HISTORY:
            return self.watch.enable_lick(value)
        if size == 4 and address in (WDT, RELOAD):
            return self.watch.write(address, value)
        if address not in COMMAND + CONFIG:
            return super().write(cpu, access, address, size, value, context)
        if size != 4 or self.get(APB) != 12:
            raise AssertionError("access before GPIO clocks")
        if address in CONFIG:
            unit = CONFIG.index(address)
            if value not in (PUSH_PULL[unit], INPUT):
                raise AssertionError("unrelated pin mode")
            if value != INPUT and tuple(self.watch.commands) != ARM_SEQUENCE:
                raise AssertionError("output before watchdog")
            if value != INPUT and not all(self.get(reg) & mask for reg, mask in zip(LATCH, MASK)):
                raise AssertionError("missing inactive preload")
            return

        unit = COMMAND.index(address)
        mask = MASK[unit]
        if value not in (mask, mask << 16):
            raise AssertionError("unrelated latch")
        if value == mask and self.drop_release == unit:
            return
        if value != mask:
            if self.get(ac.MAIL) != 1 or self.get(ac.GUARD) != ac.CANARY:
                raise AssertionError("select without a live guarded request")
            if (self.get(CONFIG[unit]) != PUSH_PULL[unit] or
                    not all(self.get(reg) & bit for reg, bit in zip(LATCH, MASK))):
                raise AssertionError("overlap or wrong mode")
            self.events.append((unit, True))
        elif self.get(CONFIG[unit]) == PUSH_PULL[unit] and not self.get(LATCH[unit]) & mask:
            self.events.append((unit, False))
        self.put(LATCH[unit], mask if value == mask else 0)
        if self.inject == "lost-latch" and not self.events and unit == 1:
            self.put(LATCH[unit], 0)

    def read(self, cpu, access, address, size, value, context):
        self.watch.read(address)
        if len(self.events) == self.phase and self.inject == "frozen":
            self.fault = "frozen"
        if address in PORTS:
            unit = PORTS.index(address)
            levels = 0xFFFF
            if self.get(CONFIG[unit]) == PUSH_PULL[unit] and not self.get(LATCH[unit]) & MASK[unit]:
                levels ^= MASK[unit]
            if len(self.events) == self.phase:
                if self.inject == "pause-bit":
                    self.put(DEBUG_CONTROL, 256)
                if self.inject == "lost-lick":
                    self.put(HISTORY, self.get(HISTORY) & ~2)
                if self.inject == "clock":
                    self.put(SOURCE, self.get(SOURCE) & ~(1 << 25))
                if self.inject == "guard":
                    self.put(ac.GUARD, 0)
                if self.inject == "torn" and unit == 1 and self.reads[-1] == PORT_B:
                    levels ^= 1 << 10
                if self.inject == "no-feedback":
                    levels |= MASK[unit]
                if isinstance(self.inject, tuple) and self.inject[0] == unit:
                    levels &= ~self.inject[1]
            self.put(address, levels)
        super().read(cpu, access, address, size, value, context)


class Handoff(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.root = Path(folder.name)
        cls.images = [ac.build(cls.root, opt, reset_replay=True, select_replay=True)
                      for opt in ("-Os", "-O2")]

    def released(self, probe):
        self.assertEqual([probe.get(reg) for reg in CONFIG], [INPUT, INPUT])
        self.assertEqual(tuple(probe.get(reg) for reg in LATCH), MASK)

    def pause(self, image, sample):
        probe = Selection(image)
        probe.stop_at_count(sample)
        cpu = probe.cpu
        count = ac.MAIL + 8
        self.assertEqual(probe.get(count), sample)
        self.assertEqual(probe.get(ac.MAIL), 1)
        self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_PRIMASK), 1)
        self.assertEqual([probe.get(reg) for reg in CONFIG], list(PUSH_PULL))
        self.assertEqual(tuple(probe.get(reg) for reg in LATCH),
                         (0 if 32 <= sample < 96 else MASK[0],
                          0 if 128 <= sample < 192 else MASK[1]))
        return probe

    def test_watchdog_admission(self):
        for image in self.images:
            for fault, address, value in (
                ("paused", DEBUG_CONTROL, 256), ("divider", DIV, 1),
                ("inherited", RELOAD, 511), ("pending", UPDATE, 1),
                ("prior-reset", HISTORY, 0x2C000000), ("no-clock", None, 0),
                ("busy", None, 0), ("wrong-reload", None, 0),
            ):
                with self.subTest(fault=fault):
                    probe = Selection(image, fault)
                    if address is not None:
                        probe.put(address, value)
                    self.assertNotEqual(probe.run(), ac.DONE)
                    self.assertFalse(probe.events)
                    self.assertEqual([probe.get(reg) for reg in CONFIG], [INPUT, INPUT])
                    if address is not None:
                        self.assertFalse(probe.watch.commands)

    def check_expiry(self, probe, unit):
        watch = probe.watch
        self.assertEqual(tuple(watch.commands), ARM_SEQUENCE)
        self.assertEqual(watch.remaining, 2048)
        # Advance the independent oscillator through the nominal portion
        # already sampled at 60 kHz, then through the stalled interval.
        elapsed = probe.get(ac.MAIL + 8) * ac.PERIOD * 60 // 1000
        watch.advance(elapsed)
        watch.advance(2047 - elapsed)
        self.assertFalse(watch.expired)
        self.assertEqual(probe.get(LATCH[unit]), 0)
        self.assertEqual(probe.get(CONFIG[unit]), PUSH_PULL[unit])
        watch.advance(1)
        self.assertTrue(watch.expired)
        self.assertTrue(probe.get(HISTORY) & (1 << 29))
        # Replay reset history through a new simulated boot. Never use
        # the stalled PC or an incomplete request as a retry path.
        fresh = Selection(probe.image)
        fresh.put(HISTORY, probe.get(HISTORY))
        self.assertNotEqual(fresh.run(), ac.DONE)
        self.assertFalse(fresh.watch.commands)
        self.assertFalse(fresh.events)
        self.assertEqual([probe.get(reg) for reg in CONFIG], [INPUT, INPUT])

    def test_pause_after_selection(self):
        for image in self.images:
            probe = self.pause(image, 128)
            probe.put(DEBUG_CONTROL, 256)
            probe.watch.advance(4096)
            self.assertFalse(probe.watch.expired)
            self.assertEqual(probe.get(LATCH[1]), 0)
            self.assertEqual(probe.get(CONFIG[1]), PUSH_PULL[1])

    def test_stopped_core(self):
        # With the core halted no handler can run. The
        # selected latch persists until the independent watchdog expires.
        for image in self.images:
            for sample, unit in ((32, 0), (128, 1)):
                probe = self.pause(image, sample)
                self.assertEqual(probe.get(LATCH[unit]), 0)
                with self.assertRaisesRegex(ValueError, "completion"):
                    ac.checked_records(image, probe.nonce, probe.digest, probe.cpu.mem_read)
                self.check_expiry(probe, unit)

    def test_emergency_vectors(self):
        for image in self.images:
            for sample in (31, 32, 95, 96, 127, 128, 191, 192):
                for vector in (2, 3):
                    with self.subTest(sample=sample, vector=vector):
                        probe = self.pause(image, sample)
                        self.check_shutdown(probe, vector)

    def test_nested_shutdown(self):
        # NMI can preempt HardFault, even between the two release stores.
        for image in self.images:
            for sample in (32, 128):
                for instructions in range(1, 13):
                    with self.subTest(sample=sample, instructions=instructions):
                        probe = self.pause(image, sample)
                        handler, _ = probe.enter_exception(3)
                        probe.cpu.emu_start(handler, 0, count=instructions)
                        self.check_shutdown(probe, 2)

    def test_ignored_release(self):
        # Negative control. The error marker cannot certify release if a
        # GPIO write was lost. The simulated connector remains selected.
        for image in self.images:
            for sample, unit in ((32, 0), (128, 1)):
                probe = self.pause(image, sample)
                probe.drop_release = unit
                handler, _ = probe.enter_exception(3)
                probe.cpu.emu_start(handler, 0, count=64)
                self.assertEqual(probe.get(ac.MAIL), 10)
                self.assertEqual(probe.get(LATCH[unit]), 0)
                with self.assertRaisesRegex(ValueError, "completion"):
                    ac.checked_records(image, probe.nonce, probe.digest, probe.cpu.mem_read)
                self.check_expiry(probe, unit)

    def check_shutdown(self, probe, vector):
        cpu = probe.cpu
        handler, sp = probe.enter_exception(vector)
        writes = []
        reads = []

        def log_write(cpu, access, address, size, value, context):
            writes.append((address, size, value))

        def log_read(cpu, access, address, size, value, context):
            reads.append(address)

        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, log_write)
        cpu.hook_add(uc.UC_HOOK_MEM_READ, log_read)
        cpu.emu_start(handler, 0, count=7)
        self.assertEqual(writes, [(COMMAND[0], 4, 16), (COMMAND[1], 4, 512)])
        self.assertEqual(tuple(probe.get(reg) for reg in LATCH), MASK)
        cpu.emu_start(cpu.reg_read(arm.UC_ARM_REG_PC) | 1, 0, count=5)
        pc = cpu.reg_read(arm.UC_ARM_REG_PC)
        self.assertEqual(cpu.mem_read(pc, 2), b"\xfe\xe7")  # Branch to itself.
        cpu.emu_start(pc | 1, 0, count=64)
        self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_PC), pc)
        self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_SP), sp)
        self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_IPSR), vector)
        self.assertEqual(probe.get(ac.GUARD), ac.CANARY)
        self.assertFalse(reads)
        self.assertEqual(writes[2:], [(ac.MAIL, 4, 10)])
        self.assertEqual(probe.get(ac.MAIL), 10)
        with self.assertRaisesRegex(ValueError, "completion"):
            ac.checked_records(probe.image, probe.nonce, probe.digest, cpu.mem_read)

    def test_sequence(self):
        for image in self.images:
            probe = Selection(image)
            self.assertEqual(probe.run(), ac.DONE)
            self.assertEqual(tuple(probe.watch.commands), ARM_SEQUENCE)
            self.released(probe)
            # Even at 60 kHz a complete nominal 5.12 ms capture fits.
            probe.watch.advance((ac.SAMPLES * ac.PERIOD * 60 + 999) // 1000)
            self.assertFalse(probe.watch.expired)
            self.assertEqual(probe.events, [(0, True), (0, False), (1, True), (1, False)])
            self.assertLessEqual(ac.TOP - probe.floor, 256)
            print("Select replay stack extent", ac.TOP - probe.floor)
            raw = ac.verify_selection(image, probe.nonce, probe.digest, probe.cpu.mem_read)
            records = ac.selection_trace(raw)
            expected = [(0x1E, 0x6D8)] * 256
            expected[32:96] = [(0x0E, 0x6D8)] * 64
            expected[128:192] = [(0x1E, 0x4D8)] * 64
            self.assertEqual([(a, b) for _, a, b in ac.RECORD.iter_unpack(records)], expected)
            # The idle capture path and deployment allowlist stay closed.
            with self.assertRaisesRegex(ValueError, "cadence"):
                probe.verify()
            with self.assertRaisesRegex(ValueError, "image identity"):
                sampler_adapter._plan(image, probe.nonce)
            run = subprocess.run(
                ["cargo", "run", "--quiet", "--frozen", "--example", "controller_trace",
                 "--", "600", "10", "22"], cwd=ac.HERE.parents[1] / "crates/drive-sim",
                input=records, stdout=subprocess.PIPE, check=True,
                env=dict(os.environ, CARGO_TARGET_DIR=str(self.root / "cargo")))
            self.assertTrue(run.stdout.endswith(b"256 records, settled samples by connector [63, 63]\n"))

    def test_select_command_boundaries(self):
        probe = Selection(self.images[0])
        self.assertEqual(probe.run(), ac.DONE)
        raw = ac.verify_selection(probe.image, probe.nonce, probe.digest, probe.cpu.mem_read)
        for index, (stamp, port_a, port_b) in enumerate(ac.RECORD.iter_unpack(raw)):
            command = stamp >> 16
            sample = stamp & 0xFFFF
            if index in (31, 95, 127, 191):
                self.assertGreaterEqual(command, sample)
                invalid = (0, sample - 1, (index + 2) * ac.PERIOD)
            else:
                self.assertEqual(command, 0)
                invalid = (sample,)
            for changed in invalid:
                damaged = bytearray(raw)
                ac.RECORD.pack_into(damaged, index * ac.RECORD.size,
                                    sample | changed << 16, port_a, port_b)
                with self.assertRaisesRegex(ValueError, "command"):
                    ac.selection_trace(damaged)

    def test_late_command_never_catches_up(self):
        class Late(Selection):
            def read(self, cpu, access, address, size, value, context):
                super().read(cpu, access, address, size, value, context)
                if address in PORTS and self.get(ac.MAIL + 8) == self.boundary - 1:
                    self.pair = True
                if address == COUNT and self.get(ac.MAIL + 8) == self.boundary - 1 and self.pair:
                    self.clock_reads += 1
                    # First counter read with a complete GPIO pair measures
                    # its width. The next one times the pending store.
                    if self.clock_reads == 2:
                        self.put(COUNT, self.get(COUNT) + ac.PERIOD * ac.US)

        for image in self.images:
            for boundary in (32, 96, 128, 192):
                probe = Late(image)
                probe.clock_reads = 0
                probe.pair = False
                probe.boundary = boundary
                self.assertEqual(probe.run(), 5)
                self.released(probe)
                self.assertEqual(probe.get(ac.MAIL + 8), boundary - 1)
                self.assertEqual(len(probe.events), {32: 0, 96: 2, 128: 2, 192: 4}[boundary])

    def test_write_data_blocks_both_selects(self):
        for phase in (0, 2):
            probe = Selection(self.images[0], (0, 4), phase)
            self.assertNotEqual(probe.run(), ac.DONE)
            self.assertEqual(probe.events, [(0, True), (0, False)][:phase])
            self.released(probe)

    def test_abort(self):
        for image in self.images:
            for phase, other_select in ((1, (1, 512)), (3, (0, 16))):
                for fault in ("pause-bit", "lost-lick", "clock", "guard", "no-feedback", "torn", "frozen",
                              (0, 2), (0, 4), (0, 8), (1, 64), (1, 128), other_select):
                    with self.subTest(fault=fault, phase=phase):
                        probe = Selection(image, fault, phase)
                        self.assertNotEqual(probe.run(), ac.DONE)
                        self.released(probe)
                        sequence = [(0, True), (0, False), (1, True), (1, False)]
                        self.assertEqual(probe.events, sequence[:phase + 1])
                        with self.assertRaises(ValueError):
                            ac.checked_records(image, probe.nonce, probe.digest, probe.cpu.mem_read)

    def test_release_feedback(self):
        for image in self.images:
            for phase, stuck in ((2, (0, 16)), (4, (1, 512))):
                with self.subTest(phase=phase):
                    probe = Selection(image, stuck, phase)
                    self.assertNotEqual(probe.run(), ac.DONE)
                    self.assertEqual(len(probe.events), phase)
                    self.released(probe)

    def test_wrong_input_mode(self):
        for image in self.images:
            probe = Selection(image)
            probe.put(MODES[0], INPUT | (1 << 12))
            self.assertNotEqual(probe.run(), ac.DONE)
            self.assertFalse(probe.events)
            self.assertEqual([probe.get(reg) for reg in LATCH], [0, 0])

    def test_preload(self):
        for image in self.images:
            probe = Selection(image, "lost-latch")
            self.assertNotEqual(probe.run(), ac.DONE)
            self.assertFalse(probe.events)
            self.assertEqual([probe.get(reg) for reg in CONFIG], [INPUT, INPUT])


if __name__ == "__main__":
    unittest.main()
