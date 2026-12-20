# SPDX-License-Identifier: MIT
"""Compare private inspect_identity.ps1 observations without querying devices."""
import argparse
from datetime import datetime, timedelta
import json
from pathlib import Path
import re
import sys

MAX_CAPTURE_BYTES = 64 * 1024
MAX_NODES = 8  # Read-IdentityChain bound
KINDS = ("GenSFloppy", "GenDisk")
BINDING_FIELDS = ("Class", "Service", "Driver")


def unique_fields(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate field")
        result[key] = value
    return result


def load(path):
    if not path.is_file():
        raise ValueError("expected a capture file")
    with path.open("rb") as stream:
        raw = stream.read(MAX_CAPTURE_BYTES + 1)
    if len(raw) > MAX_CAPTURE_BYTES:
        raise ValueError("capture too large")
    # json.loads recognizes UTF-8 and PowerShell 5.1 UTF-16 output.
    data = json.loads(raw, object_pairs_hook=unique_fields)
    if not isinstance(data, dict) or set(data) != {"WindowsBuild", "ObservedUtc", "Observation"}:
        raise ValueError("wrong capture format")
    if not re.fullmatch(r"[0-9]+(?:[.][0-9]+){2,3}", data["WindowsBuild"]):
        raise ValueError("missing build")
    if datetime.fromisoformat(data["ObservedUtc"].replace("Z", "+00:00")).utcoffset() != timedelta(0):
        raise ValueError("missing UTC timestamp")
    capture = data["Observation"]
    if (not isinstance(capture, dict) or set(capture) != {"Schema", "Nodes", *KINDS}
            or type(capture["Schema"]) is not int or capture["Schema"] != 1):
        raise ValueError("unsupported observation")
    nodes = capture["Nodes"]
    if not isinstance(nodes, list) or not 2 <= len(nodes) <= MAX_NODES:
        raise ValueError("invalid chain")
    for node in nodes:
        if not isinstance(node, dict) or set(node) != {"Hardware", "Compatible", "Status", *BINDING_FIELDS}:
            raise ValueError("unexpected node fields")
        for key in ("Hardware", "Compatible"):
            if not isinstance(node[key], list) or not all(
                    value is None or isinstance(value, str) for value in node[key]):
                raise ValueError("expected identifier list")
        for key in (*BINDING_FIELDS, "Status"):
            if node[key] is not None and not isinstance(node[key], str):
                raise ValueError("invalid binding")
    leaf = nodes[0]
    tokens = {value.split("\\")[-1].casefold() for value in leaf["Hardware"] + leaf["Compatible"] if value}
    for kind in KINDS:
        if capture[kind] is not (kind.casefold() in tokens):
            raise ValueError("inconsistent classification")
    return data


def compare(reference, candidate):
    result = {"same_windows_build": reference["WindowsBuild"] == candidate["WindowsBuild"]}
    first, second = (data["Observation"] for data in (reference, candidate))
    for label, capture in (("reference", first), ("candidate", second)):
        result[label] = {
            "leaf_tokens": [kind for kind in KINDS if capture[kind]],
            "chain_length": len(capture["Nodes"]),
            "all_nodes_ok": all(node["Status"] == "OK" for node in capture["Nodes"]),
        }
    for key in BINDING_FIELDS:
        left, right = (capture["Nodes"][0][key] for capture in (first, second))
        result["same_leaf_" + key.lower()] = (
            left.casefold() == right.casefold() if left and right else None)
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args(argv)
    try:
        if args.reference.samefile(args.candidate):
            raise ValueError("same file")
        report = compare(load(args.reference), load(args.candidate))
    except (OSError, ValueError, TypeError, AttributeError, RecursionError):
        print("Cannot compare captures. Check two distinct schema-1 reports privately.", file=sys.stderr)
        return 2
    print(json.dumps(report, sort_keys=True))
    return 0  # Comparison completed. No hardware qualification implied.


if __name__ == "__main__":
    sys.exit(main())
