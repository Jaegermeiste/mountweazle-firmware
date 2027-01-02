# SPDX-License-Identifier: MIT
"""Offline only. Carry one simulated SRAM and flash bank across watchdog expiry."""
from hashlib import sha256
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

import acquisition as ac
import binding
import maintenance_transfer as t
import sampler_adapter
import stock_gpio
from test_acquisition import CTRL, DEBUG, TRACE
from test_binding import BANK, BASELINE, COLD, WARM
from test_clock_loss import Monitored, RequestedNmi
from test_reset_binding import Board, WINDOW
from test_reset_clock import Transition
from test_selection import ARM_SEQUENCE, COMMAND, CONFIG, INPUT, LATCH, MASK, Selection
from test_watchdog_recovery import RestartedBoard


class Passive(Selection):
    """Observe the same independent clock. Even a preload must fail."""

    def write(self, cpu, access, address, size, value, context):
        if address in CONFIG + LATCH + COMMAND:
            raise AssertionError("passive control drove a GPIO")
        super().write(cpu, access, address, size, value, context)

    def run(self):
        return Transition.run(self, instruction_limit=1500000)


class SelectionBoard(Board):
    transition = Monitored

    def launch(self, stop_count=None):
        # Never depend on being able to read SRAM before the watchdog fires.
        probe = self.replay
        self.gate.entry(self.snapshot(), probe.cpu.mem_read)
        self.regs[t.DHCSR] = t.READY | t.ENABLE
        if isinstance(probe, Passive):
            t.require(probe.run() == ac.DONE and not probe.events, "passive control failed")
            t.require(tuple(probe.get(r) for r in CONFIG) == (INPUT, INPUT)
                      and tuple(probe.get(r) for r in LATCH) == (0, 0), "passive output")
        elif isinstance(probe, RequestedNmi):
            # Four comparators on this V4.1. The sampler starts with counting off.
            probe.put(CTRL, 0x40000000)
            probe.run_to_request()
            handler, _ = probe.enter_exception(2)
            probe.cpu.emu_start(handler, 0, count=80)
            t.require(probe.get(ac.MAIL) == 10 and not probe.acks, "wrong NMI source")
            t.require(tuple(probe.get(r) for r in LATCH) == MASK, "NMI release")
        elif stop_count is None:
            t.require(probe.run() == ac.DONE and probe.arms == 1, "selection incomplete")
            t.require(tuple(probe.get(r) for r in CONFIG) == (INPUT, INPUT)
                      and tuple(probe.get(r) for r in LATCH) == MASK, "release")
        else:
            probe.stop_at_count(stop_count)
            t.require(probe.get(ac.MAIL + 8) == stop_count, "incorrect stall")
        t.require(tuple(probe.watch.commands) == ARM_SEQUENCE, "watchdog setup")
        self.ram[WINDOW] = probe.cpu.mem_read(ac.BASE, ac.TOP - ac.BASE)
        probe.watch.advance(2048)


class RetainedBoard(RestartedBoard):
    def __init__(self, board, gpio):
        super().__init__(board.replay, board.gate.history, gpio)
        # Model retention explicitly. Do not substitute a pristine bank or
        # regenerate the report from the known sequence after reset.
        self.flash = board.flash
        self.ram = board.ram
        self.capture = board.gate
        self.passive = isinstance(board.replay, Passive)

    def read_capture(self, *, interrupted_pin=None):
        session = t.Session(self.exchange)
        session._preflight(BASELINE, BANK, False, False)
        t.require(session.initial_status & t.STATE == 0, "new reset")
        self.running(session, 0)
        capture = self.capture
        args = (capture.image, capture.nonce, capture.digest, session._read_bytes)
        if interrupted_pin is None:
            verify = ac.verify if self.passive else ac.verify_selection
            data = verify(*args)
        else:
            data = ac.verify_interruption(*args, pin=interrupted_pin)
        self.running(session, 0)
        session._finish()
        return data

    def records(self):
        self.verify()
        first = self.read_capture()
        t.require(first == self.read_capture(), "changed capture")
        if self.passive:
            for _, port_a, port_b in ac.RECORD.iter_unpack(first):
                t.require((port_a, port_b) == (0x1A, 0x6D8), "unexpected idle levels")
        return first


class InterruptedBoard(RetainedBoard):
    """Model the interrupted timing scope on the V4.1, including debug retention."""

    def __init__(self, board, gpio, pin):
        super().__init__(board, gpio)
        self.pin = pin
        self.regs.update({reg: board.replay.get(reg) for reg in (DEBUG, CTRL)})
        self.cleanup = []

    def _debug(self, address, value):
        if address in (CTRL, DEBUG):
            expected = [(CTRL, 0x40000000), (DEBUG, 0)]
            t.require(self.cleanup + [(address, value)] == expected[:len(self.cleanup) + 1],
                      "trace cleanup order")
            self.cleanup.append((address, value))
            self.regs[address] = value
            return
        t.require(len(self.cleanup) == 2, "trace still enabled")
        super()._debug(address, value)

    def running(self, session, debug):
        if not self.cleanup:
            t.require(debug == t.ENABLE and session._read(DEBUG) == TRACE
                      and session._read(CTRL) == 0x40000001, "unexpected trace retention")
            self.check_running(session, debug, TRACE)
        else:
            super().running(session, debug)

    def before_debug_release(self, session):
        self.running(session, t.ENABLE)
        c = self.capture
        ac.verify_interruption(c.image, c.nonce, c.digest, session._read_bytes, pin=self.pin)
        # Synthetic transport only. No change to the physical adapter allowlist.
        session._address(CTRL)
        session._reg(t.DRW, 0x40000000)
        t.require(session._read(CTRL) == 0x40000000 and session._read(DEBUG) == TRACE,
                  "cycle counter disable")
        session._debug(DEBUG, 0)
        self.running(session, t.ENABLE)


@patch.object(t, "sleep")
class Transfer(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as folder:
            cls.gpio = stock_gpio.build(Path(folder))
            cls.image = ac.build(Path(folder), "-Os", reset_replay=True,
                                 select_replay=True, clock_loss=True)
            cls.passive = ac.build(Path(folder), "-Os", reset_replay=True, retention=True)

    def staged(self, history, nonce, *, passive=False, interrupted_pin=None):
        image = self.passive if passive else self.image
        if interrupted_pin is not None:
            self.assertFalse(passive)
            with tempfile.TemporaryDirectory() as folder:
                image = ac.build(Path(folder), "-Os", reset_replay=True, select_replay=True,
                                 clock_loss=True, nmi_pin=interrupted_pin)
        with self.assertRaisesRegex(ValueError, "image identity"):
            sampler_adapter._plan(image, nonce)
        board = SelectionBoard(history)
        if interrupted_pin is not None:
            board.transition = RequestedNmi
        if passive:
            board.transition = Passive
        board.catch(history)
        # Only the in-memory test Board can stage this build. Restore the
        # passive digest before running a single instruction.
        with patch.object(binding, "RESET_REPLAY", sha256(image).digest()):
            board.stage(image, nonce)
        with self.assertRaisesRegex(ValueError, "image identity"):
            sampler_adapter._plan(image, nonce)
        return board

    def test_interrupted_retention(self, delay):
        for pin in (14, 12):
            with self.subTest(pin=pin):
                board = self.staged(COLD, 9100 + pin, interrupted_pin=pin)
                board.launch()
                recovered = InterruptedBoard(board, self.gpio, pin)
                recovered.verify()
                self.assertEqual(recovered.cleanup, [(CTRL, 0x40000000), (DEBUG, 0)])
                report = recovered.read_capture(interrupted_pin=pin)
                self.assertEqual(report, recovered.read_capture(interrupted_pin=pin))
                self.assertEqual((recovered.banks, recovered.pulses, recovered.resumes), (5, 0, 0))
                self.assertEqual(recovered.written, 0)

    def test_unexpected_trace_retention(self, delay):
        board = self.staged(COLD, 9130, interrupted_pin=14)
        board.launch()
        for address, value in ((DEBUG, 0), (DEBUG, TRACE | 1), (CTRL, 0x40000000), (CTRL, 3)):
            with self.subTest(address=address, value=value):
                recovered = InterruptedBoard(board, self.gpio, 14)
                recovered.regs[address] = value
                with self.assertRaisesRegex(t.RecoveryError, "unexpected trace retention"):
                    recovered.verify()
                self.assertFalse(recovered.cleanup)
                self.assertEqual(recovered.debug_releases, 0)

    def test_passive_retention(self, delay):
        for options in ({}, {"reset_replay": True, "select_replay": True},
                        {"reset_replay": True, "clock_loss": True}):
            with self.assertRaisesRegex(ValueError, "passive reset"):
                ac.build(Path("."), "-Os", retention=True, **options)
        for history, nonce in ((COLD, 9016), (WARM, 9018)):
            board = self.staged(history, nonce, passive=True)
            board.launch()
            recovered = RetainedBoard(board, self.gpio)
            self.assertEqual(len(recovered.records()), ac.SAMPLES * ac.RECORD.size)
            self.assertLessEqual(ac.TOP - board.replay.floor, 256)
            print("Passive watchdog stack", ac.TOP - board.replay.floor)

    def test_passive_lick_deadline(self, delay):
        for history in (COLD, WARM):
            for ready_after in (1, 65536, 65537):
                with self.subTest(history=history, ready_after=ready_after):
                    probe = Passive(self.passive, history=history, nonce=9019)
                    probe.watch.ready_after = ready_after
                    ready = ready_after <= 65536
                    self.assertEqual(probe.run(), ac.DONE if ready else 3)
                    self.assertEqual(probe.watch.lick_reads, min(ready_after, 65536))
                    self.assertEqual(tuple(probe.watch.commands), ARM_SEQUENCE if ready else ())
                    self.assertFalse(probe.events)

    def test_passive_fault_evidence(self, delay):
        # Previous firmware collapsed these failures into identical reports.
        for history in (COLD, WARM):
            for fault, stage, observed in (
                ("enable-lost",   0x20, history),
                ("new-reset",     0x20, history | (1 << 29) | 1),
                ("no-clock",      0x21, history | 1),
                ("lost-on-start", 0x25, history),
                ("busy",         0x32, 2),
                ("wrong-reload", 0x34, 510),
                ("clock",        0x60, 0),
                ("lost-lick",    0x55, history | 1),
            ):
                with self.subTest(history=history, fault=fault):
                    probe = Passive(self.passive, history=history, nonce=9018,
                                    fault=fault, phase=0)
                    self.assertEqual(probe.run(), 3)
                    report = probe.cpu.mem_read(ac.MAIL, ac.SIZE)
                    count = ac.SAMPLES if fault == "lost-lick" else 0
                    self.assertEqual(ac.HEADER.unpack_from(report),
                                     (3, 9018, count, observed, stage, ac.CANARY))
                    self.assertFalse(probe.events)
                    if stage in (0x20, 0x21):
                        self.assertFalse(probe.watch.commands)
                        self.assertEqual(probe.watch.lick_reads, 65536 if stage == 0x21 else 1)
                    self.assertLessEqual(ac.TOP - probe.floor, 256)
                    with self.assertRaisesRegex(ValueError, "completion"):
                        ac.verify(self.passive, 9018, sha256(self.passive).digest(),
                                  probe.cpu.mem_read)

    def test_passive_refuses_unarmed_watchdog(self, delay):
        board = self.staged(COLD, 9017, passive=True)
        board.replay.inject = "wrong-reload"
        with self.assertRaisesRegex(t.RecoveryError, "passive control failed"):
            board.launch()
        self.assertFalse(board.replay.events)
        self.assertEqual(board.replay.get(ac.MAIL + 8), 0)

    def test_complete(self, delay):
        for history, nonce in ((COLD, 9011), (WARM, 9012)):
            board = self.staged(history, nonce)
            board.launch()
            result = RetainedBoard(board, self.gpio)
            self.assertEqual(len(result.records()), ac.SAMPLES * ac.RECORD.size)
            self.assertEqual((result.banks, result.pulses, result.resumes), (5, 0, 0))
            with self.assertRaisesRegex(t.RecoveryError, "consumed"):
                result.records()

    def test_stalls(self, delay):
        for count in (32, 128):
            board = self.staged(COLD, count)
            board.launch(count)
            result = RetainedBoard(board, self.gpio)
            with self.assertRaisesRegex(ValueError, "completion"):
                result.records()
            self.assertEqual(result.debug_releases, 1)

    def test_misdirected_selection_with_valid_checksum(self, delay):
        board = self.staged(WARM, 9013)
        board.launch()
        result = RetainedBoard(board, self.gpio)
        offset = ac.MAIL - t.RAM
        report = memoryview(result.ram)[offset:offset + ac.SIZE]
        # Reverse the two selections without changing cadence or record count.
        first = ac.HEADER.size + 32 * ac.RECORD.size
        second = ac.HEADER.size + 128 * ac.RECORD.size
        for index in range(64):
            a = first + index * ac.RECORD.size + 4
            b = second + index * ac.RECORD.size + 4
            report[a:a + 4], report[b:b + 4] = bytes(report[b:b + 4]), bytes(report[a:a + 4])
        _, nonce, _, _, width, _ = ac.HEADER.unpack_from(report)
        words = struct.unpack_from(f"<{ac.SAMPLES * 2}I", report, ac.HEADER.size)
        digest = 2166136261
        for word in (nonce, *words, width):
            digest = (digest ^ word) * 16777619 & 0xFFFFFFFF
        ac.WORD.pack_into(report, 12, digest)
        with self.assertRaisesRegex(ValueError, "unexpected selection"):
            result.records()

    def test_stale_and_changed_reports(self, delay):
        class Unstable(RetainedBoard):
            def read_capture(self, *, interrupted_pin=None):
                data = super().read_capture()
                return data if self.banks == 4 else data[:-1]

        board = self.staged(COLD, 9014)
        board.launch()
        with self.assertRaisesRegex(t.RecoveryError, "changed capture"):
            Unstable(board, self.gpio).records()
        other = self.staged(COLD, 9015)
        other.launch()
        other.ram[WINDOW] = board.ram[WINDOW]
        with self.assertRaisesRegex(ValueError, "completion"):
            RetainedBoard(other, self.gpio).records()

    def test_damage(self, delay):
        for address in (ac.BASE, ac.MAIL + 4, ac.MAIL + ac.HEADER.size, ac.GUARD, t.FLASH):
            board = self.staged(WARM, address)
            board.launch()
            result = RetainedBoard(board, self.gpio)
            if address == t.FLASH:
                result.flash[0] ^= 1
            else:
                result.ram[address - t.RAM] ^= 1
            with self.assertRaises((ValueError, t.RecoveryError)):
                result.records()


if __name__ == "__main__":
    unittest.main()
