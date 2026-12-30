# SPDX-License-Identifier: MIT
"""Compare completed ARM replays without adding emulator hooks or device code."""
import argparse
import json
from pathlib import Path
import re

SCHEMA = 1
PROTOCOLS = ("cdc-only", "scsi", "ufi", "scsi-ram", "diagnostic-ram",
             "store-scsi", "store-ufi", "store-cdc-only", "store-full")
CASES = {(build, protocol) for build in ("prod", "debug") for protocol in PROTOCOLS}


def unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON field {key}")
        result[key] = value
    return result


def read(path):
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)


def metrics(profile):
    """Separate observed stack use from the modeled handler body and capacities."""
    result = {"thread.capacity": profile["thread_bytes"], "irq.capacity": profile["irq_bytes"],
              "irq.peak": profile["irq_peak"], "handler.bytes": profile["emulated_handler_bytes"]}
    for name, entry in profile["entries"].items():
        result[f"stack.{name}"] = entry["bytes"]
    for name, count in profile["max_thumb_instructions"].items():
        result[f"instructions.{name}"] = count
    if not profile["entries"] or not profile["max_thumb_instructions"]:
        raise ValueError("empty profile")
    for name, value in result.items():
        if name == "irq.peak" and value is None:
            continue
        if type(value) is not int or value < 0:
            raise ValueError(f"invalid count for {name}")
    return result


def validate(report):
    if report["schema"] != SCHEMA:
        raise ValueError("unsupported report schema")
    for key in ("toolchain", "workload"):
        if not isinstance(report[key], str) or not report[key].strip():
            raise ValueError(f"missing {key} identity")
    if not re.fullmatch("[0-9a-f]{40}", report["revision"]):
        raise ValueError("expected a full source commit ID")
    return validate_profiles(report["profiles"], CASES)


def validate_profiles(profiles, cases):
    if set(profiles) != {f"{b}-{p}" for b, p in cases}:
        raise ValueError("incomplete or unexpected replay matrix")
    rows = {}
    for case, profile in profiles.items():
        build, protocol = case.split("-", 1)
        if (profile["build"], profile["protocol"]) != (build, protocol):
            raise ValueError(f"misidentified profile {case}")
        rows[case] = metrics(profile)
    return rows


def capture(folder, revision, workload, toolchain):
    profiles = {path.stem: read(path) for path in folder.glob("*.json")}
    report = dict(schema=SCHEMA, revision=revision, workload=workload,
                  toolchain=toolchain, profiles=profiles)
    validate(report)
    return report


def compare(before, after):
    left, right = validate(before), validate(after)
    for key in ("workload", "toolchain"):
        if before[key] != after[key]:
            raise ValueError(f"incompatible {key} identities")
    changes = []
    unknown = []
    for case in sorted(left):
        if left[case].keys() != right[case].keys():
            raise ValueError(f"metric set changed in {case}")
        for key in sorted(left[case]):
            old, new = left[case][key], right[case][key]
            if old is None or new is None:
                unknown.append(dict(case=case, metric=key, before=old, after=new))
            elif old != new:
                changes.append(dict(case=case, metric=key, before=old, after=new, delta=new-old))
    return dict(before=before["revision"], after=after["revision"], workload=before["workload"],
                toolchain=before["toolchain"], cases=len(left), changes=changes, unknown=unknown)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True, dest="command")
    save = commands.add_parser("capture", help="write one complete snapshot to stdout")
    save.add_argument("folder", type=Path)
    save.add_argument("--revision", required=True, help="commit that produced the artifacts")
    save.add_argument("--workload", required=True, help="version of the replay inputs and measurement rules")
    save.add_argument("--toolchain", required=True, help="compiler, emulator and build configuration identity")
    diff = commands.add_parser("compare", help="write informational deltas to stdout")
    diff.add_argument("before", type=Path)
    diff.add_argument("after", type=Path)
    args = parser.parse_args()
    try:
        if args.command == "capture":
            result = capture(args.folder, args.revision, args.workload, args.toolchain)
        else:
            result = compare(read(args.before), read(args.after))
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        parser.error(str(error))
    print(json.dumps(result, sort_keys=True, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
