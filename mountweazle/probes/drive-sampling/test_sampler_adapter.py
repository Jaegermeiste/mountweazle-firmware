# SPDX-License-Identifier: MIT
"""Exercise the Windows sampler API with a synthetic transport and ARM target only."""
import ctypes as c
import tempfile
import unittest
from contextlib import contextmanager
from hashlib import sha256
from pathlib import Path
from time import monotonic
from unittest.mock import Mock, patch

import acquisition as ac
import binding as gate
import maintenance_transfer as t
import maintenance_windows as win
import sampler_adapter as adapter
import test_maintenance_windows as hid_model
from test_binding import BANK, BASELINE, COLD, WARM
from test_reset_binding import WINDOW, Board
from test_reset_clock import Transition
from unicorn import arm_const as arm


class Target(Board):
    def __init__(self, history, image):
        super().__init__(history)
        self.image = image
        self.releases = 0
        self.sessions = 0
        self.now = monotonic()

    @contextmanager
    def transport(self, path, deadline=lambda: None):
        if path != hid_model.PATH:
            raise AssertionError("wrong test device")
        self.sessions += 1
        self.deadline = deadline
        yield self.exchange

    def _block(self, data):
        if data[3] == t.DRW:
            self.placing = True
            try:
                return super()._block(data)
            finally:
                self.placing = False
        return super()._block(data)

    def _debug(self, address, value):
        if address == adapter.VTOR:
            self.placing = True
            self.core[16] = 1 << 24
        if address == t.DEMCR and value == 0:
            self.placing = False
        if address == t.DCRSR and self.core and not self.placing:
            self.regs[t.DCRDR] = self.core[value]
            return
        if address != t.DHCSR or value != t.DEBUG_KEY | t.ENABLE or self.pulses != 1:
            super()._debug(address, value)
            return
        self.releases += 1
        if self.deadline() != self.now + 0.250 or self.releases != 1:
            raise AssertionError("missing stop budget or duplicate release")
        self.regs[t.DHCSR] = t.READY | t.ENABLE
        if self.fault == "no-stop":
            self.now += 0.251
            return
        r = Transition(self.image, post_pll_bits=0x40, history=self.regs[t.RESET_HISTORY],
                       staged=self.ram[WINDOW], nonce=self.nonce)
        for register in r.initial.keys() & self.regs.keys():
            r.put(register, self.regs[register])
        r.cpu.reg_write(arm.UC_ARM_REG_PRIMASK, self.core[20])
        r.cpu.reg_write(arm.UC_ARM_REG_MSP, self.core[17])
        r.cpu.reg_write(arm.UC_ARM_REG_PC, self.core[15] | 1)
        r.cpu.reg_write(arm.UC_ARM_REG_XPSR, self.core[16])
        r.run()
        self.ram[WINDOW] = r.cpu.mem_read(ac.BASE, ac.TOP - ac.BASE)
        for register in r.initial:
            self.regs[register] = r.get(register)
        self.core[15] = r.cpu.reg_read(arm.UC_ARM_REG_PC)
        self.core[16] = r.cpu.reg_read(arm.UC_ARM_REG_XPSR)
        self.core[17] = r.cpu.reg_read(arm.UC_ARM_REG_MSP)
        self.regs[t.DHCSR] = t.READY | gate.HALTED
        self.now += 0.012
        if self.fault == "spill":
            self.ram[ac.TOP - t.RAM] ^= 1
        if self.fault == "handler":
            self.core[16] |= 3
        if self.fault == "late":
            self.now += 0.250

    def approve(self, proposal):
        self.nonce = proposal.nonce
        self.regions = ac.prepare(self.image, self.nonce, gate.RESET_REPLAY)
        return proposal


class Adapter(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as folder:
            cls.image = ac.build(Path(folder), "-Os", reset_replay=True)

    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.template = self.root / "sampler.bin"
        self.template.write_bytes(self.image)
        self.target = Target(COLD, self.image)
        self.original_reports = win._reports
        self.enterContext(patch.object(win, "_reports", self.target.transport))
        self.enterContext(patch.object(t.Baseline, "verified", return_value=BASELINE))
        self.enterContext(patch.object(t, "sleep"))
        self.enterContext(patch.object(adapter, "monotonic", lambda: self.target.now))
        if sha256(self.image).digest() != gate.RESET_REPLAY:
            with self.assertRaises(ValueError):
                adapter._plan(self.image, 1)
            # A portable CI build is eligible only inside this synthetic transport.
            self.enterContext(patch.object(gate, "RESET_REPLAY", sha256(self.image).digest()))
            self.enterContext(patch.object(adapter, "IMAGE_BYTES", len(self.image)))

    def launch(self, approve=None, history=COLD):
        return adapter.launch(hid_model.PATH, uid=BASELINE.uid, recovery=None, first=None, second=None,
                              template=self.template, history=history, approve=approve or self.target.approve,
                              evidence=self.root / "launch")

    def test_fresh_recovery(self):
        pending = self.launch()
        board = self.target
        self.assertEqual((board.pulses, board.releases, board.resumes), (1, 1, 0))
        self.assertEqual(board.written, len(self.image) + ac.SIZE + 4)
        self.assertFalse((self.root / "launch/records.bin").exists())
        result = pending.recover(evidence=self.root / "recover")
        self.assertEqual(result, b"".join(ac.RECORD.pack(i * 20, 26, 0x6D8) for i in range(1, 257)))
        self.assertEqual(result, (self.root / "recover/records.bin").read_bytes())
        self.assertEqual(board.flash, BANK)
        self.assertEqual(board.pins, [(0, 1), (128, 1), (0, 6), (128, 6)])
        self.assertEqual((board.sessions, board.banks, board.resumes), (2, 8, 1))
        with self.assertRaises(ValueError):
            pending.recover(evidence=self.root / "retry")
        self.assertEqual(board.sessions, 2)

    def test_warm_through_windows_buffers(self):
        # Use the real report framing and deadline plumbing, replacing only
        # the OS functions and the private backup source. Avoid retaining a
        # mock call log for the hundreds of thousands of buffer operations.
        board = self.target
        board.regs[t.RESET_HISTORY] = WARM
        model = hid_model.WindowsTests()
        model.setUp()
        model.probe = board
        model.kernel.CreateEventW = lambda *args: 12
        model.kernel.CloseHandle = lambda handle: True
        model.kernel.WriteFile = model._write
        model.kernel.ReadFile = model._read
        self.enterContext(patch.object(c, "WinDLL", create=True,
                                       side_effect=[model.kernel, model.hid] * 2))
        self.enterContext(patch.object(win, "os", name="nt")).name = "nt"
        self.enterContext(patch.object(win, "monotonic", lambda: board.now))

        @contextmanager
        def framed(path, deadline=lambda: None):
            board.deadline = deadline
            with self.original_reports(path, deadline) as exchange:
                yield exchange

        self.enterContext(patch.object(win, "_reports", framed))
        result = self.launch(history=WARM).recover(evidence=self.root / "warm")
        self.assertEqual(len(result), 2048)
        self.assertEqual(model.kernel.CreateFileW.call_count, 2)
        self.assertEqual(board.regs[t.RESET_HISTORY], WARM)
        self.assertEqual((board.pulses, board.releases, board.resumes), (2, 1, 1))

    def test_wrong_image(self):
        self.template.write_bytes(self.image + b"X")
        with self.assertRaises(ValueError):
            self.launch()
        self.assertEqual(self.target.sessions, 0)

    def test_wrong_history(self):
        self.target.regs[t.RESET_HISTORY] = WARM
        with self.assertRaises(ValueError):
            self.launch()
        self.assertEqual(self.target.pulses, 0)

    def test_refusal(self):
        with self.assertRaisesRegex(ValueError, "approval"):
            self.launch(lambda proposal: True)
        self.assertEqual(self.target.written, 0)

    def test_expiration(self):
        def slow(proposal):
            self.target.now += 91
            return proposal

        with self.assertRaisesRegex(ValueError, "approval"):
            self.launch(slow)
        self.assertEqual(self.target.written, 0)

    def test_changed_bank(self):
        self.target.damage = 3
        with self.assertRaisesRegex(ValueError, "changed bank"):
            self.launch()
        self.assertEqual(self.target.written, 0)

    def test_lost_ack(self):
        self.target.fault = "short"
        with self.assertRaisesRegex(ValueError, "short sampler"):
            self.launch()
        self.assertEqual((self.target.transfer_count, self.target.releases), (17, 0))

    def test_unexpected_fault(self):
        self.target.fault = "handler"
        with self.assertRaisesRegex(ValueError, "core context"):
            self.launch()
        self.assertEqual(self.target.pulses, 1)

    def test_outside_stack(self):
        self.target.fault = "spill"
        with self.assertRaisesRegex(ValueError, "unexpected SRAM change"):
            self.launch()
        self.assertEqual((self.target.pulses, self.target.releases), (1, 1))

    def test_wrong_pc(self):
        self.target.fault = "wrong-pc"
        with self.assertRaisesRegex(ValueError, "reset entry"):
            self.launch()
        self.assertEqual(self.target.releases, 0)

    def test_missing_stop(self):
        self.target.fault = "no-stop"
        with self.assertRaises(TimeoutError):
            self.launch()
        self.assertEqual((self.target.releases, self.target.pulses), (1, 1))

    def test_late_stop(self):
        self.target.fault = "late"
        with self.assertRaises(TimeoutError):
            self.launch()
        self.assertEqual(self.target.sessions, 1)

    def test_changed_valid_report(self):
        pending = self.launch()
        second = Transition(self.image, nonce=self.target.nonce)
        second.put(0x40010C08, 0x2C0)
        self.assertEqual(second.run(), ac.DONE)
        second.verify()
        offset = ac.MAIL - t.RAM
        self.target.ram[offset:offset + ac.SIZE] = second.cpu.mem_read(ac.MAIL, ac.SIZE)
        with self.assertRaisesRegex(ValueError, "changed records"):
            pending.recover(evidence=self.root / "recover")
        self.assertEqual(self.target.pulses, 1)

    def test_damaged_recovery(self):
        pending = self.launch()
        self.target.ram[ac.GUARD - t.RAM] ^= 1
        with self.assertRaises(ValueError):
            pending.recover(evidence=self.root / "recover")
        self.assertEqual(self.target.pulses, 1)
        self.assertFalse((self.root / "recover/records.bin").exists())


class HidBudget(unittest.TestCase):
    def test_expired_before_issue(self):
        operation = Mock()
        with self.assertRaises(TimeoutError):
            win._io(Mock(CreateEventW=lambda *args: 1), None, operation, bytes(65), 0)
        operation.assert_not_called()

    def test_success_after_deadline(self):
        def complete(handle, buffer, size, count, request):
            count._obj.value = size
            return True

        kernel = Mock()
        kernel.CreateEventW.return_value = 1
        with patch.object(win, "monotonic", side_effect=[0, 0.251]), self.assertRaises(TimeoutError):
            win._io(kernel, None, complete, bytes(65), 0.250)
        kernel.CancelIoEx.assert_not_called()
        kernel.CloseHandle.assert_called_once()

    def test_pending(self):
        for seconds in (0.125, 0.251):
            kernel = Mock()
            kernel.CreateEventW.return_value = 1
            kernel.WaitForSingleObject.return_value = 258
            with patch.object(c, "get_last_error", create=True, return_value=997), \
                    patch.object(win, "monotonic", side_effect=[0, seconds]), self.assertRaises(TimeoutError):
                win._io(kernel, None, Mock(return_value=False), bytes(65), 0.250)
            if seconds < 0.250:
                kernel.WaitForSingleObject.assert_called_once_with(unittest.mock.ANY, 125)
            else:
                kernel.WaitForSingleObject.assert_not_called()
            kernel.CancelIoEx.assert_called_once()
            kernel.GetOverlappedResult.assert_called_once()
            kernel.CloseHandle.assert_called_once()


if __name__ == "__main__":
    unittest.main()
