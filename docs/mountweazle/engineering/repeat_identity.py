# SPDX-License-Identifier: MIT
"""Compare private Windows observations by logical role across enumerations."""
import argparse
import json
from pathlib import Path
import sys

from compare_identity import BINDING_FIELDS, compare, load, utc_key

ROLES = ("drive_a", "drive_b", "diagnostics")
EVENTS = ("reconnect", "reset", "restart", "resume")
PHASES = ("before", "after")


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


def read_pairs(pairs):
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
            times[phase].append(utc_key(sample["ObservedUtc"]))
            samples.append(sample)
        result[role] = samples
    if len(builds) != 1 or max(times[0]) >= min(times[1]):
        raise ValueError("inconsistent sessions")
    return result, min(times[0]), max(times[1])


def controller_consistent(samples):
    # The collector stops at the specified physical USB parent. Intermediate
    # function nodes can legitimately differ. Equality cannot prove ancestry.
    signatures = set()
    for sample in samples:
        root = sample["Observation"]["Nodes"][-1]
        attributes = binding(root)
        hardware, compatible = identifiers(root)
        if not all(attributes) or not any(value.strip() for value in hardware):
            return False
        signatures.add((attributes, hardware, compatible))
    return len(signatures) == 1


def review_roles(samples):
    # No trusted role to break a tie. Flag the entire affected phase.
    groups = zip(*samples.values(), strict=True)
    controller_review = [
        phase for phase, group in zip(PHASES, groups, strict=True)
        if not controller_consistent(group)
    ]
    reports = {}
    for role, pair in samples.items():
        report = review(*pair, role)
        # Identical descriptors are legitimate. A matching time too could
        # indicate a copy instead of an independent observation.
        coincident = any(
            utc_key(sample["ObservedUtc"]) == utc_key(peer["ObservedUtc"])
            and sample["Observation"] == peer["Observation"]
            for other, other_pair in samples.items() if role != other
            for sample, peer in zip(pair, other_pair, strict=True))
        report["coincident_observation"] = coincident
        report["controller_review_phases"] = controller_review
        report["needs_review"] |= coincident or bool(controller_review)
        reports[role] = report
    return reports


def review_pairs(pairs):
    samples, _, _ = read_pairs(pairs)
    return review_roles(samples)


def review_series(directory, roles):
    """One fixed layout and descriptor variant, with independent event pairs."""
    if not roles or len(set(roles)) != len(roles) or not set(roles) <= set(ROLES):
        raise ValueError("invalid roles")
    reference = {}
    windows = []
    result = {}
    for event in EVENTS:
        paths = {role: [directory / event / f"{role}-{phase}.json" for phase in PHASES]
                 for role in roles}
        samples, start, end = read_pairs(paths)
        # Reusing any capture across events, even a renamed copy, overlaps
        # these closed intervals. The order of the experiments is free.
        if any(start <= finish and begin <= end for begin, finish in windows):
            raise ValueError("overlapping experiments")
        windows.append((start, end))
        for role, pair in review_roles(samples).items():
            before = samples[role][0]
            anchor = reference.setdefault(role, before)
            if anchor["WindowsBuild"] != before["WindowsBuild"]:
                raise ValueError("inconsistent build")
            baseline = review(anchor, before, role)
            result[f"{event}/{role}"] = {
                "coincident_observation": pair["coincident_observation"],
                "controller_review_phases": pair["controller_review_phases"],
                "pair_needs_review": pair["needs_review"],
                "same_binding_as_reconnect": baseline["same_binding_chain"],
                "same_ids_as_reconnect": baseline["same_identifier_chain"],
                "needs_review": pair["needs_review"] or baseline["needs_review"],
            }
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--series", type=Path, action="append",
                        help="private folder of four independent event pairs")
    parser.add_argument("--roles", nargs="+", choices=ROLES, action="append",
                        help="expected roles for --series")
    for role in ROLES:
        parser.add_argument("--" + role.replace("_", "-"), nargs=2, type=Path,
                            metavar=("BEFORE", "AFTER"), action="append")
    args = vars(parser.parse_args(argv))
    directories = args.pop("series") or []
    expected = args.pop("roles") or []
    roles = {role: values for role, values in args.items() if values}
    if directories or expected:
        if len(directories) != 1 or len(expected) != 1 or roles:
            parser.error("Supply --series and --roles once each without individual pairs")
    elif not roles or any(len(values) != 1 for values in roles.values()):
        parser.error("Supply each observed role once with two reports")
    try:
        if directories:
            result = review_series(directories[0], expected[0])
        else:
            result = review_pairs({role: values[0] for role, values in roles.items()})
    except (OSError, ValueError, TypeError, AttributeError, RecursionError):
        print("Check expected roles, distinct schema-1 files, common build and session times privately.",
              file=sys.stderr)
        return 2
    print(json.dumps(result, sort_keys=True))
    return int(any(item["needs_review"] for item in result.values()))


if __name__ == "__main__":
    sys.exit(main())
