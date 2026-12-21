# SPDX-License-Identifier: MIT
"""Read GitHub service metadata only. No findings, source, or credentials in output."""
import argparse
import json
import re
import subprocess
import sys
from urllib.parse import urlencode


REPOSITORY = "Jaegermeiste/mountweazle-firmware"
EXPECTED = frozenset(("actions", "c-cpp", "python", "rust"))


def read_metadata(endpoint, projection):
    result = subprocess.run(
        ["gh", "api", f"repos/{REPOSITORY}/{endpoint}", "--jq", projection],
        capture_output=True, text=True, timeout=60, check=True
    )
    return json.loads(result.stdout)


def gaps(setup, analyses, revision):
    problems = []
    if setup["state"] != "configured" or setup["query_suite"] != "default":
        problems.append("Review managed setup or query suite")
    if setup["schedule"] != "weekly":
        problems.append("Check scheduling and recent eligible activity")
    if set(setup["languages"]) != EXPECTED:
        problems.append("Configured languages differ from the reviewed baseline")
    for language in sorted(EXPECTED):
        matches = [row for row in analyses if row["commit_sha"] == revision
                   and row["category"] == f"/language:{language}"]
        if not matches:
            problems.append(f"{language} has no matching upload in the recent results")
        elif not max(matches, key=lambda row: row["id"])["clean_upload"]:
            problems.append(f"{language} upload needs private review for errors or warnings")
    return problems


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("branch", choices=("master", "mountweazle-dev", "mountweazle-m2-drive-simulation"))
    parser.add_argument("--sha", help="Expected full SHA at the remote branch tip")
    args = parser.parse_args()
    revision = read_metadata("branches/" + args.branch, ".commit.sha | @json")
    if not re.fullmatch("[0-9a-f]{40}", revision):
        raise ValueError("Invalid remote revision")
    print(args.branch, revision)
    if args.sha and args.sha != revision:
        print("Branch head differs from expected revision")
        return 1
    setup = read_metadata("code-scanning/default-setup",
                          "{state, query_suite, schedule, languages}")
    query = urlencode({"ref": "refs/heads/" + args.branch, "tool_name": "CodeQL",
                       "per_page": 100})
    analyses = read_metadata(
        "code-scanning/analyses?" + query,
        '[.[] | {id, commit_sha, category, clean_upload: '
        '((.error // "") == "" and (.warning // "") == "")}]'
    )
    problems = gaps(setup, analyses, revision)
    for problem in problems:
        print(problem)
    if not problems:
        print("Four expected CodeQL uploads confirmed. Alert disposition is separate.")
    print("Review CodeQL results and both Dependabot queues privately.")
    return int(bool(problems))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, subprocess.SubprocessError, ValueError, TypeError, KeyError):
        sys.exit("Metadata unavailable. Check GitHub access and run status privately.")
