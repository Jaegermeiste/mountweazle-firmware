# SPDX-License-Identifier: MIT
import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest

import repeat_identity
from test_compare_identity import capture


class CaptureFixture(unittest.TestCase):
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


class RepeatIdentity(CaptureFixture):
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


class IdentitySeries(CaptureFixture):
    def setUp(self):
        super().setUp()
        self.series = ["--series", str(self.root), "--roles", *repeat_identity.ROLES]
        # Deliberately collect reset before reconnect.
        for index, event in enumerate(("reset", "restart", "reconnect", "resume")):
            folder = self.root / event
            folder.mkdir()
            for role in repeat_identity.ROLES:
                for phase, name in enumerate(("before", "after")):
                    source = self.root / f"PRIVATE-{role}-{phase}.json"
                    sample = json.loads(source.read_text())
                    sample["ObservedUtc"] = f"2026-12-20T{2 * index + phase:02}:00:00Z"
                    sample["Observation"]["Nodes"][0]["Hardware"].append(role)
                    (folder / f"{role}-{name}.json").write_text(json.dumps(sample))

    def test_complete_series_and_single_role(self):
        report = self.run_check(self.series, 0)
        self.assertEqual(len(report), 12)
        self.assertTrue(all(not row["needs_review"] for row in report.values()))
        self.assertEqual(len(self.run_check(self.series[:3] + ["diagnostics"], 0)), 4)

    def test_changed_driver_or_identifier_between_matching_pairs(self):
        for field, value, check in (("Driver", "PRIVATE-version", "same_binding_as_reconnect"),
                                    ("Hardware", ["PRIVATE-device"], "same_ids_as_reconnect")):
            originals = {}
            for phase in ("before", "after"):
                path = self.root / "restart" / f"drive_b-{phase}.json"
                originals[path] = path.read_text()
                sample = json.loads(originals[path])
                sample["Observation"]["Nodes"][1][field] = value
                path.write_text(json.dumps(sample))
            report = self.run_check(self.series, 1)
            changed = report["restart/drive_b"]
            self.assertFalse(changed["pair_needs_review"])
            self.assertFalse(changed[check])
            self.assertEqual([key for key, row in report.items() if row["needs_review"]],
                             ["restart/drive_b"])
            for path, original in originals.items():
                path.write_text(original)

    def test_mixed_pair_and_series_arguments(self):
        for extra in (self.series[:2], self.series[2:], self.args[:3]):
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                repeat_identity.main(self.series + extra)

    def test_change_within_one_pair(self):
        path = self.root / "resume/diagnostics-after.json"
        sample = json.loads(path.read_text())
        sample["Observation"]["Nodes"][0]["Service"] = "PRIVATE-other"
        path.write_text(json.dumps(sample), encoding="utf-16")
        report = self.run_check(self.series, 1)
        self.assertTrue(report["resume/diagnostics"]["pair_needs_review"])
        self.assertTrue(report["resume/diagnostics"]["same_binding_as_reconnect"])

    def test_incomplete_or_reused_evidence(self):
        self.run_check(self.series + ["drive_a"], 2)
        path = self.root / "resume/drive_a-before.json"
        path.write_bytes((self.root / "restart/drive_a-before.json").read_bytes())
        self.run_check(self.series, 2)
        path.unlink()
        self.run_check(self.series, 2)

    def test_whole_event_from_another_build(self):
        for path in (self.root / "restart").glob("*.json"):
            sample = json.loads(path.read_text())
            sample["WindowsBuild"] = "10.0.22000"
            path.write_text(json.dumps(sample))
        self.run_check(self.series, 2)


if __name__ == "__main__":
    unittest.main()
