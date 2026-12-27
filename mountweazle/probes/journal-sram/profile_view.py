# SPDX-License-Identifier: MIT
"""Build an offline interactive profile from checked replay evidence."""
import argparse
import json
from pathlib import Path

from profile_evidence import check_paths, check_stacks, check_traces, require
from profile_report import read


def drive_cases(directory):
    manifest = read(directory / "manifest.json")
    require(manifest["complete"] is True, "incomplete drive replay")
    for build in ("release", "debug"):
        for op in ("motion-0", "motion-1", "geometry-39", "geometry-40"):
            row = read(directory / f"{build}-{op}.json")
            require((row["status"], row["build"], row["operation"]) == ("matched", build, op),
                    "unexpected drive workload")
            check_paths(row)
            yield f"drive {build} / {op}", row


def collect(traces, drives=None, stacks=None):
    data = dict(cases={}, usb={})
    for build, (timeline, _, pairs) in check_traces(traces).items():
        data["usb"][build] = timeline
        for name, row in pairs.items():
            require("paths" in row, "regenerate traces with caller attribution")
            data["cases"][f"{build} / {name}"] = row
    if drives:
        data["cases"].update(drive_cases(drives))
        data["drive_revision"] = read(drives / "manifest.json")["revision"]
    if stacks:
        report = read(stacks / "profile-report.json")
        data["stacks"] = check_stacks(report, stacks / "m1-irq")
        data["stack_revision"] = report["revision"]
    return data


def render(data):
    template = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    # Evidence is data, including when a symbol resembles an HTML closing tag.
    payload = json.dumps(data, allow_nan=False, separators=(",", ":")).replace("<", "\\u003c")
    return template.replace("PROFILE_JSON", payload)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("traces", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--drives", type=Path, help="complete drive replay directory")
    parser.add_argument("--stacks", type=Path, help="extracted M1 evidence directory")
    args = parser.parse_args()
    data = collect(args.traces, args.drives, args.stacks)
    page = render(data)
    with args.output.open("x", encoding="utf-8") as output:
        output.write(page)


if __name__ == "__main__":
    main()
