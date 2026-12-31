# SPDX-License-Identifier: MIT
"""Execute the reset-clock variant with synthetic CRM handshakes only."""
import tempfile
import unittest
from pathlib import Path

import acquisition as ac
import unicorn as uc
from test_acquisition import APB, CFG, CLOCK, DEBUG, PORT_A, PORT_B, Replay

SOURCE, AHB, APB1, HISTORY, MISC1, STEP = (0x40021000 + offset for offset in
                                         (0, 20, 28, 36, 48, 84))
IRQ = tuple(base + offset for base in (0xE000E100, 0xE000E200) for offset in (0, 4, 8))
MODES = (0x40010800, 0x40010804, 0x40010C00, 0x40010C04)
SYSTICK = 0xE000E010


class Transition(Replay):
    def __init__(self, image, *, history=0x0C000000, failure=None, delay=3, post_pll_bits=0, **entry):
        super().__init__(image, start=0xFFFFE000, **entry)
        self.post_pll_bits = post_pll_bits
        self.failure = failure
        self.delay = delay
        self.writes = []
        self.nops = []
        self.waits = [0, 0, 0]
        self.settled = 0
        self.initial.update({DEBUG: 0, SOURCE: 0x5A83, CFG: 0, AHB: 20, APB1: 0, APB: 0,
                             HISTORY: history, STEP: 13, MISC1: 0, SYSTICK: 0})
        self.initial.update(dict.fromkeys(IRQ, 0))
        # Derive the two debug exceptions from pin numbers, independently
        # of the literal register values in the Thumb fixture.
        self.initial.update(dict.fromkeys(MODES, 0x44444444))
        for port, pin in ((0, 13), (0, 14), (0, 15), (1, 4)):
            self.initial[MODES[2 * port + pin // 8]] += (8 - 4) << (4 * (pin % 8))
        for address, value in self.initial.items():
            self.put(address, value)
        # Independent encoding from the stock profile. Preserve calibration.
        self.sequence = [(SOURCE, 0x15A83), (CFG, CLOCK & ~15), (SOURCE, 0x1035A83),
                         (STEP, 61), (CFG, CLOCK & ~12), (STEP, 13), (APB, 12)]
        first = ac.BASE + image.index(b"\x00\xbf" * 20)
        self.cpu.hook_add(uc.UC_HOOK_CODE, self.nop, begin=first, end=first + 38)

    def nop(self, cpu, address, size, context):
        if len(self.writes) != 5 or size != 2:
            raise AssertionError("auto-step delay outside switch")
        self.nops.append(address)

    def write(self, cpu, access, address, size, value, context):
        if address not in (SOURCE, CFG, STEP, APB):
            return super().write(cpu, access, address, size, value, context)
        index = len(self.writes)
        if size != 4 or index >= len(self.sequence) or self.sequence[index] != (address, value):
            raise AssertionError(f"unexpected transition {address:#x} {value:#x}")
        if index == 1 and self.settled < 16384:
            raise AssertionError("missing crystal settling interval")
        self.writes.append((address, value))

    def read(self, cpu, access, address, size, value, context):
        stage = len(self.writes)
        if stage in (1, 3, 5):
            index = stage // 2
            target = CFG if index == 2 else SOURCE
            if address == target:
                if index == 2 and len(self.nops) != 20:
                    raise AssertionError("early status poll")
                ready = (1 << 17, 1 << 25, 8)[index]
                if not self.get(target) & ready:
                    self.waits[index] += 1
                    if self.waits[index] == self.delay and self.failure != index:
                        self.put(target, self.get(target) | ready)
                elif stage == 1:
                    self.settled += 1
                    if self.failure == "unstable" and self.settled == 100:
                        self.put(SOURCE, 0x15A83)
        # The V4.1 returned 0x4d after the final 0x0d write. Only model
        # the readback difference once auto-step has been disabled.
        if stage >= 6 and address == STEP:
            self.put(STEP, self.get(STEP) | self.post_pll_bits)
        if (stage, address) == self.failure:
            self.put(address, self.get(address) ^ 1)
        if stage == 7 and len(self.reads) == 42:
            if self.failure == "sampling":
                self.put(SOURCE, self.get(SOURCE) & ~(1 << 25))
            elif self.failure == "history":
                self.put(HISTORY, 0x1C000000)
            elif self.failure == "interrupt":
                self.put(IRQ[-1], 1)
        if address in (*MODES, PORT_A, PORT_B) and (stage != 7 or self.get(APB) != 12):
            raise AssertionError("GPIO access before clock enable")
        super().read(cpu, access, address, size, value, context)


class ResetClock(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as folder:
            cls.images = [(ac.build(Path(folder), level),
                           ac.build(Path(folder), level, reset_replay=True))
                          for level in ("-Os", "-O2")]

    def test_handoff(self):
        for control, image in self.images:
            original = Replay(control)
            self.assertEqual(original.run(), ac.DONE)
            for history, delay in ((0x0C000000, 1), (0x1C000000, 4096)):
                probe = Transition(image, history=history, delay=delay)
                self.assertEqual(probe.run(), ac.DONE)
                self.assertEqual(probe.waits, [delay] * 3)
                self.assertEqual(probe.writes, probe.sequence)
                self.assertEqual(len(probe.nops), 20)
                config = probe.get(CFG)
                self.assertEqual(config, CLOCK)
                # Decode the high multiplier range independently of the pinned word.
                multiplier = ((config >> 29 & 3) << 4) | (config >> 18 & 15)
                self.assertGreaterEqual(multiplier, 16)
                self.assertEqual(config >> 16 & 3, 1)  # HEXT, no predivider
                self.assertEqual(8 * (multiplier + 1), 216)
                self.assertEqual(config >> 4 & 0x3FF, 0x240)  # /1, /2, /2
                self.assertEqual(probe.get(HISTORY), history)
                self.assertEqual(probe.get(STEP), 13)
                self.assertEqual(probe.verify(), original.verify())
                print("Reset replay stack extent", ac.TOP - probe.floor)

    def refuse(self, probe, stages):
        self.assertNotEqual(probe.run(), ac.DONE)
        self.assertEqual(len(probe.writes), stages)
        with self.assertRaises(ValueError):
            probe.verify()

    def test_entry(self):
        for _, image in self.images:
            for address, value in ((DEBUG, 0x400), (SOURCE, 0x40083), (CFG, CLOCK), (STEP, 61),
                                   (AHB, 21), (APB1, 1 << 23), (APB, 12), (HISTORY, 0),
                                   (MISC1, 1), (SYSTICK, 1), *[(reg, 1) for reg in IRQ]):
                with self.subTest(address=address):
                    probe = Transition(image)
                    probe.put(address, value)
                    self.refuse(probe, 0)

    def test_post_pll_readback(self):
        for _, image in self.images:
            normal = Transition(image)
            self.assertEqual(normal.run(), ac.DONE)
            observed = Transition(image, post_pll_bits=0x40)
            self.assertEqual(observed.run(), ac.DONE)
            self.assertEqual(observed.get(STEP), 0x4D)
            self.assertEqual(observed.writes, normal.writes)
            self.assertEqual(observed.verify(), normal.verify())

            inherited = Transition(image)
            inherited.put(STEP, 0x4D)
            self.refuse(inherited, 0)
            for extra in (0x10, 0x20, 0x80, 0x100, 0x200, 0x1000):
                with self.subTest(extra=extra):
                    probe = Transition(image, post_pll_bits=0x40 | extra)
                    self.refuse(probe, 6)
                    self.assertEqual(probe.get(APB), 0)

    def test_debug_input_modes(self):
        for _, image in self.images:
            board = Transition(image, post_pll_bits=0x40, history=0x1C000000)
            self.assertEqual(tuple(board.get(reg) for reg in MODES),
                             (0x44444444, 0x88844444, 0x44484444, 0x44444444))
            board.put(PORT_A, 0xC7FF)
            board.put(PORT_B, 0xBFFB)
            self.assertEqual(board.run(), ac.DONE)
            board.verify()

            # Reject the old all-floating model and an output on each
            # debug input or drive control. No attempt to reconfigure it.
            for port, pin in ((0, 13), (0, 14), (0, 15), (1, 4),
                              (0, 1), (0, 3), (0, 4), (1, 6), (1, 7), (1, 9)):
                with self.subTest(port=port, pin=pin):
                    probe = Transition(image, post_pll_bits=0x40)
                    reg = MODES[2 * port + pin // 8]
                    probe.put(reg, probe.get(reg) | (1 << (4 * (pin % 8))))
                    self.refuse(probe, 7)
                    self.assertFalse(probe.counter_writes)
            floating = Transition(image)
            for reg in MODES:
                floating.put(reg, 0x44444444)
            self.refuse(floating, 7)

    def test_handshakes(self):
        for _, image in self.images:
            for failure, stages in ((0, 1), (1, 3), (2, 5), ("unstable", 1),
                                    ((2, CFG), 2), ((2, SOURCE), 2), ((3, AHB), 3),
                                    ((4, STEP), 4), ((4, CFG), 4), ((4, SOURCE), 4),
                                    ((6, STEP), 6), ((6, HISTORY), 6), ((7, APB), 7),
                                    *[((7, reg), 7) for reg in MODES]):
                with self.subTest(failure=failure):
                    probe = Transition(image, failure=failure)
                    self.refuse(probe, stages)
                    self.assertFalse(probe.counter_writes)
                    if isinstance(failure, int):
                        self.assertEqual(probe.waits[failure], 4096)

    def test_levels_and_lost_lock(self):
        for _, image in self.images:
            for reg, mask in ((PORT_A, 2), (PORT_B, 128)):
                probe = Transition(image)
                probe.put(reg, 0xFFFF ^ mask)
                self.refuse(probe, 7)
                self.assertFalse(probe.counter_writes)
            for fault in ("sampling", "history", "interrupt"):
                probe = Transition(image, failure=fault)
                self.refuse(probe, 7)
                self.assertGreater(probe.get(ac.MAIL + 8), 0)


if __name__ == "__main__":
    unittest.main()
