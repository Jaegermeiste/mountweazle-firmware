# SPDX-License-Identifier: MIT
"""Host-only checks for comparable replay artifacts."""
import copy
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from profile_report import CASES, capture, compare, read


class Reports(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        for build, protocol in CASES:
            row = dict(build=build, protocol=protocol, thread_bytes=4096, irq_bytes=1024,
                       irq_peak=None, emulated_handler_bytes=8, entries={"poll": {"bytes": 84}},
                       max_thumb_instructions={"poll": 120})
            (self.folder / f"{build}-{protocol}.json").write_text(json.dumps(row))
        self.before = self.snapshot()
        self.after = copy.deepcopy(self.before)
        self.after["revision"] = "b" * 40
        self.case = self.after["profiles"]["debug-store-full"]

    def snapshot(self):
        return capture(self.folder, "a" * 40, "workload-1", "tools-1")

    def test_same_measurements(self):
        result = compare(self.before, self.after)
        self.assertEqual(result["cases"], 18)
        self.assertEqual(result["changes"], [])
        self.assertEqual(len(result["unknown"]), 18)

    def test_known_deltas(self):
        self.case["entries"]["poll"]["bytes"] = 80
        self.case["max_thumb_instructions"]["poll"] = 123
        result = compare(self.before, self.after)
        self.assertEqual([(r["case"], r["metric"], r["delta"]) for r in result["changes"]],
                         [("debug-store-full", "instructions.poll", 3),
                          ("debug-store-full", "stack.poll", -4)])

    def test_unknown_is_not_zero(self):
        self.case["irq_peak"] = 40
        result = compare(self.before, self.after)
        self.assertEqual(result["changes"], [])
        self.assertIn(dict(case="debug-store-full", metric="irq.peak", before=None, after=40),
                      result["unknown"])

    def test_incompatible_inputs(self):
        for field in ("workload", "toolchain", "schema", "revision"):
            with self.subTest(field=field), self.assertRaises(ValueError):
                compare(self.before, dict(self.after, **{field: "other"}))

    def test_disappearing_metric(self):
        self.case["entries"]["new"] = {"bytes": 4}
        with self.assertRaisesRegex(ValueError, "metric set"):
            compare(self.before, self.after)

    def test_invalid_counts(self):
        for count in (True, None, -1, 3.5):
            self.case["entries"]["poll"]["bytes"] = count
            with self.subTest(count=count), self.assertRaisesRegex(ValueError, "invalid count"):
                compare(self.before, self.after)

    def test_wrong_build_and_missing_case(self):
        self.case["build"] = "prod"
        with self.assertRaisesRegex(ValueError, "misidentified"):
            compare(self.before, self.after)
        (self.folder / "prod-ufi.json").unlink()
        with self.assertRaisesRegex(ValueError, "matrix"):
            self.snapshot()

    def test_duplicate_fields(self):
        path = self.folder / "prod-ufi.json"
        path.write_text('{"build":"prod","build":"debug"}')
        with self.assertRaisesRegex(ValueError, "duplicate"):
            read(path)


if __name__ == "__main__":
    unittest.main()
