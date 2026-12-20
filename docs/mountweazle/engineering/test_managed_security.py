# SPDX-License-Identifier: MIT
"""Offline checks for the managed analysis evidence policy."""
import unittest

from check_managed_security import EXPECTED, gaps


class ManagedSecurityTests(unittest.TestCase):
    def setUp(self):
        self.setup = dict(state="configured", query_suite="default", schedule="weekly",
                          languages=sorted(EXPECTED))
        self.rows = [dict(id=index, category="/language:" + language, commit_sha="current",
                          clean_upload=True) for index, language in enumerate(sorted(EXPECTED))]

    def test_matching_uploads(self):
        self.assertEqual(gaps(self.setup, self.rows, "current"), [])

    def test_stale_or_missing(self):
        self.assertEqual(len(gaps(self.setup, self.rows, "previous")), 4)
        self.assertEqual(len(gaps(self.setup, self.rows[1:], "current")), 1)

    def test_newer_problem_takes_precedence(self):
        newer = dict(self.rows[0], id=10, clean_upload=False)
        for rows in ([newer] + self.rows, self.rows + [newer]):
            self.assertEqual(len(gaps(self.setup, rows, "current")), 1)

    def test_configuration_drift(self):
        for change in (dict(state="not-configured"), dict(languages=[]),
                       dict(schedule=None), dict(query_suite="other")):
            with self.subTest(change=change):
                self.assertTrue(gaps(self.setup | change, self.rows, "current"))
