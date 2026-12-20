# SPDX-License-Identifier: MIT
"""Offline structure checks only. Reviewers assess the evidence itself."""
import csv
from datetime import date
import json
from pathlib import Path
import unittest
from urllib.parse import urlsplit


ENGINEERING = Path(__file__).resolve().parent
ROOT = ENGINEERING.parents[2]


class SecurityLessons(unittest.TestCase):
    def test_public_register(self):
        mapping = json.loads((ENGINEERING / "github-traceability.json").read_text())
        issues = {str(issue["number"]) for issue in mapping["issues"].values()}
        with (ENGINEERING.parent / "TRACEABILITY.csv").open(newline="") as source:
            tests = {row["id"]: row["test_id"] for row in csv.DictReader(source)}
        with (ENGINEERING / "security-lessons.csv").open(newline="") as source:
            rows = list(csv.DictReader(source, strict=True))
        self.assertTrue(rows)
        keys = set()
        for row in rows:
            with self.subTest(key=row["key"]):
                self.assertNotIn(None, row)
                self.assertTrue(all(value and value.strip() for value in row.values()))
                self.assertRegex(row["key"], r"^[a-z0-9]+(?:-[a-z0-9]+)*$")
                self.assertNotIn(row["key"], keys)
                keys.add(row["key"])
                date.fromisoformat(row["review_date"])
                source_url = urlsplit(row["source"])
                self.assertEqual(source_url.scheme, "https")
                self.assertTrue(source_url.hostname)
                self.assertIsNone(source_url.username)
                self.assertRegex(row["weakness"], r"^CWE-[1-9][0-9]*$")
                self.assertIn(row["relation"], {"direct", "analogy"})
                self.assertIn(row["disposition"], {"planned", "partial", "covered", "inapplicable"})
                self.assertEqual(row["test"], tests[row["requirement"]])
                self.assertIn(row["issue"], issues)
                reference = (ROOT / row["fixture"]).resolve()
                self.assertTrue(reference.is_relative_to(ROOT) and reference.is_file())
