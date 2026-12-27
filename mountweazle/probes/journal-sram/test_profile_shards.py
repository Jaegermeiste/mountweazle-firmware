# SPDX-License-Identifier: MIT
"""Check the CI handoff without running the emulator."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from profile_report import CASES, capture, read
from profile_shards import BUILDS, combine, seal


class Shards(unittest.TestCase):
    revision = "a" * 40

    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.output = self.root / "joined"
        self.prod = self.root / "m1-arm-prod"
        for build in BUILDS:
            folder = self.root / f"m1-arm-{build}"
            stacks = folder / "m1-stacks"
            irq = folder / "m1-irq" / "interrupts"
            stacks.mkdir(parents=True)
            irq.mkdir(parents=True)
            (folder / "m1-thumb.log").write_bytes(build.encode() + b"\n")
            for mode, protocol in CASES:
                if mode != build:
                    continue
                name = f"{build}-{protocol}.json"
                row = dict(build=build, protocol=protocol, thread_bytes=4096, irq_bytes=1024,
                           irq_peak=None, emulated_handler_bytes=8, entries={"poll": {"bytes": 84}},
                           max_thumb_instructions={"poll": 120})
                model = dict(build=build, protocol=protocol, thread_limit=4096, irq_limit=1024,
                             target_irq_peak=None, thread_peak=84, handler_calls=0, models=[], body_bytes=None)
                (stacks / name).write_text(json.dumps(row))
                (irq / name).write_text(json.dumps(model))
            seal(folder, build, self.revision, "inputs", "tools")

    def test_full_report_only(self):
        with self.assertRaises(ValueError):
            capture(self.prod / "m1-stacks", self.revision, "inputs", "tools")
        combine(self.root, self.output, self.revision)
        report = read(self.output / "profile-report.json")
        self.assertEqual(len(report["profiles"]), 18)
        self.assertEqual((self.output / "m1-thumb.log").read_bytes(), b"prod\ndebug\n")

    def test_wrong_provenance(self):
        path = self.prod / "identity.json"
        original = read(path)
        for key in original:
            with self.subTest(key=key), self.assertRaises(ValueError):
                path.write_text(json.dumps({**original, key: "other"}))
                combine(self.root, self.output, self.revision)

    def test_wrong_build_and_incomplete_reports(self):
        with self.assertRaises(ValueError):
            seal(self.prod, "debug", self.revision, "inputs", "tools")
        for path in (self.prod / "m1-stacks", self.prod / "m1-irq" / "interrupts"):
            case = path / "prod-scsi.json"
            original = case.read_bytes()
            case.unlink()
            with self.assertRaises(ValueError):
                combine(self.root, self.output, self.revision)
            case.write_bytes(original)
            extra = path / "debug-scsi.json"
            extra.write_bytes(original)
            with self.assertRaises(ValueError):
                combine(self.root, self.output, self.revision)
            extra.unlink()

    def test_mismatched_peak(self):
        path = self.prod / "m1-irq" / "interrupts" / "prod-scsi.json"
        path.write_text(json.dumps({**read(path), "thread_peak": 88}))
        with self.assertRaisesRegex(ValueError, "thread peak"):
            combine(self.root, self.output, self.revision)


if __name__ == "__main__":
    unittest.main()
