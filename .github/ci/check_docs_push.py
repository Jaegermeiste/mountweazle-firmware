# SPDX-License-Identifier: MIT
"""Verify repository workflows for one docs push without waiting for managed scans."""
import argparse
import json
import subprocess
import sys
import time

from change_scope import docs_only, git

REPO = "Jaegermeiste/mountweazle-firmware"
WORKFLOWS = ("CI", "User guide review", "MountWeazle host quality", "M0 stock and mixed linkage")


def snapshot(branch, tip):
    runs = subprocess.check_output([
        "gh", "run", "list", "-R", REPO, "--branch", branch, "--commit", tip,
        "--json", "name,event,status,conclusion,headSha,headBranch,databaseId",
    ], timeout=60)
    states = {}
    for row in sorted(json.loads(runs), key=lambda item: item["databaseId"]):
        if row["headSha"] != tip or row["headBranch"] != branch:
            raise ValueError("unexpected branch or revision")
        if row["event"] == "push":
            name = row["name"]
        elif row["event"] == "dynamic" and row["name"] == f"Push on {branch}":
            name = "CodeQL"
        else:
            continue
        states[name] = row["conclusion"] if row["status"] == "completed" else "pending"
    return states


def verify(branch, base, tip):
    if branch not in ("master", "mountweazle-dev", "mountweazle-m2-drive-simulation", "profiler-dev"):
        raise ValueError("unexpected branch")
    if not docs_only(base, tip):
        raise ValueError("full verification required")
    required = WORKFLOWS if branch != "profiler-dev" else ("CI", "M0 stock and mixed linkage")
    for attempt in range(120):
        states = snapshot(branch, tip)
        scan = states.get("CodeQL", "unreported")
        if any(value not in ("pending", "success") for value in states.values()):
            print("Check unsuccessful workflows:", states)
            return 1
        if all(states.get(name) == "success" for name in required):
            print(f"{branch} {tip} documentation workflows passed. Managed CodeQL: {scan}.")
            return 0
        if attempt < 119:
            time.sleep(15)
    raise TimeoutError("repository workflows still pending or missing")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", help="full remote branch SHA before the push")
    parser.add_argument("after", help="full pushed SHA")
    args = parser.parse_args()
    try:
        sys.exit(verify(git("branch", "--show-current").decode().strip(), args.before, args.after))
    except (OSError, subprocess.SubprocessError, ValueError, KeyError) as error:
        sys.exit(str(error))
