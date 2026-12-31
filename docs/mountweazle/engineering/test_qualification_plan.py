# SPDX-License-Identifier: MIT
"""Offline negative controls for the closed 915 continuation."""
from dataclasses import replace
import json
import struct
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import maintenance_physical as bank
import maintenance_transfer as transfer
from maintenance_authority import PIN_POWER, SOFTWARE
from maintenance_outcome import Outcome, STORE_OFFSET
from qualification_plan import IMAGES, PLAN, PRIOR, predict
from test_maintenance_transfer import BASELINE, Probe


class Qualification(unittest.TestCase):
    def test_chained_images(self):
        prior = PRIOR
        current = transfer.committed_image(BASELINE, prior)
        for step, page in zip(PLAN, (None, 9, 13, 10, None), strict=True):
            result = predict(BASELINE, prior, step)
            self.assertEqual(current, result.before)
            current = result.after
            if page is None:
                self.assertEqual(result.classify(current, current), Outcome.UNCHANGED)
                erased = current[:STORE_OFFSET] + bytes([255]) * transfer.PAGE + current[STORE_OFFSET + transfer.PAGE:]
                self.assertEqual(result.classify(erased, erased), Outcome.UNKNOWN)
                continue
            self.assertEqual(result.start, STORE_OFFSET + page * transfer.PAGE)
            self.assertEqual(result.classify(current, current), Outcome.COMMITTED)
            self.assertEqual(result.classify(result.before, current), Outcome.UNKNOWN)
            prior += (step,)

    def test_no_substitutions(self):
        for index, step in enumerate(PLAN):
            prior = PRIOR + PLAN[1:index]
            for changed in (replace(step, page=step.page + 1), replace(step, generation=2.0),
                            replace(step, number=step.number + 100), replace(step, candidate=b""),
                            replace(step, candidate=bytearray(step.candidate))):
                with self.assertRaises(transfer.RecoveryError):
                    predict(BASELINE, prior, changed)
            for invalid in (prior[:-1], prior[::-1], list(prior),
                            (replace(prior[0], generation=True),) + prior[1:]):
                with self.assertRaises(transfer.RecoveryError):
                    predict(BASELINE, invalid, step)

    def test_retired_cold_observer(self):
        self.assertEqual(PLAN[-1].number, 921)
        with self.assertRaisesRegex(transfer.RecoveryError, "unreviewed"):
            predict(BASELINE, PRIOR + PLAN[1:-1], replace(PLAN[-1], number=920))

    def test_observer_fields(self):
        for step in (PLAN[0], PLAN[-1]):
            raw = struct.pack("<I", 3) + step.candidate + struct.pack("<I", step.number)
            bank.verify_report(raw, None, step)
            for pos in range(len(raw)):
                with self.assertRaises(transfer.RecoveryError):
                    bank.verify_report(raw[:pos] + bytes([raw[pos] ^ 1]) + raw[pos + 1:], None, step)
            with self.assertRaises(transfer.RecoveryError):
                bank.verify_report(raw[:-1], None, step)

    def test_slow_preflight_disconnects_before_halt(self):
        self.assertTrue(bank.verification_fits(49.1))
        self.assertFalse(bank.verification_fits(80))
        probe = Probe()
        probe.flash[:] = transfer.committed_image(BASELINE, PRIOR)
        session = bank.PhysicalSession(probe.exchange)
        with (TemporaryDirectory() as root, patch.object(bank, "validate"),
              patch.object(probe, "_debug", wraps=probe._debug) as debug,
              patch.object(transfer, "sleep"), patch.object(bank, "monotonic", side_effect=[0, 80])):
            with self.assertRaisesRegex(transfer.RecoveryError, "too slow"):
                session.run(BASELINE, bytes(transfer.IMAGE_BYTES), PRIOR, PLAN[0],
                            lambda _: self.fail("unexpected review"), Path(root) / "reads")
        self.assertEqual(session.stage, "stopped before reset")
        debug.assert_not_called()
        self.assertEqual(probe.regs[transfer.DHCSR] & transfer.STATE, 0)
        self.assertEqual(probe.regs[transfer.DEMCR], 0)
        self.assertFalse(probe.power or probe.pulses or probe.resumes or probe.written)

    def test_cold_observer_refuses_new_software_flag(self):
        # Reproduce the 920 stop and move the same fault to each earlier
        # boundary. A warm start must be rejected before the initial halt.
        class ColdProbe(Probe):
            def _debug(self, address, value):
                super()._debug(address, value)
                if (address, self.fault) in ((transfer.DHCSR, "pre-reset"), (transfer.DEMCR, "catch-armed")):
                    self.regs[transfer.RESET_HISTORY] |= SOFTWARE

            def _single(self, data):
                result = super()._single(data)
                if self.fault == "pre-assert" and self.regs[transfer.DEMCR] and self.tar == transfer.RESET_HISTORY:
                    if data[2] == transfer.DRW | transfer.READ:
                        self.regs[transfer.RESET_HISTORY] |= SOFTWARE
                return result

            def _pin(self, data):
                result = super()._pin(data)
                if self.pulses and self.fault == "reset":
                    self.regs[transfer.RESET_HISTORY] |= SOFTWARE
                return result

        prior = PRIOR + PLAN[1:-1]
        before = transfer.committed_image(BASELINE, prior)
        for phase in ("running", "pre-reset", "catch-armed", "pre-assert", "reset"):
            probe = ColdProbe(phase)
            probe.flash[:] = before
            probe.regs[transfer.RESET_HISTORY] = PIN_POWER | (SOFTWARE if phase == "running" else 0)
            session = bank.PhysicalSession(probe.exchange)
            with (self.subTest(phase=phase), TemporaryDirectory() as root,
                  patch.object(bank, "validate"), patch.object(transfer, "sleep")):
                folder = Path(root) / "reads"
                reason = "cold observation required" if phase == "running" else "reset history"
                with self.assertRaisesRegex(transfer.RecoveryError, reason):
                    session.run(BASELINE, bytes(transfer.IMAGE_BYTES), prior, PLAN[-1],
                                lambda _: self.fail("unexpected review"), folder)
                if phase == "reset":
                    record = json.loads((folder / "reset.json").read_bytes())
                    self.assertEqual(record["caught"], 0x02030003)
                    self.assertEqual(record["before"], PIN_POWER)
                    sample = record["after"]
                else:
                    sample, = transfer.WORD.unpack((folder / (phase + ".bin")).read_bytes())
                self.assertEqual(sample, PIN_POWER | SOFTWARE)
                self.assertEqual((probe.pulses, probe.resumes, probe.written), (int(phase == "reset"), 0, 0))
                self.assertFalse((folder / "proposal.json").exists())
                self.assertEqual(probe.flash, before)
                if phase == "running":
                    self.assertEqual(probe.regs[transfer.DHCSR] & transfer.STATE, 0)
                    self.assertFalse(probe.power)

    def test_history_boundary(self):
        for step in PLAN[1:-1]:
            bank.check_history(step, PIN_POWER | SOFTWARE)
            with self.assertRaises(transfer.RecoveryError):
                bank.check_history(step, PIN_POWER)
        bank.check_history(PLAN[-1], PIN_POWER)
        with self.assertRaises(transfer.RecoveryError):
            bank.check_history(PLAN[-1], PIN_POWER | SOFTWARE)

    def test_images_are_distinct_and_pinned(self):
        for name, (_, entry, trap, permit) in IMAGES.items():
            data = transfer.VECTORS.pack(transfer.TOP, entry | 1, *([trap | 1] * 126))
            image = data.ljust(transfer.IMAGE_BYTES, bytes(1))
            operation = "observe" if name == "observe" else "crash"
            other = "crash" if name == "observe" else "observe"
            with self.assertRaisesRegex(transfer.RecoveryError, "vectors"):
                bank.validate(image, other)
            with self.assertRaisesRegex(transfer.RecoveryError, "unreviewed"):
                bank.validate(image, operation)
            pos = permit - transfer.IMAGE
            with self.assertRaisesRegex(transfer.RecoveryError, "nonempty"):
                bank.validate(image[:pos] + b"x" + image[pos + 1:], operation)


if __name__ == "__main__":
    unittest.main()
