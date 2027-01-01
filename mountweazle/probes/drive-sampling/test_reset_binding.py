# SPDX-License-Identifier: MIT
"""Join the packet and Thumb models. Only synthetic Probe instances are used."""
import tempfile
import unittest
from dataclasses import replace
from hashlib import sha256
from pathlib import Path
from unittest.mock import patch

import acquisition as ac
import binding as gate
import maintenance_transfer as t
from maintenance_authority import StoppedSession
from simulated_transfer import SamplerProbe
from test_acquisition import APB, CFG, CLOCK, DEBUG, PORT_A, PORT_B, VTOR
from test_binding import BANK, COLD, WARM
from test_maintenance_transfer import BASELINE
from test_reset_clock import (
    AHB,
    APB1,
    HISTORY,
    IRQ,
    MISC1,
    SOURCE,
    STEP,
    SYSTICK,
    Transition,
)
from unicorn import arm_const as arm

WINDOW = slice(ac.BASE - t.RAM, ac.TOP - t.RAM)


class Board(SamplerProbe):
    """One target survives the session boundary, including all SRAM and flash."""

    def __init__(self, history):
        super().__init__(history)
        self.started = self.placed = self.recovery_started = False
        self.regs.update({t.DHCSR: t.READY, VTOR: t.STOCK, APB: 0})

    def _pin(self, data):
        answer = super()._pin(data)
        if self.pin:
            self.regs.update({CFG: 0, SOURCE: 0x5A83, STEP: 13, MISC1: 0, VTOR: 0})
        return answer

    def _debug(self, address, value):
        super()._debug(address, value)
        if address == t.DHCSR and value == t.DEBUG_KEY | t.ENABLE:
            # Simulated stock boot only after the verified recovery pulse.
            self.regs.update({CFG: CLOCK, VTOR: t.STOCK})

    def catch(self, history):
        t.require(not self.started, "launch consumed")
        self.started = True
        self.session = s = StoppedSession(self.exchange)
        s._begin(BASELINE, BANK, False, False)
        s._pulse(BASELINE, history=history)
        self.observation = s.observations[-1]

    transition = Transition

    def stage(self, image, nonce):
        t.require(not self.placed, "placement consumed")
        self.placed = True
        s = self.session
        self.gate = gate.ResetCapture(BASELINE, self.observation, image, nonce)
        s._caught()
        bank = s._read_bytes(t.FLASH, t.FLASH_BYTES)
        t.require(bank == BANK, "wrong halted bank")
        before = s._read_bytes(t.RAM, t.RAM_BYTES)
        s._identity(BASELINE)
        s._caught()
        t.require(s._read(HISTORY) == self.gate.history, "changed history")

        self.place(self.gate)
        observed = s._read_bytes(t.RAM, t.RAM_BYTES)
        self.gate.placement(bank, before, observed)
        s._caught()
        s._identity(BASELINE)
        t.require(s._read(HISTORY) == self.gate.history, "changed history")
        self.install_entry(self.gate.image)
        s._debug(t.DEMCR, 0)
        t.require(s._read(t.DEMCR) == 0 and s._read(t.DHCSR) & t.STATE == gate.HALTED,
                  "lost hold")
        s._finish()
        self.replay = r = self.transition(image, history=self.gate.history,
                                         staged=observed[WINDOW], nonce=nonce)
        for address in (VTOR, CFG, SOURCE, AHB, APB, APB1, MISC1, STEP, SYSTICK, HISTORY, DEBUG, *IRQ):
            r.put(address, self.regs[address])
        r.cpu.reg_write(arm.UC_ARM_REG_PRIMASK, self.core[20])
        r.cpu.reg_write(arm.UC_ARM_REG_MSP, self.core[17])
        r.cpu.reg_write(arm.UC_ARM_REG_PC, self.core[15] | 1)
        r.cpu.reg_write(arm.UC_ARM_REG_XPSR, self.core[16])

    def snapshot(self):
        get = self.replay.get
        reg = self.replay.cpu.reg_read
        ports = (get(PORT_A), get(PORT_B)) if get(APB) == 12 else (0, 0)
        return gate.Context(get(HISTORY), self.regs[t.DHCSR], get(DEBUG), get(CFG),
                            get(AHB), get(APB1), get(APB), get(SYSTICK),
                            tuple(map(get, IRQ[:3])), tuple(map(get, IRQ[3:])), *ports,
                            get(VTOR), reg(arm.UC_ARM_REG_PRIMASK), reg(arm.UC_ARM_REG_XPSR),
                            reg(arm.UC_ARM_REG_CONTROL), reg(arm.UC_ARM_REG_PC),
                            reg(arm.UC_ARM_REG_MSP))

    def execute(self, *, instruction_limit=500000):
        r = self.replay
        self.gate.entry(self.snapshot(), r.cpu.mem_read)
        self.regs[t.DHCSR] = t.READY | t.ENABLE
        r.run(instruction_limit=instruction_limit)
        self.ram[WINDOW] = r.cpu.mem_read(ac.BASE, ac.TOP - ac.BASE)
        for address in r.initial.keys() & self.regs.keys():
            self.regs[address] = r.get(address)
        self.regs[t.DHCSR] = t.READY | gate.HALTED

    def stopped(self, elapsed=12):
        def read(address, length):
            offset = address - t.RAM
            return bytes(self.ram[offset:offset + length])

        return self.gate.stopped(self.snapshot(), read, elapsed)

    def recover(self):
        t.require(not self.recovery_started, "recovery consumed")
        self.recovery_started = True
        t.require(self.regs[HISTORY] == self.observation.before
                  and self.regs[t.DHCSR] & t.STATE == gate.HALTED, "unexpected stop")
        fresh = t.Session(self.exchange)
        if self.gate.stage == "pending recovery":
            self.gate.bind_recovery(fresh)
        fresh.recover_committed(BASELINE, gate.HISTORY)
        t.require(fresh.stage == "stock verified" and self.regs[HISTORY] == self.observation.before,
                  "recovery incomplete")
        if self.gate.stage == "recovering":
            return self.gate.recovered(self.flash)
        return None


@patch.object(t, "sleep")
class Integrated(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as folder:
            cls.image = ac.build(Path(folder), "-Os", reset_replay=True)
            cls.direct = ac.build(Path(folder), "-Os")

    def setUp(self):
        # Other CI compilers may build different bytes. Verify refusal under
        # the real pin before substituting the CI digest inside this test only.
        digest = sha256(self.image).digest()
        if digest != gate.RESET_REPLAY:
            with self.assertRaisesRegex(ValueError, "image identity"):
                ac.prepare(self.image, 1, gate.RESET_REPLAY)
            self.enterContext(patch.object(gate, "RESET_REPLAY", digest))

    def test_round_trip(self, delay):
        for history, nonce in ((COLD, 417), (WARM, 418)):
            board = Board(history)
            board.catch(history)
            board.stage(self.image, nonce)
            board.execute()
            self.assertIsNone(board.stopped())
            records = board.recover()
            self.assertEqual(board.pins, [(0, 1), (128, 1), (0, 5), (128, 5)])
            self.assertEqual((board.banks, board.resumes), (7, 1))
            self.assertEqual(board.flash, BANK)
            self.assertEqual(board.written, len(self.image) + ac.SIZE + 4)
            self.assertEqual(records, b"".join(ac.RECORD.pack(20 * i, 26, 0x6D8)
                                               for i in range(1, 257)))
            with self.assertRaises(ValueError):
                board.stopped()

    def test_catch_and_placement(self, delay):
        board = Board(COLD)
        board.catch(COLD)
        for change in ({"caught": gate.HALTED}, {"after": WARM}, {"before": WARM}):
            with self.assertRaises(ValueError):
                gate.ResetCapture(BASELINE, replace(board.observation, **change), self.image, 23)
        with self.assertRaises(ValueError):
            gate.ResetCapture(BASELINE, board.observation, self.direct, 23)
        board.damage = 2
        with self.assertRaisesRegex(ValueError, "halted bank"):
            board.stage(self.image, 23)
        self.assertEqual(board.resumes, 0)
        before = bytes(board.ram)
        for address, data in ac.prepare(self.image, 23, gate.RESET_REPLAY).items():
            start = address - t.RAM
            board.ram[start:start + len(data)] = data
        for offset in (511, ac.BASE - t.RAM, ac.MAIL - t.RAM + 4, ac.GUARD - t.RAM, -1):
            verifier = gate.ResetCapture(BASELINE, board.observation, self.image, 23)
            damaged = board.ram.copy()
            damaged[offset] ^= 1
            with self.assertRaisesRegex(ValueError, "staged SRAM"):
                verifier.placement(BANK, before, damaged)
            with self.assertRaisesRegex(ValueError, "stage"):
                verifier.placement(BANK, before, board.ram)

    def test_failed_catch_or_interrupted_transfer(self, delay):
        for fault in ("miss", "vector", "dma"):
            board = Board(COLD)
            board.fault = fault
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                board.catch(COLD)
            self.assertEqual((board.pulses, board.resumes, board.written), (1, 0, 0))
        board = Board(WARM)
        board.catch(WARM)
        board.fault = "interrupted"
        with self.assertRaises(TimeoutError):
            board.stage(self.image, 61)
        with self.assertRaisesRegex(ValueError, "placement consumed"):
            board.stage(self.image, 61)
        self.assertEqual(board.transfer_count, 17)
        self.assertEqual((board.pulses, board.resumes), (1, 0))
        self.assertIsNone(board.recover())
        self.assertEqual((board.pulses, board.resumes), (2, 1))

    def test_transfer_limits(self, delay):
        board = Board(COLD)
        board.catch(COLD)
        board.regions = ac.prepare(self.image, 73, gate.RESET_REPLAY)
        board.placing = True
        board.csw = t.CSW_IDLE | t.WIDTH | t.INCREMENT
        before = bytes(board.ram)
        for address, count in ((ac.BASE - 4, 1), (t.FLASH, 1), (ac.BASE + 1020, 2),
                               (ac.MAIL, 15), (ac.MAIL + ac.SIZE - 4, 2), (ac.GUARD, 2)):
            board.tar = address
            with self.subTest(address=address), self.assertRaises(ValueError):
                board._block(bytes((0, count, 0, t.DRW)) + bytes(4 * count))
        self.assertEqual(board.ram, before)
        self.assertEqual(board.transfer_count, 0)

    def test_packet_failures(self, delay):
        for fault, reason in (("short", "short write"), ("adjacent", "staged SRAM"),
                              ("wrong-pc", "entry readback")):
            board = Board(COLD)
            board.catch(COLD)
            board.fault = fault
            with self.subTest(fault=fault), self.assertRaisesRegex(ValueError, reason):
                board.stage(self.image, 72)
            self.assertFalse(hasattr(board, "replay"))
            self.assertEqual(board.resumes, 0)
            self.assertIsNone(board.recover())

    def test_evidence_not_released_by_launch_session(self, delay):
        board = Board(COLD)
        board.catch(COLD)
        board.stage(self.image, 62)
        board.execute()
        self.assertIsNone(board.stopped())
        # Closing the launch session also sets the stock-verified stage in
        # the generic transport. It must not count as independent recovery.
        with self.assertRaisesRegex(ValueError, "reused recovery session"):
            board.gate.bind_recovery(board.session)
        self.assertIsNone(board.recover())

    def test_reset_entry_only(self, delay):
        board = Board(COLD)
        board.catch(COLD)
        board.stage(self.image, 24)
        board.replay.put(CFG, CLOCK)
        with self.assertRaisesRegex(ValueError, "reset clocks"):
            board.execute()
        board.replay.put(CFG, 0)
        with self.assertRaisesRegex(ValueError, "stage"):
            board.execute()
        self.assertFalse(board.replay.writes)
        self.assertEqual(board.pulses, 1)

    def test_missing_stop_is_not_a_late_halt(self, delay):
        board = Board(COLD)
        board.catch(COLD)
        board.stage(self.image, 63)
        with self.assertRaisesRegex(ValueError, "missed stop"):
            board.execute(instruction_limit=1000)
        self.assertFalse(board.regs[t.DHCSR] & t.HALT)
        with self.assertRaisesRegex(ValueError, "unexpected stop"):
            board.recover()
        self.assertEqual((board.pulses, board.resumes), (1, 0))

    def test_wrong_request_or_post_resume_bank(self, delay):
        for fault in ("nonce", "post-resume"):
            board = Board(COLD)
            board.catch(COLD)
            board.stage(self.image, 64)
            board.execute()
            if fault == "nonce":
                board.ram[ac.MAIL - t.RAM + 4] ^= 1
                with self.assertRaisesRegex(ValueError, "completion"):
                    board.stopped()
                self.assertIsNone(board.recover())
            else:
                self.assertIsNone(board.stopped())
                board.damage = 7
                with self.assertRaisesRegex(ValueError, "full stock comparison"):
                    board.recover()
                with self.assertRaisesRegex(ValueError, "unverified recovery"):
                    board.gate.recovered(BANK)
            self.assertEqual((board.pulses, board.resumes), (2, 1))

    def test_failed_stop_and_independent_recovery(self, delay):
        for fault in ("timeout", "sampling", "bank"):
            board = Board(WARM)
            board.catch(WARM)
            board.stage(self.image, 25)
            board.replay.failure = fault
            board.execute()
            if fault == "bank":
                self.assertIsNone(board.stopped())
                board.damage = 5
                with self.assertRaises(ValueError):
                    board.recover()
                self.assertEqual((board.pulses, board.resumes), (1, 0))
                with self.assertRaisesRegex(ValueError, "recovery consumed"):
                    board.recover()
            else:
                with self.assertRaises(ValueError):
                    board.stopped(251 if fault == "timeout" else 12)
                self.assertEqual((board.pulses, board.resumes), (1, 0))
                self.assertIsNone(board.recover())
                self.assertEqual((board.pulses, board.resumes), (2, 1))


if __name__ == "__main__":
    unittest.main()
