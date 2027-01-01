# SPDX-License-Identifier: MIT
"""Offline clock detector, asynchronous selection release and watchdog recovery."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import acquisition as ac
import maintenance_transfer as transfer
import sampler_adapter
import stock_gpio
import unicorn as uc
from unicorn import arm_const as arm
from test_acquisition import CFG
from test_binding import COLD, WARM
from test_reset_clock import SOURCE
from test_selection import ARM_SEQUENCE, COMMAND, CONFIG, INPUT, LATCH, MASK, Selection
from test_watchdog_recovery import RestartedBoard

FLAGS = 0x40021008
DETECTOR, FAILED, ACK = 1 << 19, 1 << 7, 1 << 23


class Monitored(Selection):
    def __init__(self, image, history=COLD, fault=None, **entry):
        super().__init__(image, history=history, **entry)
        self.initial[FLAGS] = 0
        self.put(FLAGS, FAILED if fault == "pending" else 0)
        self.injection = fault
        self.arms = 0
        self.acks = []

    def write(self, cpu, access, address, size, value, context):
        if address == SOURCE and value & DETECTOR:
            if (size != 4 or self.arms or value != 0x030B5A83 or
                    tuple(self.watch.commands) != ARM_SEQUENCE):
                raise AssertionError("invalid detector admission")
            self.arms += 1
            return
        if address in CONFIG and value != INPUT and not self.get(SOURCE) & DETECTOR:
            raise AssertionError("unmonitored selection")
        if address == FLAGS:
            if size != 4 or value != ACK | (self.get(FLAGS) & 0x1F00):
                raise AssertionError("unexpected flag clear or enable change")
            self.acks.append(value)
            return
        super().write(cpu, access, address, size, value, context)

    def read(self, cpu, access, address, size, value, context):
        if self.arms:
            if self.injection == "lost-enable":
                self.put(SOURCE, self.get(SOURCE) & ~DETECTOR)
            if self.injection == "racing":
                self.put(FLAGS, FAILED)
            if self.injection == "late" and self.events:
                self.put(FLAGS, FAILED)
        super().read(cpu, access, address, size, value, context)


class ClockLoss(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as folder:
            cls.gpio = stock_gpio.build(Path(folder))
            cls.images = [ac.build(Path(folder), option, reset_replay=True,
                                   select_replay=True, clock_loss=True)
                          for option in ("-Os", "-O2")]

    def test_admission(self):
        with self.assertRaisesRegex(ValueError, "requires selection"):
            ac.build(Path("."), "-Os", clock_loss=True)
        for image in self.images:
            with self.assertRaisesRegex(ValueError, "image identity"):
                sampler_adapter._plan(image, 1)
            good = Monitored(image)
            self.assertEqual(good.run(), ac.DONE)
            self.assertEqual(good.arms, 1)
            self.assertEqual(good.events, [(0, True), (0, False), (1, True), (1, False)])
            self.assertFalse(good.acks)
            for fault in ("pending", "lost-enable", "racing", "late"):
                with self.subTest(fault=fault):
                    rejected = Monitored(image, fault=fault)
                    self.assertNotEqual(rejected.run(), ac.DONE)
                    self.assertEqual(rejected.arms, int(fault != "pending"))
                    self.assertEqual(rejected.events, [(0, True), (0, False)] if fault == "late" else [])
                    self.assertEqual([rejected.get(reg) for reg in CONFIG], [INPUT, INPUT])
                    self.assertFalse(rejected.acks)


    def interrupt(self, probe, failed):
        # Model the completed failover at exception entry, never the latency.
        # Leave unrelated status and enable bits set to catch broad clears.
        flags = 0x151F
        if failed:
            self.assertTrue(probe.get(SOURCE) & DETECTOR)
            probe.put(SOURCE, 0x5A83)
            probe.put(CFG, probe.get(CFG) & ~15)
            flags |= FAILED
        probe.put(FLAGS, flags)
        handler, stack = probe.enter_exception(2)
        cpu = probe.cpu
        accesses = []

        def trace(cpu, access, address, size, value, context):
            accesses.append((access, address, size, value if access == uc.UC_MEM_WRITE else None))

        hook = cpu.hook_add(uc.UC_HOOK_MEM_READ | uc.UC_HOOK_MEM_WRITE, trace)
        cpu.emu_start(handler, 0, count=64)
        cpu.hook_del(hook)
        expected = [(uc.UC_MEM_WRITE, reg, 4, mask) for reg, mask in zip(COMMAND, MASK)]
        expected.extend([(uc.UC_MEM_WRITE, ac.MAIL, 4, 10), (uc.UC_MEM_READ, FLAGS, 4, None)])
        if failed:
            expected.append((uc.UC_MEM_WRITE, FLAGS, 4, ACK | 0x1500))
        self.assertEqual(accesses, expected)
        self.assertEqual(probe.acks, [ACK | 0x1500] if failed else [])
        self.assertEqual(tuple(probe.get(reg) for reg in LATCH), MASK)
        self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_SP), stack)
        self.assertEqual(probe.get(ac.GUARD), ac.CANARY)
        self.assertEqual(probe.get(ac.MAIL), 10)
        pc = cpu.reg_read(arm.UC_ARM_REG_PC)
        self.assertEqual(cpu.mem_read(pc, 2), b"\xfe\xe7")
        cpu.emu_start(pc | 1, 0, count=32)
        self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_PC), pc)
        with self.assertRaisesRegex(ValueError, "completion"):
            ac.checked_records(probe.image, probe.nonce, probe.digest, cpu.mem_read)

    def test_clock_loss_preempts_hardfault_during_release(self):
        # Stop immediately after the first release, after the second and
        # after invalidation. NMI must still repeat both releases safely.
        for image in self.images:
            for sample in (32, 128):
                for completed in (4, 6, 11):
                    with self.subTest(sample=sample, completed=completed):
                        probe = Monitored(image)
                        probe.stop_at_count(sample)
                        handler, _ = probe.enter_exception(3)
                        probe.cpu.emu_start(handler, 0, count=completed)
                        self.assertFalse(probe.acks)
                        self.interrupt(probe, True)
                        probe.watch.advance(2048)
                        self.assertTrue(probe.watch.expired)
                        self.assertEqual([probe.get(reg) for reg in CONFIG], [INPUT, INPUT])

    @patch.object(transfer, "sleep")
    def test_active_loss_and_unrelated_nmi(self, delay):
        for image in self.images:
            for history in (COLD, WARM):
                for unit, count in enumerate((32, 128)):
                    for failed in (True, False):
                        with self.subTest(history=history, unit=unit, failed=failed):
                            probe = Monitored(image, history)
                            probe.stop_at_count(count)
                            self.assertEqual(probe.events[-1], (unit, True))
                            self.interrupt(probe, failed)
                            self.assertEqual(probe.events[-1], (unit, False))
                            probe.watch.advance(2048)
                            board = RestartedBoard(probe, history, self.gpio)
                            board.verify()
                            self.assertEqual(board.banks, 3)
                            self.assertEqual((board.pulses, board.resumes, board.written), (0, 0, 0))
                            fresh = Monitored(image, board.expected_history)
                            self.assertNotEqual(fresh.run(), ac.DONE)
                            self.assertFalse(fresh.events or fresh.arms)



class RequestedNmi(Monitored):
    """Observe the fixture's ICSR store before modeling exception entry."""

    def write(self, cpu, access, address, size, value, context):
        if address == 0xE000ED04:
            if size != 4 or value != 1 << 31 or self.get(address):
                raise AssertionError("invalid NMI request")
            # Stop at the next instruction so a missing-delivery test
            # resumes after the store, without issuing a second request.
            def after_store(cpu, pc, size, context):
                cpu.hook_del(hook)
                cpu.emu_stop()

            hook = cpu.hook_add(uc.UC_HOOK_CODE, after_store)
            return
        super().write(cpu, access, address, size, value, context)

    def run_to_request(self):
        _, entry, handler = ac.vectors(self.image)
        self.cpu.emu_start(entry | 1, handler, count=1500000)
        if self.get(0xE000ED04) != 1 << 31:
            raise AssertionError("missing software NMI")


class InterruptedSelection(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as folder:
            cls.gpio = stock_gpio.build(Path(folder))
            cls.images = [(pin, ac.build(Path(folder), option, reset_replay=True,
                                         select_replay=True, clock_loss=True, nmi_pin=pin))
                          for option in ("-Os", "-O2") for pin in (14, 12)]

    def test_isolation(self):
        for pin, monitored in ((12, False), (14, False), (13, True), (14.0, True)):
            with self.assertRaisesRegex(ValueError, "NMI requires"):
                ac.build(Path("."), "-Os", reset_replay=True, select_replay=True,
                         clock_loss=monitored, nmi_pin=pin)
        for _, image in self.images:
            with self.assertRaisesRegex(ValueError, "image identity"):
                sampler_adapter._plan(image, 1)

    def trigger(self, image, pin, history=COLD):
        probe = RequestedNmi(image, history)
        probe.run_to_request()
        self.assertEqual(probe.get(ac.MAIL + 8), 40 if pin == 14 else 136)
        self.assertEqual(probe.events, [(0, True)] if pin == 14 else
                         [(0, True), (0, False), (1, True)])
        self.assertEqual(tuple(probe.watch.commands), ARM_SEQUENCE)
        return probe

    def deliver(self, probe, vector=2):
        handler, stack = probe.enter_exception(vector)
        probe.cpu.emu_start(handler, 0, count=80)
        self.assertEqual(probe.cpu.reg_read(arm.UC_ARM_REG_SP), stack)
        pc = probe.cpu.reg_read(arm.UC_ARM_REG_PC)
        self.assertEqual(probe.cpu.mem_read(pc, 2), b"\xfe\xe7")
        self.assertEqual(probe.get(ac.MAIL), 10)

    @patch.object(transfer, "sleep")
    def test_release_then_recovery(self, delay):
        for pin, image in self.images:
            for history in (COLD, WARM):
                with self.subTest(pin=pin, size=len(image), history=history):
                    probe = self.trigger(image, pin, history)
                    self.deliver(probe)
                    self.assertEqual(probe.events[-1], (int(pin == 12), False))
                    self.assertFalse(probe.acks)
                    self.assertEqual(tuple(probe.get(reg) for reg in LATCH), MASK)
                    args = (image, probe.nonce, probe.digest, probe.cpu.mem_read)
                    with self.assertRaisesRegex(ValueError, "completion"):
                        ac.verify_selection(*args)
                    probe.watch.advance(2048)
                    board = RestartedBoard(probe, history, self.gpio)
                    board.verify()
                    self.assertEqual((board.banks, board.pulses, board.resumes), (3, 0, 0))
                    self.assertEqual(len(ac.verify_interruption(*args, pin=pin)), ac.SIZE)

    def test_missing_delivery_does_not_advance(self):
        for pin, image in self.images:
            probe = self.trigger(image, pin)
            before = list(probe.events)
            probe.cpu.emu_start(probe.cpu.reg_read(arm.UC_ARM_REG_PC) | 1, 0, count=30000)
            self.assertEqual(probe.events, before)
            self.assertEqual(probe.get(ac.MAIL), 1)
            probe.watch.advance(2048)
            self.assertTrue(probe.watch.expired)

    def test_evidence_refusals(self):
        for pin, image in self.images[:2]:
            for fault in ("stuck", "source", "hardfault", "corrupt", "tail", "peer"):
                with self.subTest(pin=pin, fault=fault):
                    probe = self.trigger(image, pin)
                    if fault == "stuck":
                        probe.drop_release = int(pin == 12)
                    if fault == "source":
                        probe.put(FLAGS, FAILED)
                    self.deliver(probe, 3 if fault == "hardfault" else 2)
                    if fault == "corrupt":
                        probe.put(ac.MAIL + ac.HEADER.size, 1)
                    if fault == "tail":
                        probe.put(ac.MAIL + ac.SIZE - 24, 1)
                    with self.assertRaises(ValueError):
                        ac.verify_interruption(image, probe.nonce, probe.digest, probe.cpu.mem_read,
                                               pin={14: 12, 12: 14}[pin] if fault == "peer" else pin)


if __name__ == "__main__":
    unittest.main()
