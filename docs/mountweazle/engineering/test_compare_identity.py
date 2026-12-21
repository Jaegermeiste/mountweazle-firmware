# SPDX-License-Identifier: MIT
import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest

import compare_identity as identity


def capture(kind):
    node = dict(Class="PRIVATE", Service="PRIVATE", Driver="PRIVATE", Status="OK",
                Hardware=["USBSTOR\\PRIVATE"], Compatible=[kind])
    root = dict(node, Hardware=[r"USB\VID_0000&PID_0000"], Compatible=["USB-PRIVATE"])
    return dict(WindowsBuild="10.0.26100.0", ObservedUtc="2026-12-20T01:02:03.1234567Z",
                Observation=dict(Schema=1, GenSFloppy=kind=="USBSTOR\\GenSFloppy",
                                 GenDisk=kind=="GenDisk", Nodes=[node, root]))


class IdentityComparison(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.reference = Path(folder.name)/"PRIVATE.json"
        self.other = self.reference.with_name("second.json")
        self.reference.write_text(json.dumps(capture("USBSTOR\\GenSFloppy")), encoding="utf-16")

    def run_pair(self, expected, other=None):
        output = io.StringIO()
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            self.assertEqual(identity.main([str(self.reference), str(other or self.other)]), expected)
        self.assertNotIn("PRIVATE", output.getvalue())
        return output.getvalue()

    def test_comparison_without_identity_disclosure(self):
        data = capture("GenDisk")
        data["WindowsBuild"] = "10.0.22000"
        leaf = data["Observation"]["Nodes"][0]
        leaf.update(Driver=None, Status="Error", Service="different")
        self.other.write_text(json.dumps(data), encoding="utf-8-sig")
        report = json.loads(self.run_pair(0))
        self.assertEqual(report["reference"]["leaf_tokens"], ["GenSFloppy"])
        self.assertEqual(report["candidate"]["leaf_tokens"], ["GenDisk"])
        self.assertFalse(report["same_windows_build"])
        self.assertFalse(report["same_leaf_service"])
        self.assertTrue(report["same_leaf_class"])
        self.assertIsNone(report["same_leaf_driver"])
        self.assertFalse(report["candidate"]["all_nodes_ok"])

    def test_missing_unknown_and_ambiguous(self):
        for ids, expected in [([], []), ([None, "Other"], []),
                              (["GENdisk", "USBSTOR\\GenSFloppy"], list(identity.KINDS))]:
            data = capture("Other")
            data["Observation"]["Nodes"][0]["Compatible"] = ids
            for kind in identity.KINDS:
                data["Observation"][kind] = kind in expected
            self.other.write_text(json.dumps(data))
            self.assertEqual(json.loads(self.run_pair(0))["candidate"]["leaf_tokens"], expected)

    def test_reject_unusable_or_inconsistent_observations(self):
        self.run_pair(2)
        self.run_pair(2, self.reference)
        for change in ({"Schema": True}, {"GenDisk": False}, {"GenDisk": 1},
                       {"Nodes": []}, {"Nodes": [{}]*9}, {"Private": "PRIVATE"}):
            data = capture("GenDisk")
            data["Observation"].update(change)
            self.other.write_text(json.dumps(data))
            self.run_pair(2)
        for bad in ('{"PRIVATE":1,"PRIVATE":2}', "x"*(identity.MAX_CAPTURE_BYTES+1), "[]"):
            self.other.write_text(bad)
            self.run_pair(2)


if __name__ == "__main__":
    unittest.main()
