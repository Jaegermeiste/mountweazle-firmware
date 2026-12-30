# SPDX-License-Identifier: MIT
"""Independent encodings and interruption evidence for the offline bank model."""
from dataclasses import replace
import struct
import unittest
from unittest.mock import patch

import maintenance_transfer as transfer
from maintenance_outcome import Outcome, Prediction
from test_maintenance_transfer import BASELINE, Probe, STEPS, STOCK
from test_store_readback import encode, flip, replace as write_page


class OutcomeTests(unittest.TestCase):
    def test_independent_history_and_all_halfword_boundaries(self):
        # Fixtures use settings on 0/1 and single events on 8/12. Build the
        # entire chain independently of the host's record placement planner.
        image = STOCK
        for index, step in enumerate(STEPS):
            prediction = Prediction.derive(BASELINE, STEPS[:index], step)
            self.assertEqual(prediction.before, image)
            self.assertIs(prediction.classify(image, image), Outcome.UNCHANGED)
            if step.candidate:
                page = encode(step.candidate, step.generation)
            else:
                kind = 3 if step.operation == "critical" else 2
                page = encode(struct.pack("<HIIQ", kind, step.number, 1, 0), 1, b"MWEV")
            after = write_page(image, step.page, page)
            self.assertEqual(prediction.after, after)
            self.assertIs(prediction.classify(image, after), Outcome.UNKNOWN)
            for cut in range(0, 2048, 2):
                interrupted = write_page(image, step.page, page[:cut].ljust(2048, b"\xff"))
                result = Outcome.UNCHANGED if image == interrupted else Outcome.PARTIAL
                self.assertIs(prediction.classify(interrupted, interrupted), result)
            self.assertIs(prediction.classify(after, after), Outcome.COMMITTED)
            image = after

    def test_unexplained_changes_block_recovery(self):
        prediction = Prediction.derive(BASELINE, STEPS[:-1], STEPS[-1])
        with patch.object(transfer, "sleep"):
            for sector in range(128):
                changed = flip(prediction.after, sector * 2048 + 101)
                self.assertIs(prediction.classify(changed, changed), Outcome.UNKNOWN)
                probe = Probe()
                probe.flash[:] = changed
                with self.assertRaisesRegex(transfer.RecoveryError, "recovery baseline"):
                    transfer.Session(probe.exchange).recover_committed(BASELINE, STEPS)
                self.assertEqual((probe.pulses, probe.resumes, probe.written), (0, 0, 0))

    def test_damaged_target_and_missing_evidence(self):
        prediction = Prediction.derive(BASELINE, (), STEPS[0])
        image = prediction.after
        for invalid in (image[:-1], bytearray(image), image + b"x",
                        flip(image, prediction.start + 2042), flip(image, prediction.start + 2047),
                        write_page(image, 0, b"M" + b"\xff" * 2047)):
            self.assertIs(prediction.classify(invalid, invalid), Outcome.UNKNOWN)
            self.assertIs(prediction.classify(image, invalid), Outcome.UNKNOWN)

    def test_invalid_history(self):
        for invalid in (replace(STEPS[1], page=9), replace(STEPS[1], number=STEPS[0].number),
                        replace(STEPS[1], generation=2)):
            with self.assertRaises((ValueError, transfer.RecoveryError)):
                Prediction.derive(BASELINE, STEPS[:1], invalid)


if __name__ == "__main__":
    unittest.main()
