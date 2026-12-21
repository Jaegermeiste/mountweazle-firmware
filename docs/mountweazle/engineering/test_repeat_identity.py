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
        for order, role in enumerate(repeat_identity.ROLES):
            self.args.append("--" + role.replace("_", "-"))
            for phase in range(2):
                path = self.root / f"PRIVATE-{role}-{phase}.json"
                sample = capture("GenDisk" if role == "diagnostics" else "USBSTOR\\GenSFloppy")
                sample["ObservedUtc"] = f"2026-12-20T0{phase}:00:0{order}Z"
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

    def test_stable_pairs_with_conflicting_controller_evidence(self):
        for field, value in (("Hardware", ["PRIVATE-other"]), ("Compatible", ["PRIVATE-id"]),
                             ("Service", "PRIVATE-service"), ("Driver", "PRIVATE-version")):
            for name in self.args[4:6]:
                path = Path(name)
                sample = json.loads(path.read_text())
                root = capture("GenDisk")["Observation"]["Nodes"][-1]
                sample["Observation"]["Nodes"][-1] = root
                root[field] = value
                path.write_text(json.dumps(sample))
            report = self.run_check(self.args, 1)
            for row in report.values():
                self.assertTrue(row["same_binding_chain"] and row["same_identifier_chain"])
                self.assertEqual(row["controller_review_phases"], ["before", "after"])
                self.assertTrue(row["needs_review"])

    def test_missing_controller_evidence_even_on_single_role(self):
        for field, value in (("Hardware", [None, " "]), ("Class", None),
                             ("Driver", ""), ("Service", " ")):
            for name in self.args[1:3]:
                sample = capture("USBSTOR\\GenSFloppy")
                sample["ObservedUtc"] = json.loads(Path(name).read_text())["ObservedUtc"]
                sample["Observation"]["Nodes"][-1][field] = value
                Path(name).write_text(json.dumps(sample))
            self.run_check(self.args[:3], 1)

    def test_only_compare_terminal_parent_across_roles(self):
        for name in self.args[4:6]:
            path = Path(name)
            sample = json.loads(path.read_text())
            nodes = sample["Observation"]["Nodes"]
            nodes.insert(1, dict(nodes[0], Hardware=["PRIVATE-function"]))
            nodes[-1].update(Service="private", Compatible=["usb-private"])
            path.write_text(json.dumps(sample))
        self.run_check(self.args, 0)

    def test_seventh_decimal_preserves_capture_order(self):
        paths = [Path(name) for name in self.args[1:3]]
        def stamp(path, fraction):
            sample = json.loads(path.read_text())
            sample["ObservedUtc"] = "2026-12-20T00:00:00." + fraction
            path.write_text(json.dumps(sample))
        stamp(paths[0], "1234567Z")
        stamp(paths[1], "1234568+00:00")
        self.run_check(self.args[:3], 0)
        for invalid in ("1234567+00:00", "1234566Z", "123456789Z", "1234569+01:00"):
            stamp(paths[1], invalid)
            self.run_check(self.args[:3], 2)

    def test_duplicate_role_observation_requires_review_even_when_reencoded(self):
        # Same hardware IDs alone are allowed. A matching instant too is ambiguous.
        self.run_check(self.args, 0)
        sample = json.loads(Path(self.args[1]).read_text())
        sample["ObservedUtc"] = "2026-12-20T00:00:00.0000000+00:00"
        Path(self.args[4]).write_text(json.dumps(sample, indent=2), encoding="utf-16")
        report = self.run_check(self.args, 1)
        for role in ("drive_a", "drive_b"):
            self.assertTrue(report[role]["coincident_observation"])
            self.assertTrue(report[role]["needs_review"])
        self.assertFalse(report["diagnostics"]["needs_review"])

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

    def test_parent_conflict_is_local_to_affected_event(self):
        path = self.root / "restart/diagnostics-after.json"
        sample = json.loads(path.read_text())
        sample["Observation"]["Nodes"][-1]["Hardware"] = ["PRIVATE-other"]
        path.write_text(json.dumps(sample), encoding="utf-16")
        report = self.run_check(self.series, 1)
        for key, row in report.items():
            affected = key.startswith("restart/")
            self.assertEqual(row["controller_review_phases"], ["after"] if affected else [])
            self.assertEqual(row["needs_review"], affected)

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
                # Only the leaf is role-specific. The USB controller is shared.
                sample["Observation"]["Nodes"][0][field] = value
                path.write_text(json.dumps(sample))
            report = self.run_check(self.series, 1)
            changed = report["restart/drive_b"]
            self.assertFalse(changed["pair_needs_review"])
            self.assertFalse(changed[check])
            self.assertEqual([key for key, row in report.items() if row["needs_review"]],
                             ["restart/drive_b"])
            for path, original in originals.items():
                path.write_text(original)

    def test_shared_parent_change_between_experiments(self):
        for path in (self.root / "restart").glob("*.json"):
            sample = json.loads(path.read_text())
            sample["Observation"]["Nodes"][-1]["Driver"] = "PRIVATE-version"
            path.write_text(json.dumps(sample))
        report = self.run_check(self.series, 1)
        for key, row in report.items():
            self.assertFalse(row["pair_needs_review"])
            self.assertEqual(row["needs_review"], key.startswith("restart/"))
            self.assertEqual(row["same_binding_as_reconnect"], not key.startswith("restart/"))

    def test_duplicate_after_capture_marks_both_roles_in_one_event(self):
        folder = self.root / "resume"
        (folder / "drive_b-after.json").write_bytes((folder / "drive_a-after.json").read_bytes())
        report = self.run_check(self.series, 1)
        flagged = {key for key, row in report.items() if row["coincident_observation"]}
        self.assertEqual(flagged, {"resume/drive_a", "resume/drive_b"})
        self.assertTrue(all(report[key]["pair_needs_review"] for key in flagged))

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
