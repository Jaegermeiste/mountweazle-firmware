# SPDX-License-Identifier: MIT
"""Offline negative controls for the closed 915 continuation."""
from dataclasses import replace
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

    def test_observer_fields(self):
        for step in (PLAN[0], PLAN[-1]):
            raw = struct.pack("<I", 3) + step.candidate + struct.pack("<I", step.number)
            bank.verify_report(raw, None, step)
            for pos in range(len(raw)):
                with self.assertRaises(transfer.RecoveryError):
                    bank.verify_report(raw[:pos] + bytes([raw[pos] ^ 1]) + raw[pos + 1:], None, step)
            with self.assertRaises(transfer.RecoveryError):
                bank.verify_report(raw[:-1], None, step)

    def test_slow_preflight_disconnects_without_reset(self):
        self.assertTrue(bank.verification_fits(49.1))
        self.assertFalse(bank.verification_fits(80))
        probe = Probe()
        probe.flash[:] = transfer.committed_image(BASELINE, PRIOR)
        session = bank.PhysicalSession(probe.exchange)
        with (TemporaryDirectory() as root, patch.object(bank, "validate"),
              patch.object(transfer, "sleep"), patch.object(bank, "monotonic", side_effect=[0, 80])):
            with self.assertRaisesRegex(transfer.RecoveryError, "too slow"):
                session.run(BASELINE, bytes(transfer.IMAGE_BYTES), PRIOR, PLAN[0],
                            lambda _: self.fail("unexpected review"), Path(root) / "reads")
        self.assertEqual(session.stage, "stopped before reset")
        self.assertFalse(probe.pulses or probe.resumes or probe.written)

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
