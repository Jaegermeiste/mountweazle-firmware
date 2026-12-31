# SPDX-License-Identifier: MIT
"""Packet regressions. No HID driver, real UID, executable template or target."""
from dataclasses import replace
from hashlib import sha256
from struct import pack
import unittest
from unittest.mock import patch

import maintenance_authority as a
import maintenance_transfer as t
from store_plan import Step
from test_maintenance_transfer import BASELINE, IMAGE, Probe, STOCK, UID

SAMPLE = pack("<128I", 0x20028000, 0x20000EC1, *([0x20000B31] * 126)).ljust(24268, bytes(1))
INSTALL = Step(1, "install", 0, 1, b"synthetic")
STEPS = (INSTALL, Step(2, "critical", 8, 1, b""), Step(3, "replace", 1, 2, b"second"),
         Step(4, "routine", 12, 1, b""), Step(5, "replace", 0, 3, INSTALL.candidate))


class ShadowProbe(Probe):
    def __init__(self, fault="", prior=(), step=INSTALL):
        super().__init__(fault)
        self.prior = prior
        self.step = step
        self.starts = 0
        self.core = {}

    def _reset_state(self):
        self.regs[0x40021004] = 0
        self.core = {15: 0x080009D0, 16: 0x01000000, 17: 0x20000630, 20: 0}

    def _pin(self, data):
        previous = self.pulses
        reply = super()._pin(data)
        if self.pulses != previous:
            self._reset_state()
        return reply

    def _block(self, data):
        result = super()._block(data)
        if self.written == 60 and data[3] == 13:
            if self.fault == "short":
                return bytes((13, 0, 1))
            if self.fault == "halt":
                self.regs[t.DHCSR] |= t.RESET
        return result

    def _debug(self, address, value):
        if address == 0xE000EDF8:
            assert self.regs[0xE000EDF0] == 0x30003
            self.regs[address] = value
        elif address == 0xE000EDF4:
            index = value & 0xffff
            assert index in (0, 1, 2, 3, 15, 16, 17, 20)
            if value & 0x10000:
                assert self.regs[0xE000EDF0] == 0x30003 and self.regs[0xE000EDFC] == 1
                self.core[index] = self.regs[0xE000EDF8]
                if self.fault == "register" and index == 1:
                    self.core[index] ^= 4
            else:
                self.regs[0xE000EDF8] = self.core[index]
        elif address == 0xE000EDF0 and value == 0xA05F0001 and self.regs[0xE000EDFC]:
            self._execute()
        elif address == t.DHCSR and value == 0xA05F0001:
            assert self.starts == 1 and self.core[15] == 0x080009D0
            assert self.regs[t.DEMCR] == 0 and self.regs[t.DHCSR] == 0x30003
            self.regs[0x40021004] = 0xA869E40A
            self.regs[t.DHCSR] = 0x10001
            self.resumes += 1
        else:
            super()._debug(address, value)

    def _execute(self):
        self.starts += 1
        assert self.starts == self.pulses == 1
        number = self.step.number
        assert self.core == {0: number, 1: 0xffffffff - number, 2: 0x1c000003, 3: 7,
                             15: 0x20000ec0, 16: 0x01000000, 17: 0x20028000, 20: 1}
        seed = STOCK[-55 * 2048:]
        for item in self.prior:
            seed = item.apply(seed)
        assert self.ram[0xa800:0x26000] == seed
        request, offer, after = self.step.envelope(UID, seed)
        assert self.ram[0x9000:0xa800] == request.ljust(6144, bytes(1))
        assert self.ram[0x4a64:0x4a64+2096] == offer.ljust(2096, bytes(1))
        self.ram[0xa800:0x26000] = after
        if self.fault != "unspent":
            self.ram[0x9000:0x9004] = bytes(4)
        self._completed()

    def _completed(self):
        self._reset_state()
        self.regs[0x20009000] = int.from_bytes(self.ram[0x9000:0x9004], "little")
        self.regs[0xE000EDF0] = 0x02030003
        if self.fault == "denied":
            self.regs[0xE000EDF0] = 0x30003
        elif self.fault == "wdt":
            self.regs[0x40021024] |= 1 << 29
        elif self.fault == "running":
            self.regs[t.DHCSR] = 0x10001
        elif self.fault == "guard":
            self.ram[0x26000] ^= 1
        elif self.fault == "wrong-page":
            self.ram[0x25fff] ^= 1
        elif self.fault == "flash":
            self.flash[-1] ^= 1
        elif self.fault == "lost-ack":
            raise TimeoutError("release reply lost")


def exercise_link(image, uid, history, prior, step, execute):
    """Route the pinned ARM replay through the HID packet model, without a driver."""
    import test_maintenance_transfer as packets

    class LinkedProbe(ShadowProbe):
        def _execute(self):
            self.starts += 1
            assert self.starts == self.pulses == 1
            execute(self.ram, self.core)
            self.regs[t.RESET_HISTORY] |= a.SOFTWARE
            self._completed()

    probe = LinkedProbe()
    probe.regs[t.RESET_HISTORY] = history & ~t.PIN_RESET
    session = a.ShadowSession(probe.exchange)
    baseline = t.Baseline(uid, STOCK)
    with patch.object(t, "sleep"), patch.object(packets, "UID", uid):
        receipt = session.run_shadow(baseline, image, prior, step, lambda review: review)
    assert receipt.history == history and session.stage == "stock verified"
    assert probe.starts == probe.resumes == 1 and probe.flash == STOCK


class Launch(unittest.TestCase):
    def setUp(self):
        for mock in (patch.object(t, "sleep"), patch.object(a, "DIGEST", sha256(SAMPLE).hexdigest())):
            mock.start()
            self.addCleanup(mock.stop)

    def test_both_channels(self):
        for index, step in enumerate(STEPS):
            prior = STEPS[:index]
            probe = ShadowProbe(prior=prior, step=step)
            session = a.ShadowSession(probe.exchange)
            receipt = session.run_shadow(BASELINE, SAMPLE, prior, step, lambda p: p)
            self.assertEqual(receipt.page, step.page)
            self.assertEqual(receipt.stock_digest, sha256(STOCK).hexdigest())
            self.assertNotEqual(receipt.shadow_before, receipt.shadow_after)
            self.assertEqual((session.stage, probe.starts, probe.resumes), ("stock verified", 1, 1))
            self.assertEqual(probe.flash, STOCK)
            with self.assertRaises(t.RecoveryError):
                session.run_shadow(BASELINE, SAMPLE, prior, step, lambda p: p)

    def test_preflight(self):
        probe = ShadowProbe()
        for image, prior, step in ((IMAGE, (), INSTALL), (SAMPLE[:-1], (), INSTALL),
                                   (SAMPLE[:-1] + b"x", (), INSTALL),
                                   (SAMPLE, (), replace(INSTALL, page=1)),
                                   (SAMPLE, (INSTALL,), replace(STEPS[1], number=1)),
                                   (SAMPLE, (), replace(INSTALL, operation="recover-first"))):
            with self.assertRaises((t.RecoveryError, ValueError)):
                a.ShadowSession(probe.exchange).run_shadow(BASELINE, image, prior, step, lambda p: p)
        with self.assertRaises(t.RecoveryError):
            t.placement(SAMPLE)
        self.assertEqual(probe.reports, 0)

    def test_approval_at_stop(self):
        for change in ("copy", "refuse", "reset", "history", "store", "resume", "dma"):
            probe = ShadowProbe()
            def decide(review):
                self.assertEqual((probe.pulses, probe.written), (1, 0))
                if change == "copy":
                    return replace(review)
                if change == "refuse":
                    return False
                if change == "reset":
                    probe.regs[t.DHCSR] |= t.RESET
                if change == "history":
                    probe.regs[t.RESET_HISTORY] ^= 1 << 28
                if change == "store":
                    probe.flash[-1] ^= 1
                if change == "resume":
                    probe.regs[t.DHCSR] = 0x10001
                if change == "dma":
                    probe.regs[0x40021014] |= 1
                return review
            with self.assertRaises(t.RecoveryError):
                a.ShadowSession(probe.exchange).run_shadow(BASELINE, SAMPLE, (), INSTALL, decide)
            self.assertEqual((probe.written, probe.starts, probe.resumes), (0, 0, 0))

    def test_selector_scope(self):
        probe = ShadowProbe()
        session = a.ShadowSession(probe.exchange)
        for selector in (4, 13, 18, 19, 0x10010, 0x10012, 0x20001):
            with self.assertRaises(t.RecoveryError):
                session._selector(selector)
        self.assertEqual(probe.reports, 0)

    def test_time_for_recovery(self):
        probe = ShadowProbe()
        session = a.ShadowSession(probe.exchange)
        session._deadline = t.monotonic() + 160
        with self.assertRaisesRegex(t.RecoveryError, "insufficient verification time"):
            session.run_shadow(BASELINE, SAMPLE, (), INSTALL, lambda p: p)
        self.assertEqual((probe.starts, probe.resumes), (0, 0))

    def test_uncertain_completion(self):
        probe = ShadowProbe("running")
        session = a.ShadowSession(probe.exchange)
        with patch.object(a, "monotonic", side_effect=(session._deadline - 300, 0, 1, 4)):
            with self.assertRaisesRegex(t.RecoveryError, "missing completion reset"):
                session.run_shadow(BASELINE, SAMPLE, (), INSTALL, lambda p: p)
        self.assertEqual((probe.starts, probe.resumes), (1, 0))

    def test_prior_reset_fault(self):
        for flags in (0, 1 << 29, 1 << 30, 1 << 31, 1 << 26):
            probe = ShadowProbe()
            probe.regs[t.RESET_HISTORY] = flags
            with self.assertRaises(t.RecoveryError):
                a.ShadowSession(probe.exchange).run_shadow(BASELINE, SAMPLE, (), INSTALL, self.fail)
            self.assertEqual((probe.written, probe.starts, probe.resumes), (0, 0, 0))

    def test_failures_never_resume_or_retry(self):
        for fault in ("short", "halt", "register", "denied", "unspent", "guard",
                      "wrong-page", "flash", "wdt", "lost-ack"):
            with self.subTest(fault=fault):
                probe = ShadowProbe(fault)
                session = a.ShadowSession(probe.exchange)
                with self.assertRaises((t.RecoveryError, TimeoutError)):
                    session.run_shadow(BASELINE, SAMPLE, (), INSTALL, lambda p: p)
                self.assertEqual(probe.starts, int(fault not in ("short", "halt", "register")))
                self.assertEqual(probe.resumes, 0)
                with self.assertRaises(t.RecoveryError):
                    session.run_shadow(BASELINE, SAMPLE, (), INSTALL, lambda p: p)


if __name__ == "__main__":
    unittest.main()
