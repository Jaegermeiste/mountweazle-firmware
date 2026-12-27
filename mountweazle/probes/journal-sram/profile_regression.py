# SPDX-License-Identifier: MIT
"""Informational CI regression review of the exact parent, never the latest branch tip."""
import argparse
import io
import json
import re
import subprocess
import zipfile
from pathlib import Path

from profile_report import compare, read, unique, validate


def parent_report(repository, revision, branch, *, fetch=None):
    if not re.fullmatch("[0-9a-f]{40}", revision):
        raise ValueError("expected full parent SHA")

    def github(path):
        return subprocess.check_output(["gh", "api", f"repos/{repository}/actions/{path}"], timeout=60)

    get = fetch or github
    query = f"workflows/m0-link.yml/runs?event=push&status=success&head_sha={revision}"
    for run in json.loads(get(query))["workflow_runs"]:
        if (run["head_sha"] != revision or run["head_branch"] != branch
                or run["event"] != "push" or run["conclusion"] != "success"
                or run["head_repository"]["full_name"] != repository):
            continue
        artifacts = json.loads(get(f"runs/{run['id']}/artifacts"))["artifacts"]
        for item in artifacts:
            if item["name"] != "m0-link-evidence" or item["expired"]:
                continue
            if item["size_in_bytes"] > 16 * 1024 * 1024:
                raise ValueError("oversize evidence archive")
            with zipfile.ZipFile(io.BytesIO(get(f"artifacts/{item['id']}/zip"))) as archive:
                if archive.namelist().count("profile-report.json") != 1:
                    raise ValueError("expected exactly one baseline report")
                member = archive.getinfo("profile-report.json")
                if member.file_size > 4 * 1024 * 1024:
                    raise ValueError("oversize profile")
                baseline = json.loads(archive.read(member), object_pairs_hook=unique)
            validate(baseline)
            if baseline["revision"] != revision:
                raise ValueError("baseline SHA mismatch")
            return baseline
    return None


def review(before, after, parent):
    validate(after)
    reason = None
    if before is None:
        reason = "No successful parent run with retained evidence"
    elif before["revision"] != parent:
        raise ValueError("unexpected parent revision")
    elif before["workload"] != after["workload"] or before["toolchain"] != after["toolchain"]:
        reason = "Workload or toolchain changed"
    if reason:
        return dict(status="no comparison", reason=reason, before=parent, after=after["revision"])
    result = compare(before, after)
    for change in result["changes"]:
        change["direction"] = ("capacity" if change["metric"].endswith(".capacity") else
                               "increase" if change["delta"] > 0 else "decrease")
    return dict(status="compared", **result)


def summary(result):
    yield "### ARM replay comparison"
    yield f"`{result['before'][:12]}` → `{result['after'][:12]}`"
    if result["status"] != "compared":
        yield f"\nNo comparison. {result['reason']}. This run starts a new baseline."
        return
    changes = result["changes"]
    increases = sum(row["direction"] == "increase" for row in changes)
    yield (f"\n{result['cases']} cases · {len(changes)} changes · {increases} increases "
           f"to review · {len(result['unknown'])} unknown measurements")
    if changes:
        yield "\nWorkload | Metric | Before | After | Change"
        yield "--- | --- | ---: | ---: | ---:"
        for row in sorted(changes, key=lambda r: r["direction"] != "increase")[:20]:
            metric = re.sub(r"[^a-zA-Z0-9_.:-]", "_", row["metric"])[:96]
            yield f"{row['case']} | `{metric}` | {row['before']} | {row['after']} | {row['delta']:+}"
    yield "\nStack values are bytes. Instruction counts are workload maxima. Full results are in profile-delta.json."


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--branch", required=True)
    parser.add_argument("--parent", required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    current = read(args.report)
    if current["revision"] != args.revision:
        parser.error("current SHA mismatch")
    baseline = parent_report(args.repository, args.parent, args.branch)
    result = review(baseline, current, args.parent)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    print(*summary(result), sep="\n")
