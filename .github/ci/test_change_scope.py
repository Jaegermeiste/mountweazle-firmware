# SPDX-License-Identifier: MIT
"""Exercise real Git ranges and simulated GitHub status snapshots offline."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import change_scope as scope
import check_docs_push as checks


class Changes(unittest.TestCase):
    def setUp(self):
        # Keep the scratch repository separate even under a Git hook or alternate index.
        clean = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        clean.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
        environment = patch.dict(os.environ, clean, clear=True)
        environment.start()
        self.addCleanup(environment.stop)
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(temp.name)
        scope.git("init", "-q", "-b", "main")
        scope.git("config", "user.name", "Test")
        scope.git("config", "user.email", "test@example.invalid")
        self.base = self.commit("README.md", "src/main.c")

    def commit(self, *paths):
        for name in paths:
            path = Path(name)
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("a", encoding="utf-8") as output:
                output.write("changed\n")
        scope.git("add", "-A")
        scope.git("commit", "-qm", "fixture", "--allow-empty")
        return scope.git("rev-parse", "HEAD").decode().strip()

    def push(self, tip, **overrides):
        env = dict(GITHUB_EVENT_NAME="push", GITHUB_REF="refs/heads/main",
                   BEFORE=self.base, GITHUB_SHA=tip, FORCED="false")
        return scope.classify({**env, **overrides})

    def test_guide_and_review(self):
        self.commit("docs/mountweazle/STATUS.md", "mountweazle/wiki/media/help.svg")
        tip = self.commit("README.md", "docs/mountweazle/engineering/wiki-review.json")
        self.assertTrue(self.push(tip))
        self.assertFalse(self.push(self.base))

    def test_rejected_range_never_polls(self):
        tip = self.commit("src/main.c")
        with patch.object(checks, "snapshot") as snapshot:
            with self.assertRaisesRegex(ValueError, "full verification"):
                checks.verify("master", self.base, tip)
            snapshot.assert_not_called()

    def test_code_before_readme(self):
        self.commit("src/main.c")
        self.assertFalse(self.push(self.commit("README.md")))

    def test_renames_deletions_modes_and_symlinks(self):
        Path("docs/mountweazle").mkdir(parents=True)
        Path("src/main.c").rename("docs/mountweazle/main.md")
        self.assertFalse(self.push(self.commit()))
        Path("docs/mountweazle/main.md").rename("src/main.c")
        self.base = self.commit()
        Path("src/main.c").unlink()
        self.assertFalse(self.push(self.commit("README.md")))
        self.base = scope.git("rev-parse", "HEAD").decode().strip()
        Path("README.md").chmod(0o755)
        self.assertFalse(self.push(self.commit()))
        Path("README.md").unlink()
        Path("README.md").symlink_to("missing")
        self.assertFalse(self.push(self.commit()))

    def test_large_push_and_unusual_names(self):
        self.assertTrue(self.push(self.commit(*(f"docs/mountweazle/{i}.md" for i in range(305)))))
        self.assertFalse(self.push(self.commit("z\nREADME.md")))

    def test_unknown_or_executable_inputs(self):
        for name in (".github/workflows/ci.yml", "Cargo.lock", "docs/mountweazle/fixture.json",
                     "docs/mountweazle/engineering/check_user_guide.py", "src/test.md", "Makefile"):
            with self.subTest(name=name):
                tip = self.commit(name)
                self.assertFalse(self.push(tip))
                self.base = tip

    def test_profiler_preserves_parent_reports(self):
        tip = self.commit("README.md")
        ref = "refs/heads/profiler-dev"
        self.assertFalse(self.push(tip, LINKAGE="true", GITHUB_REF=ref))
        self.assertTrue(self.push(tip, LINKAGE="false", GITHUB_REF=ref))

    def test_no_shortcut(self):
        self.assertFalse(self.push(self.commit()))
        tip = self.commit("README.md")
        for before in ("", "0" * 40, "a" * 40, "--help", tip):
            self.assertFalse(self.push(tip, BEFORE=before))
        for event in ("schedule", "workflow_dispatch", "unknown"):
            self.assertFalse(self.push(tip, GITHUB_EVENT_NAME=event))
        self.assertFalse(self.push(tip, GITHUB_REF="refs/tags/v1"))
        self.assertFalse(self.push(tip, FORCED="true"))

    def test_pr_compares_the_merge_to_its_base(self):
        scope.git("switch", "-qc", "topic")
        head = self.commit("README.md")
        scope.git("switch", "-q", "main")
        base = self.commit("src/main.c")
        self.assertFalse(scope.docs_only(head, base))
        scope.git("merge", "--no-ff", "-qm", "test", "topic")
        tip = scope.git("rev-parse", "HEAD").decode().strip()
        env = dict(GITHUB_EVENT_NAME="pull_request", GITHUB_SHA=tip, PR_BASE=base, PR_HEAD=head)
        self.assertTrue(scope.classify(env))
        self.assertFalse(scope.classify({**env, "PR_BASE": self.base}))
        self.assertFalse(scope.classify({**env, "PR_HEAD": base}))
        self.assertFalse(scope.docs_only(head, tip))


class DocsPush(unittest.TestCase):
    @patch("builtins.print")
    @patch.object(checks, "docs_only", return_value=True)
    @patch.object(checks.time, "sleep")
    @patch.object(checks, "snapshot")
    def test_never_wait_for_codeql(self, snapshot, sleep, docs, output):
        green = dict.fromkeys(checks.WORKFLOWS, "success")
        for extra in ({}, {"CodeQL": "pending"}, {"CodeQL": "success"}):
            snapshot.return_value = {**green, **extra}
            self.assertEqual(checks.verify("master", "base", "tip"), 0)
            self.assertIn(extra.get("CodeQL", "unreported"), output.call_args.args[0])
        for failure in ("CodeQL", "CI", "User guide review"):
            snapshot.return_value = {**green, failure: "failure"}
            self.assertEqual(checks.verify("master", "base", "tip"), 1)
        sleep.assert_not_called()
        snapshot.side_effect = [{}, {**green, "CI": "pending"}, {**green, "CodeQL": "pending"}]
        self.assertEqual(checks.verify("master", "base", "tip"), 0)
        self.assertEqual(sleep.call_count, 2)

    @patch.object(subprocess, "check_output")
    def test_exact_revision_and_event(self, output):
        row = dict(name="Push on master", headSha="tip", headBranch="master", event="dynamic",
                   status="in_progress", conclusion="", databaseId=1)
        output.return_value = json.dumps([row, {**row, "event": "pull_request", "name": "CI"}])
        self.assertEqual(checks.snapshot("master", "tip"), {"CodeQL": "pending"})
        with self.assertRaises(ValueError):
            checks.snapshot("master", "other")


if __name__ == "__main__":
    unittest.main()
