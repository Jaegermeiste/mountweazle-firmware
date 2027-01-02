# SPDX-License-Identifier: MIT
"""Offline bridge from the ARM watchdog to two synthetic SWD sessions."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import acquisition as ac
import binding
import maintenance_transfer as transfer
import stock_gpio
from maintenance_transfer import require
from test_acquisition import APB, CFG, CLOCK, PORT_A, PORT_B, VTOR
from test_binding import BANK, COLD, WARM, RecoveryProbe
from test_maintenance_transfer import BASELINE
from test_selection import CONFIG, HISTORY, INPUT, LATCH, PUSH_PULL, Selection

WDT_RESET    = 1 << 29
LICK_RUNNING = 3
TICK = 0xE000E018


class RestartedBoard(RecoveryProbe):
    """Only a model. No transport parameter, pin command or target memory write."""

    def __init__(self, replay, before, code):
        require(before in (COLD, WARM) and replay.watch.expired, "missing expiry")
        require(all(replay.get(mode) == INPUT for mode in CONFIG), "select still driven")
        # The V4.1 passive control retained both LICK bits through WDT
        # reset. Carry the observed word and check it independently below.
        super().__init__(replay.get(HISTORY))
        port_a, port_b = stock_gpio.initialize(code, *(replay.get(mode) for mode in CONFIG))
        self.expected_history = before | WDT_RESET | LICK_RUNNING
        self.consumed = False
        self.debug_releases = 0
        # Simulated stock startup, not execution of the installed bootloader.
        self.regs.update({transfer.DHCSR: transfer.READY | transfer.RESET | transfer.ENABLE,
                          transfer.DEMCR: 0, VTOR: transfer.STOCK, CFG: CLOCK, APB: 12,
                          PORT_A: port_a, PORT_B: port_b})

    def _debug(self, address, value):
        # Only turn off debug on an already running model. Never unhalt it.
        require(address == transfer.DHCSR and value == transfer.DEBUG_KEY
                and not self.debug_releases and self.regs[address] & transfer.STATE == transfer.ENABLE,
                "unexpected debug write")
        self.debug_releases += 1
        super()._debug(address, value)

    def _pin(self, data):
        raise AssertionError("no pin pulse after watchdog")

    def _block(self, data):
        require(data[3] == transfer.DRW | transfer.READ, "recovery is read-only")
        return super()._block(data)

    def running(self, session, debug):
        self.check_running(session, debug, 0)

    def check_running(self, session, debug, trace):
        read = session._read
        require(read(transfer.DHCSR) & transfer.STATE == debug
                and read(transfer.DEMCR) == trace, "unexpected debug state")
        require(read(HISTORY) == self.expected_history, "unexpected watchdog history")
        require(read(VTOR) == transfer.STOCK and read(CFG) == CLOCK, "stock startup")
        require(read(APB) & 12 == 12 and read(PORT_A) & 0x1E == 0x1E
                and read(PORT_B) & 0x2C0 == 0x2C0, "active controller output")

    def before_debug_release(self, session):
        self.running(session, transfer.ENABLE)

    def verify(self):
        require(not self.consumed, "observation consumed")
        self.consumed = True
        expected = transfer.committed_image(BASELINE, binding.HISTORY)
        first = transfer.Session(self.exchange)
        first._connect(recovering=True, after_reset=True)
        self.first_status = first._read(transfer.DHCSR)
        require(self.first_status & transfer.STATE == transfer.RESET | transfer.ENABLE,
                "missing clean reset edge")
        first._identity(BASELINE)
        self.running(first, transfer.ENABLE)
        tick = first._read(TICK)
        require(first._read_bytes(transfer.FLASH, transfer.FLASH_BYTES) == expected,
                "first bank mismatch")
        require(first._read(TICK) != tick, "stopped tick")
        first._identity(BASELINE)
        self.before_debug_release(first)
        first._debug(transfer.DHCSR, transfer.DEBUG_KEY)
        first._stock(BASELINE, expected)
        self.running(first, 0)
        first._finish()

        # Another connection must see no second reset and the same full bank.
        second = transfer.Session(self.exchange)
        second._preflight(BASELINE, expected, False, False)
        require(second.initial_status & transfer.STATE == 0, "reset on reconnect")
        self.running(second, 0)
        second._finish()


@patch.object(transfer, "sleep")
class WatchdogRecovery(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as folder:
            cls.gpio = stock_gpio.build(Path(folder))
            cls.images = [ac.build(Path(folder), option, reset_replay=True, select_replay=True)
                          for option in ("-Os", "-O2")]

    def stall(self, image, history, unit):
        replay = Selection(image, history=history)
        replay.stop_at_count((32, 128)[unit])
        self.assertEqual(replay.get(CONFIG[unit]), PUSH_PULL[unit])
        self.assertEqual(replay.get(LATCH[unit]), 0)
        self.assertEqual(replay.get(ac.MAIL), 1)
        replay.watch.advance(2047)
        with self.assertRaisesRegex(transfer.RecoveryError, "missing expiry"):
            RestartedBoard(replay, history, self.gpio)
        replay.watch.advance(1)
        return replay

    def test_both_positions(self, delay):
        for image in self.images:
            for history in (COLD, WARM):
                for unit in (0, 1):
                    with self.subTest(history=history, unit=unit):
                        replay = self.stall(image, history, unit)
                        board = RestartedBoard(replay, history, self.gpio)
                        board.verify()
                        self.assertEqual(board.banks, 3)
                        self.assertEqual(board.flash, BANK)
                        self.assertEqual(board.debug_releases, 1)
                        self.assertFalse(board.power)
                        self.assertEqual((board.pulses, board.resumes, board.written), (0, 0, 0))
                        with self.assertRaisesRegex(ValueError, "completion"):
                            ac.checked_records(image, replay.nonce, replay.digest, replay.cpu.mem_read)
                        with self.assertRaisesRegex(transfer.RecoveryError, "consumed"):
                            board.verify()

    def test_exception_and_normal_completion(self, delay):
        for image in self.images:
            for vector in (2, 3, None):
                replay = Selection(image)
                if vector is None:
                    self.assertEqual(replay.run(), ac.DONE)
                else:
                    replay.stop_at_count(128)
                    handler, _ = replay.enter_exception(vector)
                    replay.cpu.emu_start(handler, 0, count=64)
                    self.assertEqual(replay.get(ac.MAIL), 10)
                replay.watch.advance(2048)
                board = RestartedBoard(replay, COLD, self.gpio)
                self.assertIsNone(board.verify())  # Recovery never exports a mailbox.
                self.assertEqual(board.banks, 3)
                self.assertEqual((board.pulses, board.resumes, board.written), (0, 0, 0))

    def test_missing_independent_clock(self, delay):
        for image in self.images:
            replay = Selection(image)
            replay.stop_at_count(32)
            replay.put(HISTORY, replay.get(HISTORY) & ~2)
            replay.watch.advance(4096)
            self.assertEqual(replay.get(CONFIG[0]), PUSH_PULL[0])
            self.assertEqual(replay.get(LATCH[0]), 0)
            with self.assertRaisesRegex(transfer.RecoveryError, "missing expiry"):
                RestartedBoard(replay, COLD, self.gpio)

    def test_recheck_before_debug_release(self, delay):
        class ChangedDuringRead(RestartedBoard):
            def _block(self, data):
                result = super()._block(data)
                if self.banks == 1:
                    self.regs[PORT_B] &= ~512
                return result

        replay = self.stall(self.images[0], COLD, 0)
        board = ChangedDuringRead(replay, COLD, self.gpio)
        with self.assertRaisesRegex(transfer.RecoveryError, "active controller output"):
            board.verify()
        self.assertEqual(board.debug_releases, 0)

    def test_stopped_stock_tick(self, delay):
        class Stalled(RestartedBoard):
            def _single(self, data):
                tick = self.regs[TICK]
                result = super()._single(data)
                self.regs[TICK] = tick
                return result

        board = Stalled(self.stall(self.images[0], COLD, 1), COLD, self.gpio)
        with self.assertRaisesRegex(transfer.RecoveryError, "stopped tick"):
            board.verify()
        self.assertEqual(board.debug_releases, 0)

    def test_unsafe_startup(self, delay):
        # A helper that simply returns without the preload must fail.
        with self.assertRaisesRegex(transfer.RecoveryError, "unsafe GPIO startup"):
            stock_gpio.initialize(b"\x70\x47", INPUT, INPUT)
        with self.assertRaisesRegex(transfer.RecoveryError, "inherited output"):
            stock_gpio.initialize(self.gpio, PUSH_PULL[0], INPUT)

    def test_failures_are_terminal(self, delay):
        replay = self.stall(self.images[0], WARM, 1)
        for register, mask in (
            (transfer.DHCSR, transfer.RESET), (transfer.DHCSR, transfer.LOCKUP),
            (transfer.DHCSR, transfer.HALT), (transfer.DEMCR, 1),
            (HISTORY, 1), (HISTORY, 2), (HISTORY, LICK_RUNNING),
            (HISTORY, WDT_RESET), (HISTORY, 1 << 28), (HISTORY, 1 << 30),
            (VTOR, 4), (CFG, 1), (APB, 4), (0x40022010, 128),
            (0xE0042004, 256), (PORT_A, 16), (PORT_B, 512), (PORT_B, 128),
        ):
            with self.subTest(register=register, mask=mask):
                board = RestartedBoard(replay, WARM, self.gpio)
                board.regs[register] ^= mask
                with self.assertRaises(transfer.RecoveryError):
                    board.verify()
                self.assertEqual(board.debug_releases, 0)
                with self.assertRaisesRegex(transfer.RecoveryError, "consumed"):
                    board.verify()

    def test_each_bank_and_reconnect(self, delay):
        replay = self.stall(self.images[0], COLD, 0)
        for damaged in (1, 2, 3):
            board = RestartedBoard(replay, COLD, self.gpio)
            board.damage = damaged
            with self.assertRaisesRegex(transfer.RecoveryError, "bank mismatch|stock comparison"):
                board.verify()
            self.assertEqual(board.banks, damaged)
            self.assertEqual(board.debug_releases, int(damaged > 1))

        class ResetAgain(RestartedBoard):
            def exchange(self, report):
                if report[1] == 2 and self.debug_releases:
                    self.regs[transfer.DHCSR] |= transfer.RESET
                return super().exchange(report)

        with self.assertRaisesRegex(transfer.RecoveryError, "reset on reconnect"):
            ResetAgain(replay, COLD, self.gpio).verify()


if __name__ == "__main__":
    unittest.main()
