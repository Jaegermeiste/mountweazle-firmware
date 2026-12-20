# SPDX-License-Identifier: MIT
"""Offline guide drift regressions using an isolated Git index."""
from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import check_user_guide as guide


class GuideReviewTests(unittest.TestCase):
    workflow = ".github/workflows/release.yml"
    checkout = "actions/checkout@" + "a" * 40 + " # v6"
    upload = "actions/upload-artifact@" + "b" * 40 + " # v6.0.0"

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        environment = patch.dict(os.environ)
        environment.start()
        self.addCleanup(environment.stop)
        for key in ("GIT_INDEX_FILE", "GIT_DIR", "GIT_WORK_TREE"):
            os.environ.pop(key, None)
        paths = patch.multiple(guide, ROOT=self.root, RECORD=self.root / "wiki-review.json")
        paths.start()
        self.addCleanup(paths.stop)
        self.git("init", "-q")
        self.original = (
            "jobs:\n  build:\n    steps:\n"
            f"    - uses: {self.checkout}\n"
            "      with:\n        persist-credentials: false\n"
            "    - name: Upload\n"
            f"      uses: {self.upload}\n"
            "      with:\n        path: out/*.zip\n"
            "    - run: |\n        make dist\n"
        )
        self.baseline = self.stage(self.workflow, self.original)

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, check=True)

    def stage(self, path, text):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")
        self.git("add", "--", path)
        return guide.fingerprint()

    def test_pinned_action_updates_alone_and_together(self):
        upgraded = self.original
        for dependency in (self.checkout, self.upload):
            new = dependency.split("@")[0] + "@" + "c" * 40 + " # v7.0.1"
            self.assertEqual(self.stage(self.workflow, self.original.replace(dependency, new)),
                             self.baseline)
            upgraded = upgraded.replace(dependency, new)
        self.assertEqual(self.stage(self.workflow, upgraded), self.baseline)
        (self.root / self.workflow).write_text("unstaged")
        self.assertEqual(guide.fingerprint(), self.baseline)
        self.assertNotEqual(self.stage("src/usb/core.c", "changed"), self.baseline)

    def test_behavior_and_action_identity_still_count(self):
        for old, new in (("checkout", "other"), (self.checkout, "actions/checkout@main"),
                         ("false", "true"), ("*.zip", "*.bin"), ("make dist", "make test")):
            with self.subTest(new=new):
                self.assertNotEqual(self.stage(self.workflow, self.original.replace(old, new)),
                                    self.baseline)
        script = self.original + f"        uses: {self.checkout}\n"
        self.assertNotEqual(guide.workflow_input(script.encode()),
                            guide.workflow_input(script.replace("a" * 40, "b" * 40).encode()))

    def test_online_review_still_checks_wiki_and_media(self):
        media = {"images/drive.svg": "mountweazle/wiki/media/drive.svg"}
        reviewed = self.stage(media["images/drive.svg"], "original")
        guide.RECORD.write_text(json.dumps({"reviewed": dict(reviewed, wiki="reviewed"),
                                            "media": media}))
        blob = subprocess.check_output(["git", "rev-parse", ":" + media["images/drive.svg"]],
                                       cwd=self.root, text=True).strip()
        for revision, image, result in (("reviewed", blob, 0), ("new", blob, 1),
                                        ("reviewed", "different", 1)):
            snapshot = (revision, {"images/drive.svg": image})
            with patch.object(guide, "wiki_snapshot", return_value=snapshot), \
                    patch("sys.argv", ["check_user_guide.py", "--online"]), \
                    redirect_stdout(io.StringIO()):
                self.assertEqual(guide.main(), result)

    def test_hashed_ci_requirements(self):
        path = ".github/ci/requirements-firmware.txt"
        original = "intelhex==2.3.0 --hash=sha256:" + "a" * 64
        updated = "intelhex==2.4.0 --hash=sha256:" + "b" * 64
        baseline = self.stage(path, original)
        self.assertEqual(self.stage(path, updated), baseline)
        for changed in (updated.replace("intelhex", "other"), "intelhex==2.4.0",
                        updated + "\n" + original):
            self.assertNotEqual(self.stage(path, changed), baseline)

    def test_internal_scope_and_delivery_boundaries(self):
        for path in (".github/dependabot.yml", "mountweazle/quality/host.sh",
                     "mountweazle/crates/core/tests/example.rs",
                     "mountweazle/tools/updater/test_mw_update.py"):
            self.assertEqual(self.stage(path, "internal"), self.baseline)
        for path in ("mountweazle/crates/core/src/lib.rs", "mountweazle/tools/updater/mw_update.py",
                     "mountweazle/wiki/media/drive.svg", "Makefile", "docs/behavior.md",
                     "scripts/install.py", "config/defaults.ini", ".github/workflows/new.yml"):
            with self.subTest(path=path):
                self.assertNotEqual(self.stage(path, "changed"), self.baseline)
                self.git("rm", "-q", "-f", "--", path)


if __name__ == "__main__":
    unittest.main()
