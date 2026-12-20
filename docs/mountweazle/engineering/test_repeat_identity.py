# SPDX-License-Identifier: MIT
import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest

import repeat_identity
from test_compare_identity import capture


class RepeatIdentity(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.args = []
        for role in repeat_identity.ROLES:
            self.args.append("--" + role.replace("_", "-"))
            for phase in range(2):
                path = self.root / f"PRIVATE-{role}-{phase}.json"
                sample = capture("GenDisk" if role == "diagnostics" else "USBSTOR\\GenSFloppy")
                sample["ObservedUtc"] = f"2026-12-20T0{phase}:00:00Z"
                path.write_text(json.dumps(sample))
                self.args.append(str(path))

    def run_check(self, args, expected):
        output = io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            self.assertEqual(repeat_identity.main(args), expected)
        self.assertNotIn("PRIVATE", output.getvalue())
        if expected != 2:
            return json.loads(output.getvalue())

    def test_single_and_composite(self):
        for start in range(0, len(self.args), 3):
            self.run_check(self.args[start:start + 3], 0)
        report = self.run_check(self.args, 0)
        self.assertEqual(set(report), set(repeat_identity.ROLES))

    def test_generic_or_ambiguous_floppy_requires_review(self):
        path = Path(self.args[2])
        for token in ("GenDisk", "Unknown", "USBSTOR\\GenSFloppy"):
            sample = capture(token)
            if token.endswith("GenSFloppy"):
                sample["Observation"]["Nodes"][0]["Compatible"].append("GenDisk")
                sample["Observation"]["GenDisk"] = True
            path.write_text(json.dumps(sample))
            report = self.run_check(self.args, 1)
            self.assertTrue(report["drive_a"]["needs_review"])
            self.assertFalse(report["drive_b"]["needs_review"])

    def test_binding_change_or_missing_evidence(self):
        path = Path(self.args[2])
        original = path.read_text()
        for index, change in ((1, {"Service": "changed"}), (0, {"Class": None}),
                              (0, {"Hardware": []}), (1, {"Hardware": ["PRIVATE-change"]}),
                              (0, {"Driver": " "}), (1, {"Status": "Error"})):
            sample = json.loads(original)
            sample["Observation"]["Nodes"][index].update(change)
            path.write_text(json.dumps(sample))
            self.run_check(self.args, 1)

    def test_cross_session_or_duplicate_input(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            repeat_identity.main(self.args + self.args[:3])
        self.run_check(self.args[:4] + self.args[1:3], 2)
        path = Path(self.args[2])
        original = path.read_text()
        for change in ({"WindowsBuild": "10.0.22000"},
                       {"ObservedUtc": "2026-12-20T00:00:00Z"}):
            sample = json.loads(original)
            sample.update(change)
            path.write_text(json.dumps(sample))
            self.run_check(self.args, 2)


if __name__ == "__main__":
    unittest.main()
