"""Offline recovery regression. Run with python3 from the MountWeazle checkout."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


HELPER = Path(__file__).with_name("checkpoint.py").resolve()


class RecoveryTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "checkout"
        self.note = Path(tmp.name) / "draft.json"
        subprocess.run(["git", "clone", "-q", "--no-hardlinks", ".", self.root], check=True)
        self.state = self.root / "docs/mountweazle/.session"

    def command(self, *args, success=True):
        result = subprocess.run(args, cwd=self.root, capture_output=True, text=True,
                                env=dict(os.environ, MW_TEST_PRIVATE="private-environment-canary"))
        self.assertEqual(result.returncode == 0, success, result.stderr)
        return result.stdout

    def helper(self, *args, success=True):
        return self.command(sys.executable, str(HELPER), *args, success=success)

    def test_legacy_upgrade(self):
        original = self.root.parent / "original.py"
        original.write_text(self.command("git", "show",
                            "39918a9:docs/mountweazle/engineering/checkpoint.py"))
        note = json.loads(self.command(sys.executable, str(original), "draft"))
        note.update(issue="local fixture", milestone="M0", objective="Migrate",
                    next_action="Review persisted evidence")
        self.note.write_text(json.dumps(note))
        self.command(sys.executable, str(original), "save", str(self.note), "--after", "0")
        self.assertNotIn("schema_version", json.loads(self.helper("show", "--json")))
        self.helper("save", str(self.note), "--after", "1")
        self.assertEqual(json.loads(self.helper("show", "--json"))["schema_version"], 2)
        self.command("git", "switch", "-qc", "fixture-recovery")
        self.helper("check", success=False)

    def test_recover(self):
        self.helper("show", success=False)
        draft = json.loads(self.helper("draft", "--new-session"))
        draft.update(milestone="M0", issue="fixture issue", objective="Verify recovery",
                     next_action="Reconcile the recorded object before retry",
                     operations=["Check existing fork issue by stable key"])
        self.note.write_text(json.dumps(draft))
        tracked = self.root / "AGENTS.md"
        tracked.write_text("staged edit")
        self.command("git", "add", "AGENTS.md")
        tracked.write_text("second edit")
        extra = self.root / "untracked"
        extra.write_text("preserve")
        status = self.command("git", "status", "--porcelain")
        self.helper("save", str(self.note), "--after", "0")
        first = self.helper("show", "--json")
        self.helper("check")
        self.assertEqual(self.command("git", "status", "--porcelain"), status)
        # Kill the writer after both files have been flushed, before publication.
        interrupt = ("import os,runpy,sys; from pathlib import Path; "
                     "Path.rename=lambda *args: os._exit(86); sys.argv=sys.argv[1:]; "
                     "runpy.run_path(sys.argv[0],run_name='__main__')")
        killed = subprocess.run([sys.executable, "-c", interrupt, str(HELPER), "save",
                                 str(self.note), "--after", "1"], cwd=self.root)
        self.assertEqual(killed.returncode, 86)
        self.assertEqual(self.helper("show", "--json"), first)
        self.helper("save", str(self.note), "--after", "1")
        self.helper("save", str(self.note), "--after", "1", success=False)
        newer = self.state / "0000000002"
        record = json.loads((newer / "CHECKPOINT.json").read_text())
        self.assertEqual(record["session_id"], draft["session_id"])
        self.assertNotEqual(json.loads(self.helper("draft", "--new-session"))["session_id"],
                            record["session_id"])
        record["schema_version"] = 999
        (newer / "CHECKPOINT.json").write_text(json.dumps(record))
        self.assertEqual(self.helper("show", "--json"), first)
        record["schema_version"] = 2
        (newer / "CHECKPOINT.json").write_text(json.dumps(record))
        (newer / "SESSION_STATE.md").write_text("incomplete")
        self.assertEqual(self.helper("show", "--json"), first)
        (self.root / "outside-edit").touch()
        self.helper("check", success=False)
        draft["decisions"] = ["password=synthetic-canary"]
        self.note.write_text(json.dumps(draft))
        self.helper("save", str(self.note), "--after", "1", success=False)
        for f in self.state.rglob("*"):
            if f.is_file():
                self.assertNotIn("canary", f.read_text())
        self.assertEqual(tracked.read_text(), "second edit")
        self.assertEqual(self.command("git", "show", ":AGENTS.md"), "staged edit")
        self.assertEqual(extra.read_text(), "preserve")


if __name__ == "__main__":
    unittest.main()
