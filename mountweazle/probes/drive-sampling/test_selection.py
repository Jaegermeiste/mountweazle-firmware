# SPDX-License-Identifier: MIT
"""Offline V4.1 PC select lines. No discovery or live adapter for this image."""
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import acquisition as ac
import sampler_adapter
from test_reset_clock import APB, MODES, PORT_A, PORT_B, SOURCE, Transition

# Independently model the two output latches and the disconnected bus.
PORTS = (PORT_A, PORT_B)
CONFIG = (MODES[0], MODES[3])
LATCH = (0x4001080C, 0x40010C0C)
COMMAND = (0x40010810, 0x40010C10)
MASK = (16, 512)
PUSH_PULL = (0x44424444, 0x44444424)
INPUT = 0x44444444


class Selection(Transition):
    def __init__(self, image, fault=None, phase=1):
        super().__init__(image, post_pll_bits=0x40)
        self.inject = fault
        self.phase = phase
        self.events = []
        self.initial.update(dict.fromkeys(LATCH, 0))

    def write(self, cpu, access, address, size, value, context):
        if address not in COMMAND + CONFIG:
            return super().write(cpu, access, address, size, value, context)
        if size != 4 or self.get(APB) != 12:
            raise AssertionError("access before GPIO clocks")
        if address in CONFIG:
            unit = CONFIG.index(address)
            if value not in (PUSH_PULL[unit], INPUT):
                raise AssertionError("unrelated pin mode")
            if value != INPUT and not all(self.get(reg) & mask for reg, mask in zip(LATCH, MASK)):
                raise AssertionError("missing inactive preload")
            return

        unit = COMMAND.index(address)
        mask = MASK[unit]
        if value not in (mask, mask << 16):
            raise AssertionError("unrelated latch")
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
        if len(self.events) == self.phase and self.inject == "frozen":
            self.fault = "frozen"
        if address in PORTS:
            unit = PORTS.index(address)
            levels = 0xFFFF
            if self.get(CONFIG[unit]) == PUSH_PULL[unit] and not self.get(LATCH[unit]) & MASK[unit]:
                levels ^= MASK[unit]
            if len(self.events) == self.phase:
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

    def test_sequence(self):
        for image in self.images:
            probe = Selection(image)
            self.assertEqual(probe.run(), ac.DONE)
            self.released(probe)
            self.assertEqual(probe.events, [(0, True), (0, False), (1, True), (1, False)])
            self.assertLessEqual(ac.TOP - probe.floor, 256)
            print("Select replay stack extent", ac.TOP - probe.floor)
            records = ac.checked_records(image, probe.nonce, probe.digest, probe.cpu.mem_read)
            expected = [(0x1A, 0x6D8)] * 256
            expected[32:96] = [(0x0A, 0x6D8)] * 64
            expected[128:192] = [(0x1A, 0x4D8)] * 64
            self.assertEqual([(a, b) for _, a, b in ac.RECORD.iter_unpack(records)], expected)
            # The idle capture path and deployment allowlist stay closed.
            with self.assertRaisesRegex(ValueError, "non-idle"):
                probe.verify()
            with self.assertRaisesRegex(ValueError, "image identity"):
                sampler_adapter._plan(image, probe.nonce)
            run = subprocess.run(
                ["cargo", "run", "--quiet", "--frozen", "--example", "controller_trace",
                 "--", "600", "10", "22"], cwd=ac.HERE.parents[1] / "crates/drive-sim",
                input=records, stdout=subprocess.PIPE, check=True,
                env=dict(os.environ, CARGO_TARGET_DIR=str(self.root / "cargo")))
            self.assertTrue(run.stdout.endswith(b"256 records, settled samples by connector [63, 63]\n"))

    def test_abort(self):
        for image in self.images:
            for phase, other_select in ((1, (1, 512)), (3, (0, 16))):
                for fault in ("clock", "guard", "no-feedback", "torn", "frozen",
                              (0, 2), (0, 8), (1, 64), (1, 128), other_select):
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
