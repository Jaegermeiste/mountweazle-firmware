# SPDX-License-Identifier: MIT
"""Run from the repository root with PYTHONPATH=docs/mountweazle/engineering."""
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

import acquisition as ac
import binding as gate
import maintenance_transfer as transfer
from test_acquisition import TAG, Replay
from test_maintenance_transfer import BASELINE, Probe
from unicorn import arm_const as arm

COLD, WARM = 0x0C000000, 0x1C000000
BANK = transfer.committed_image(BASELINE, gate.HISTORY)


class Binding(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as folder:
            cls.image = ac.build(Path(folder), "-Os")

    def test_capture(self):
        replay = Replay(self.image)
        cpu = replay.cpu
        read = cpu.mem_read
        _, entry, stop = ac.vectors(self.image)
        state = gate.Context(COLD, 0x30003, 0, 0xA869E40A, 0x14, 0, 12,
                             0, (0, 0, 0), (0, 0, 0), 0xFFFF, 0xFFFF,
                             ac.BASE, 1, 1 << 24, 0, entry, ac.TOP)

        def check(sample=state, bank=BANK):
            gate.check_entry(BASELINE, bank, COLD, sample, self.image, TAG, read)

        # A portable CI compiler can differ. First exercise the actual pin,
        # then use a test-only pin to exercise the rest of that build.
        if replay.digest == gate.REVIEWED:
            check()
        else:
            with self.assertRaisesRegex(ValueError, "image identity"):
                check()
        with patch.object(gate, "REVIEWED", bytes(32)), self.assertRaises(ValueError):
            check()
        with patch.object(gate, "REVIEWED", replay.digest):
            check()
            for change in ({"history": WARM}, {"dhcsr": 0x02030003}, {"demcr": 1},
                           {"clock": 0}, {"apb2": 0}, {"ahb": 0x15}, {"apb1": 1 << 23},
                           {"apb2": 12 | 1 << 11}, {"enabled": (1, 0, 0)},
                           {"pending": (0, 0, 1)}, {"systick": 1}, {"port_a": 0}, {"port_b": 0}, {"primask": 0},
                           {"vtor": transfer.STOCK}, {"control": 2}, {"xpsr": 0},
                           {"pc": stop}, {"msp": ac.TOP - 4}):
                with self.subTest(change=change), self.assertRaises(ValueError):
                    check(replace(state, **change))
            with self.assertRaises(ValueError):
                check(bank=BASELINE.stock)
            replay.run()
            with self.assertRaises(ValueError):
                check()  # completed mailbox cannot serve as an upload
            halted = replace(state, pc=cpu.reg_read(arm.UC_ARM_REG_PC),
                             xpsr=cpu.reg_read(arm.UC_ARM_REG_XPSR),
                             msp=cpu.reg_read(arm.UC_ARM_REG_SP))

            def finish(sample=halted, elapsed=10, nonce=TAG):
                return gate.records(COLD, sample, self.image, nonce, read, elapsed)

            self.assertEqual(finish(), replay.verify())
            for change in ({"pc": stop + 2}, {"xpsr": 0x01000003}, {"msp": ac.GUARD},
                           {"history": WARM}, {"demcr": 1}):
                with self.subTest(change=change), self.assertRaises(ValueError):
                    finish(replace(halted, **change))
            with self.assertRaises(ValueError):
                finish(elapsed=251)
            with self.assertRaises(ValueError):
                finish(nonce=TAG + 1)


class RecoveryProbe(Probe):
    def __init__(self, history):
        super().__init__()
        self.flash[:] = BANK
        self.regs[transfer.RESET_HISTORY] = history
        self.regs[transfer.DHCSR] = 0x30003
        self.regs[0xE000ED08] = ac.BASE
        self.regs[0x40021018] = 12
        self.pins = []
        self.banks = 0
        self.damage = None

    def _pin(self, data):
        self.pins.append((data[0], self.banks))
        answer = super()._pin(data)
        if self.pulses:
            self.regs[0x40021018] = 0
            self.regs[0xE000ED08] = transfer.STOCK
        return answer

    def _block(self, data):
        if self.tar == transfer.FLASH:
            self.banks += 1
            if self.damage == self.banks:
                self.flash[-1] ^= 1
        return super()._block(data)


@patch.object(transfer, "sleep")
class Recovery(unittest.TestCase):
    def test_running_stock_and_wrong_history(self, delay):
        self.assertEqual([step.number for step in gate.HISTORY],
                         [911, 912, 913, 914, 915, 917, 918, 919])
        for _ in range(2):
            probe = Probe()
            probe.flash[:] = BANK
            session = transfer.Session(probe.exchange)
            session._preflight(BASELINE, BANK, False, False)
            session._finish()
            self.assertEqual((probe.pulses, probe.written, probe.resumes), (0, 0, 0))
        probe = RecoveryProbe(COLD)
        probe.flash[:] = transfer.committed_image(BASELINE, gate.HISTORY[:-1])
        with self.assertRaises(ValueError):
            transfer.Session(probe.exchange).recover_committed(BASELINE, gate.HISTORY)
        self.assertEqual(probe.pins, [])

    def test_independent_recovery(self, delay):
        for history in (COLD, WARM):
            probe = RecoveryProbe(history)
            session = transfer.Session(probe.exchange)
            session.recover_committed(BASELINE, gate.HISTORY)
            self.assertEqual(probe.pins, [(0, 3), (128, 3)])
            self.assertEqual((probe.banks, probe.resumes, probe.written), (5, 1, 0))
            self.assertEqual(probe.flash, BANK)
            self.assertEqual(probe.regs[transfer.RESET_HISTORY], history)
            self.assertEqual(session.stage, "stock verified")
            delay.assert_any_call(0.05)

    def test_stop_without_retry(self, delay):
        for number in range(1, 6):
            probe = RecoveryProbe(COLD)
            probe.damage = number
            with self.subTest(number=number), self.assertRaises(ValueError):
                transfer.Session(probe.exchange).recover_committed(BASELINE, gate.HISTORY)
            self.assertEqual((probe.banks, probe.pulses, probe.resumes, probe.written),
                             (number, int(number > 3), int(number > 4), 0))
        for address in transfer.IDENTITY:
            probe = RecoveryProbe(COLD)
            probe.regs[address] ^= 1
            with self.subTest(address=address), self.assertRaises(ValueError):
                transfer.Session(probe.exchange).recover_committed(BASELINE, gate.HISTORY)
            self.assertEqual((probe.pins, probe.resumes, probe.written), ([], 0, 0))


if __name__ == "__main__":
    unittest.main()
