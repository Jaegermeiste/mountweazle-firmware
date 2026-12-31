# SPDX-License-Identifier: MIT
"""Packet-only deployment tests. Synthetic records, no device or executable payload."""
from dataclasses import replace
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import struct
import unittest
from unittest.mock import patch

import maintenance_authority as shadow
import maintenance_physical as bank
import maintenance_transfer as t
import maintenance_windows as windows
from test_maintenance_authority import ShadowProbe, STEPS, SAMPLE
from test_maintenance_transfer import BASELINE, STOCK, UID
from test_store_readback import flip

IMAGE = t.VECTORS.pack(t.TOP, bank.ENTRY | 1, *([bank.TRAP | 1] * 126)).ljust(t.IMAGE_BYTES, bytes(1))


class BankProbe(ShadowProbe):
    def _execute(self):
        self.starts += 1
        assert self.starts == self.pulses == 1
        assert self.core[15] == bank.ENTRY and self.core[0] == self.step.number
        assert self.core[1] == self.step.number ^ 0xffffffff and self.core[3] == 7
        assert self.core[2] == self.regs[t.RESET_HISTORY] and self.core[20] == 1
        assert self.ram[0xa800:0x26000] == b"\xa5" * (55 * 2048)
        request, offer, result = self.step.envelope(UID, bytes(self.flash[-55 * 2048:]))
        assert self.ram[0x9000:0xa800] == request.ljust(6144, bytes(1))
        assert self.ram[0x4bcc:0x4bcc + 2096] == offer.ljust(2096, bytes(1))
        self.flash[-len(result):] = result
        self.ram[0xa800:0x26000] = result
        self.ram[0x9000:0x9004] = bytes(4)
        page = result[self.step.page * 2048:(self.step.page + 1) * 2048]
        count = sum(pair != 0xffff for (pair,) in struct.iter_unpack("<H", page))
        report = [0x08024800 + 2048 * self.step.page, 1800000, count, 180, self.step.number]
        if self.fault.startswith("report"):
            report[int(self.fault[-1])] = 0
        bank.TIMING.pack_into(self.ram, 0x7220, *report)
        if self.fault == "partial":
            self.flash[(73 + self.step.page + 1) * 2048 - 2] = 0xff
        self.regs[t.RESET_HISTORY] |= shadow.SOFTWARE
        self._completed()


class PhysicalTests(unittest.TestCase):
    def setUp(self):
        root = TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.root = Path(root.name)
        for mock in (patch.object(t, "sleep"), patch.object(shadow, "sleep"),
                     patch.object(bank, "DIGEST", sha256(IMAGE).hexdigest())):
            mock.start()
            self.addCleanup(mock.stop)

    def launch(self, probe, approve=lambda proposal: proposal):
        return bank.PhysicalSession(probe.exchange).run(
            BASELINE, IMAGE, probe.prior, probe.step, approve, self.root / probe.fault)

    def test_first_poll_and_deadline(self):
        session = bank.PhysicalSession(None)
        now = 0
        polls = []

        def wait(delay):
            nonlocal now
            now += delay

        def read(address):
            polls.append((address, round(now, 3)))
            if address == t.RESET_HISTORY:
                return bank.PIN_POWER | shadow.SOFTWARE
            return t.ENABLE if len(polls) == 1 else t.RESET | shadow.HALTED

        with (patch.object(shadow, "monotonic", lambda: now), patch.object(session, "_caught"),
              patch.object(shadow, "sleep", wait), patch.object(session, "_read", read)):
            session._completion(bank.PIN_POWER)
        self.assertEqual(polls, [(t.DHCSR, 0.1), (t.DHCSR, 0.11), (t.RESET_HISTORY, 0.11)])

        with (patch.object(shadow, "monotonic", side_effect=[0, 3]),
              patch.object(session, "_read") as late, self.assertRaisesRegex(t.RecoveryError, "missing")):
            session._completion(bank.PIN_POWER)
        late.assert_not_called()

    def test_failed_first_poll_is_not_retried(self):
        session = bank.PhysicalSession(None)
        with (patch.object(session, "_read", side_effect=TimeoutError) as read,
              self.assertRaises(TimeoutError)):
            session._completion(bank.PIN_POWER)
        read.assert_called_once_with(t.DHCSR)

    def test_all_commands(self):
        before = STOCK
        for index, step in enumerate(STEPS):
            probe = BankProbe(str(index), STEPS[:index], step)
            probe.flash[:] = before
            review = self.launch(probe)
            after = t.committed_image(BASELINE, STEPS[:index + 1])
            self.assertEqual(review.before_digest, sha256(before).hexdigest())
            self.assertEqual(review.after_digest, sha256(after).hexdigest())
            for copy in "AB":
                self.assertEqual((self.root / str(index) / f"before-{copy}.bin").read_bytes(), before)
                self.assertEqual((self.root / str(index) / f"after-{copy}.bin").read_bytes(), after)
            self.assertEqual((probe.pulses, probe.starts, probe.resumes), (1, 1, 1))
            before = after

    def test_no_launch(self):
        for fault in ("halt", "short", "register", "refused", "copy", "changed", "busy"):
            probe = BankProbe(fault)
            def approve(proposal):
                if fault == "changed":
                    probe.flash[-1] ^= 1
                if fault == "busy":
                    probe.regs[0x4002200C] = 1
                if fault == "refused":
                    return None
                return replace(proposal) if fault == "copy" else proposal
            with self.subTest(fault=fault), self.assertRaises(t.RecoveryError):
                self.launch(probe, approve)
            self.assertEqual((probe.starts, probe.resumes), (0, 0))
            self.assertFalse((self.root / fault / "release-intent.json").exists())

    def test_stop_after_unknown_result(self):
        for fault in ("partial", "wdt", "guard", "flash", "wrong-page", "denied",
                      "report0", "report1", "report2", "report3", "report4"):
            probe = BankProbe(fault)
            with self.subTest(fault=fault), self.assertRaises(t.RecoveryError):
                self.launch(probe)
            self.assertEqual((probe.pulses, probe.starts, probe.resumes), (1, 1, 0))
            if fault in ("partial", "flash"):
                self.assertEqual((self.root / fault / "after-B.bin").read_bytes(), probe.flash)

    def test_wrong_template_and_decisions(self):
        for image in (SAMPLE, IMAGE[:-1], flip(IMAGE, 600), flip(IMAGE, bank.PERMIT - t.IMAGE)):
            with self.assertRaises(t.RecoveryError):
                bank.validate(image)
        with self.assertRaises(t.RecoveryError):
            shadow.validate(IMAGE)
        for step in (replace(STEPS[0], page=1), replace(STEPS[0], generation=2),
                     replace(STEPS[0], operation="recover-first")):
            with self.assertRaises((ValueError, t.RecoveryError)):
                bank.prepare(BASELINE, IMAGE, (), step)

    def test_evidence_tampering(self):
        probe = BankProbe("saved")
        receipt = self.launch(probe)
        folder = self.root / "saved"
        self.assertEqual(bank.verify_evidence(folder, BASELINE, (), STEPS[0]), receipt)
        for name in ("running.bin", "catch-armed.bin", "pre-assert.bin",
                     "initial.bin", "pre-reset.bin", "reset.json", "proposal.json", "release-intent.json", "after-B.bin",
                     "before-A.bin", "completion.bin", "stop.json"):
            with self.subTest(name=name):
                path = folder / name
                saved = path.read_bytes()
                path.write_bytes(flip(saved, 0))
                with self.assertRaises((ValueError, t.RecoveryError)):
                    bank.verify_evidence(folder, BASELINE, (), STEPS[0])
                path.write_bytes(saved)

    def test_high_first_sample_cannot_replace_live_idle_check(self):
        receipt = self.launch(BankProbe("old-pins"))
        folder = self.root / "old-pins"
        (folder / "pre-assert.bin").rename(folder / "pin-released.bin")
        self.assertEqual(bank.verify_evidence(folder, BASELINE, (), STEPS[0]), receipt)
        with self.assertRaisesRegex(t.RecoveryError, "high-first"):
            bank.verify_evidence(folder, BASELINE, (), STEPS[0], require_samples=True)

    def test_legacy_evidence_only_for_offline_review(self):
        folder = self.root / "legacy"
        receipt = self.launch(BankProbe("legacy"))
        for name in ("running.bin", "catch-armed.bin", "pre-assert.bin"):
            (folder / name).unlink()
        self.assertEqual(bank.verify_evidence(folder, BASELINE, (), STEPS[0]), receipt)
        with self.assertRaises(FileNotFoundError):
            bank.verify_evidence(folder, BASELINE, (), STEPS[0], require_samples=True)

    def test_refuse_timing_boundary_and_lost_evidence(self):
        prediction = bank.Prediction.derive(BASELINE, (), STEPS[0])
        page = prediction.after[prediction.start:prediction.start + t.PAGE]
        pulses = sum(value != 65535 for value, in struct.iter_unpack("<H", page))
        for erase, longest in ((9900000, 1), (1, 4500)):
            raw = bank.TIMING.pack(0x08024800, erase, pulses, longest, 1)
            with self.assertRaises(t.RecoveryError):
                bank.verify_report(raw, prediction, STEPS[0])
        probe = BankProbe("io")
        with patch.object(bank, "preserve", side_effect=OSError("storage full")), self.assertRaises(OSError):
            self.launch(probe)
        self.assertEqual((probe.pulses, probe.starts, probe.resumes), (0, 0, 0))

    def test_release_reply_lost(self):
        for executed in (False, True):
            folder = self.root / str(executed)

            class LostReply(BankProbe):
                def _execute(inner):
                    self.assertEqual((folder / "release-intent.json").read_bytes(),
                                     (folder / "proposal.json").read_bytes())
                    if executed:
                        super()._execute()
                    raise TimeoutError("release reply")

            probe = LostReply(str(executed))
            with self.assertRaisesRegex(TimeoutError, "release reply"):
                self.launch(probe)
            self.assertEqual((probe.starts, probe.resumes), (int(executed), 0))
            self.assertEqual(json.loads((folder / "stop.json").read_bytes()),
                             dict(status=None, history=None))
            self.assertFalse((folder / "after-A.bin").exists())
            with self.assertRaises(FileExistsError):
                self.launch(probe)

    def test_evidence_failure_before_release(self):
        for name in ("running.bin", "pre-reset.bin", "catch-armed.bin", "pre-assert.bin",
                     "reset.json", "release-intent.json"):
            probe = BankProbe(name)
            original = bank.preserve

            def save(folder, path, data):
                if path == name:
                    raise OSError("full")
                original(folder, path, data)

            with patch.object(bank, "preserve", side_effect=save), patch.object(
                    t, "preserve", side_effect=save), self.assertRaises(OSError):
                self.launch(probe)
            self.assertEqual((probe.pulses, probe.starts, probe.resumes),
                             (int(name.endswith(".json")), 0, 0))

    def test_prior_watchdog_and_inconsistent_reset(self):
        for fault in ("prior", "lost-history"):
            probe = BankProbe(fault)
            if fault == "prior":
                probe.regs[t.RESET_HISTORY] |= 1 << 29
            history = probe.regs[t.RESET_HISTORY]
            with self.assertRaisesRegex(t.RecoveryError, "reset history"):
                self.launch(probe)
            folder = self.root / fault
            self.assertEqual((folder / "running.bin").read_bytes(), t.WORD.pack(history))
            self.assertEqual((folder / "pre-reset.bin").exists(), fault != "prior")
            self.assertEqual((probe.pulses, probe.starts), (int(fault != "prior"), 0))
            if fault != "prior":
                self.assertEqual(json.loads((folder / "reset.json").read_bytes())["before"], history)
            self.assertFalse((folder / "release-intent.json").exists())

    def test_windows_preflight(self):
        template = self.root / "template"
        template.write_bytes(IMAGE)
        first, second = self.root / "first", self.root / "second"
        first.write_bytes(STOCK)
        second.write_bytes(flip(STOCK, 100))
        args = dict(uid=UID, first=first, second=second, recovery=None, template=template, prior=(),
                    step=STEPS[0], approve=lambda proposal: proposal, evidence=self.root / "evidence")
        with patch.object(t.Baseline, "verified", return_value=BASELINE), patch.object(windows, "_session") as usb:
            for pair in ((first, first), (first, second)):
                with self.assertRaises(t.RecoveryError):
                    windows.run_physical("", previous=pair, **args)
            usb.assert_not_called()
            second.write_bytes(STOCK)
            probe = BankProbe()
            usb.return_value.__enter__.return_value = bank.PhysicalSession(probe.exchange)
            windows.run_physical("", previous=(first, second), **args)
            usb.assert_called_once_with("", physical=True)
            with self.assertRaises(t.RecoveryError):
                windows.run_physical("", previous=(first, second), **args)
            self.assertEqual(probe.starts, 1)


if __name__ == "__main__":
    unittest.main()
