# SPDX-License-Identifier: MIT
"""Compare private Windows observations by logical role across two enumerations."""
import argparse
from datetime import datetime
import json
from pathlib import Path
import sys

from compare_identity import BINDING_FIELDS, compare, load

ROLES = ("drive_a", "drive_b", "diagnostics")


def binding(node):
    return tuple((node[key] or "").strip().casefold() for key in BINDING_FIELDS)


def identifiers(node):
    # Retain ranking and field boundaries. Never emit captured identifiers.
    return tuple(tuple(value.casefold() for value in node[field] if value)
                 for field in ("Hardware", "Compatible"))


def review(before, after, role):
    report = compare(before, after)
    expected = ["GenDisk"] if role == "diagnostics" else ["GenSFloppy"]
    observations = (report["reference"], report["candidate"])
    report["expected_leaf_tokens_only"] = all(
        item["leaf_tokens"] == expected for item in observations)
    chains = [[binding(node) for node in sample["Observation"]["Nodes"]]
              for sample in (before, after)]
    first, second = (sample["Observation"]["Nodes"] for sample in (before, after))
    report["same_identifier_chain"] = (
        [identifiers(node) for node in first] == [identifiers(node) for node in second])
    report["leaf_hardware_present"] = all(
        any(value and value.strip() for value in nodes[0]["Hardware"])
        for nodes in (first, second))
    report["same_binding_chain"] = chains[0] == chains[1]
    report["leaf_attributes_present"] = all(all(chain[0]) for chain in chains)
    report["needs_review"] = not (
        report["same_windows_build"] and report["expected_leaf_tokens_only"]
        and report["same_identifier_chain"] and report["leaf_hardware_present"]
        and report["same_binding_chain"] and report["leaf_attributes_present"]
        and all(item["all_nodes_ok"] for item in observations))
    return report


def review_pairs(pairs):
    # The operator maps each role from the bus trace. Schema 1 deliberately
    # omits instance paths, so this cannot establish unique physical ancestry.
    seen = []
    builds = set()
    times = ([], [])
    result = {}
    for role, paths in pairs.items():
        samples = []
        for phase, path in enumerate(paths):
            if any(path.samefile(previous) for previous in seen):
                raise ValueError("reused file")
            seen.append(path)
            sample = load(path)
            builds.add(sample["WindowsBuild"])
            times[phase].append(datetime.fromisoformat(
                sample["ObservedUtc"].replace("Z", "+00:00")))
            samples.append(sample)
        result[role] = review(*samples, role)
    if len(builds) != 1 or max(times[0]) >= min(times[1]):
        raise ValueError("inconsistent sessions")
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    for role in ROLES:
        parser.add_argument("--" + role.replace("_", "-"), nargs=2, type=Path,
                            metavar=("BEFORE", "AFTER"), action="append")
    args = vars(parser.parse_args(argv))
    roles = {role: values for role, values in args.items() if values}
    if not roles or any(len(values) != 1 for values in roles.values()):
        parser.error("Supply each observed role once with two reports")
    try:
        result = review_pairs({role: values[0] for role, values in roles.items()})
    except (OSError, ValueError, TypeError, AttributeError, RecursionError):
        print("Check distinct schema-1 files, common build and session order privately.",
              file=sys.stderr)
        return 2
    print(json.dumps(result, sort_keys=True))
    return int(any(item["needs_review"] for item in result.values()))


if __name__ == "__main__":
    sys.exit(main())
