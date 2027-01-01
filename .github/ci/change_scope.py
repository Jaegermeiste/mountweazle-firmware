# SPDX-License-Identifier: MIT
"""Classify the complete tested tree change. Only a positive match skips builds."""
import os
import re
import subprocess
from pathlib import Path


def git(*args):
    return subprocess.check_output(["git", *args], stderr=subprocess.DEVNULL)


def documentation(path):
    return (path in (b"README.md", b"docs/mountweazle/engineering/wiki-review.json")
            or path.startswith(b"docs/mountweazle/") and path.endswith(b".md")
            or path.startswith(b"mountweazle/wiki/media/") and path.endswith(b".svg"))


def docs_only(base, tip):
    """Use both sides of renames, raw paths and modes. No API file-count limit."""
    if not all(re.fullmatch("[0-9a-f]{40}", sha) and sha != "0" * 40 for sha in (base, tip)):
        return False
    try:
        git("merge-base", "--is-ancestor", base, tip)
        raw = git("diff", "--raw", "-z", "--no-renames", "--no-ext-diff",
                  "--ignore-submodules=none", base, tip, "--")
    except subprocess.CalledProcessError:
        return False

    if not raw or not raw.endswith(b"\0"):
        return False
    fields = raw[:-1].split(b"\0")
    if len(fields) % 2:
        return False
    for header, path in zip(fields[::2], fields[1::2]):
        modes = header.split()[:2]
        if modes not in ([b":100644", b"100644"], [b":000000", b"100644"],
                         [b":100644", b"000000"]) or not documentation(path):
            return False
    return True


def classify(env):
    event = env.get("GITHUB_EVENT_NAME")
    tip = env.get("GITHUB_SHA", "")
    if event == "push":
        if not env.get("GITHUB_REF", "").startswith("refs/heads/") or env.get("FORCED") != "false":
            return False
        # Every profiler push provides the next revision's parent report.
        if env.get("LINKAGE") == "true" and env["GITHUB_REF"] == "refs/heads/profiler-dev":
            return False
        base = env.get("BEFORE", "")
    elif event == "pull_request":
        # Test the actual merge result, not just the PR's last commit.
        base = env.get("PR_BASE", "")
        parents = git("show", "-s", "--format=%P", "HEAD").decode().split()
        if parents != [base, env.get("PR_HEAD")]:
            return False
    else:
        return False
    return git("rev-parse", "HEAD").decode().strip() == tip and docs_only(base, tip)


if __name__ == "__main__":
    skip = classify(os.environ)
    print("Documentation only" if skip else "Full checks")
    with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as output:
        print(f"docs_only={str(skip).lower()}", file=output)
