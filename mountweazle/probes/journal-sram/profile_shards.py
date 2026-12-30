# SPDX-License-Identifier: MIT
"""Join independent ARM jobs only after checking each build and its provenance."""
import argparse
import json
from pathlib import Path
import shutil

from profile_evidence import check_models, check_stacks, require
from profile_report import PROTOCOLS, capture, read, validate_profiles

BUILDS = ("prod", "debug")


def check_build(folder, build):
    stacks = folder / "m1-stacks"
    irq = folder / "m1-irq"
    profiles = {p.stem: read(p) for p in stacks.glob("*.json")}
    metrics = validate_profiles(profiles, {(build, p) for p in PROTOCOLS})
    require(set(metrics) == {p.stem for p in (irq / "interrupts").glob("*.json")},
            "unexpected interrupt matrix")
    check_models(metrics, irq)
    require((folder / "m1-thumb.log").stat().st_size, "empty replay log")
    return sorted(metrics)


def seal(folder, build, revision, workload, toolchain):
    check_build(folder, build)
    identity = dict(build=build, revision=revision, workload=workload, toolchain=toolchain)
    (folder / "identity.json").write_text(json.dumps(identity), encoding="utf-8")


def combine(root, output, revision):
    sources = []
    baseline = None
    for build in BUILDS:
        folder = root / f"m1-arm-{build}"
        identity = read(folder / "identity.json")
        require(identity.pop("build") == build and identity["revision"] == revision,
                "wrong build or revision")
        if baseline is None:
            baseline = identity
        require(identity == baseline, "different replay inputs or tools")
        sources.append((folder, check_build(folder, build)))

    # Only copy the expected case files. Never overlay downloaded directories.
    stacks = output / "m1-stacks"
    irq = output / "m1-irq"
    stacks.mkdir(parents=True)
    (irq / "interrupts").mkdir(parents=True)
    with (output / "m1-thumb.log").open("xb") as log:
        for folder, cases in sources:
            with (folder / "m1-thumb.log").open("rb") as part:
                shutil.copyfileobj(part, log)
            for case in cases:
                for dest in (stacks, irq / "interrupts"):
                    shutil.copyfile(folder / dest.relative_to(output) / f"{case}.json", dest / f"{case}.json")

    report = capture(stacks, **baseline)
    check_stacks(report, irq)
    (output / "profile-report.json").write_text(
        json.dumps(report, sort_keys=True, indent=2, allow_nan=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--revision", required=True)
    commands = parser.add_subparsers(dest="command", required=True)
    single = commands.add_parser("seal")
    single.add_argument("folder", type=Path)
    single.add_argument("--build", choices=BUILDS, required=True)
    single.add_argument("--workload", required=True)
    single.add_argument("--toolchain", required=True)
    join = commands.add_parser("combine")
    join.add_argument("root", type=Path)
    join.add_argument("output", type=Path)
    args = parser.parse_args()
    if args.command == "seal":
        seal(args.folder, args.build, args.revision, args.workload, args.toolchain)
    else:
        combine(args.root, args.output, args.revision)
