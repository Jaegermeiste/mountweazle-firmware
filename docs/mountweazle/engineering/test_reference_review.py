# SPDX-License-Identifier: MIT
import hashlib
import io
import json
import unittest
from unittest.mock import Mock

from reference_review import MANIFEST, review


class ReferenceReview(unittest.TestCase):
    def setUp(self):
        self.rows = json.loads(MANIFEST.read_text())
        self.indexes = [r for r in self.rows if r["file"].startswith("t10-")]

    def test_coverage_and_access(self):
        self.assertEqual(len({r["file"] for r in self.rows}), len(self.rows))
        self.assertEqual(len(self.indexes), 5)
        fetch = Mock(side_effect=lambda *a, **kw: io.BytesIO(b"index"))
        for row in self.indexes:
            row["sha256"] = hashlib.sha256(b"index").hexdigest()
        self.assertEqual(review(self.rows, fetch), (5, []))
        self.assertEqual([call.args[0] for call in fetch.call_args_list],
                         [row["url"] for row in self.indexes])

    def test_drift_and_network_failure_preserve_pins(self):
        before = json.dumps(self.rows)
        fetch = Mock(side_effect=[TimeoutError(), io.BytesIO(b"form")])
        count, errors = review(self.indexes[:2], fetch)
        self.assertEqual((count, len(errors)), (2, 2))
        self.assertEqual(json.dumps(self.rows), before)

    def test_reject_missing_or_restricted_indexes(self):
        fetch = Mock()
        for rows in ([], [dict(self.indexes[0], sha256=None)],
                     [dict(self.indexes[0], url="https://www.t10.org/cgi-bin/ac.pl")]):
            with self.assertRaises(ValueError):
                review(rows, fetch)
        fetch.assert_not_called()
