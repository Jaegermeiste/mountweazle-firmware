# SPDX-License-Identifier: MIT
"""Compare the Git index and public wiki with the last human guide review."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]
RECORD = Path(__file__).with_name("wiki-review.json")
WIKI = "https://github.com/Jaegermeiste/mountweazle-firmware.wiki.git"


def group(path):
    if path.startswith(("src/", "inc/", "mountweazle/crates/")):
        return "firmware"
    if path.startswith(("mountweazle/brand/", "mountweazle/wiki/media/")):
        return "artwork"
    if path.startswith("docs/"):
        return "engineering"
    if path.startswith(("mountweazle/", "scripts/", ".github/")):
        return "tools and delivery"
    return "project and support"


def fingerprint():
    # Include paths and Git object IDs so renames and deletions count too.
    entries = subprocess.check_output(["git", "ls-files", "--stage", "-z"], cwd=ROOT)
    groups = {}
    for entry in entries.split(b"\0"):
        if not entry:
            continue
        metadata, filename = entry.split(b"\t", 1)
        if not metadata.endswith(b" 0"):
            raise ValueError("Resolve merge conflicts before reviewing the guide")
        path = filename.decode("utf-8", errors="surrogateescape")
        if path == RECORD.relative_to(ROOT).as_posix():
            continue
        groups.setdefault(group(path), hashlib.sha256()).update(entry + b"\0")
    return {name: digest.hexdigest() for name, digest in sorted(groups.items())}


def wiki_snapshot():
    # Read Git object IDs without checking out or executing wiki content.
    with tempfile.TemporaryDirectory() as folder:
        subprocess.run(["git", "clone", "--quiet", "--bare", "--depth=1", WIKI, folder],
                       check=True, timeout=60)
        revision = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=folder, text=True
        ).strip()
        entries = subprocess.check_output(
            ["git", "ls-tree", "-rz", revision, "--", "images/"], cwd=folder
        )
    published = {}
    for entry in entries.split(b"\0"):
        if entry:
            metadata, name = entry.decode().split("\t", 1)
            if name != "images/.gitattributes":
                published[name] = metadata.split()[2]
    return revision, published


def check_media(sources, published):
    if set(sources) != set(published):
        print("Review the wiki images inventory and media mapping.")
        return False
    for name, source in sources.items():
        if not source.startswith(("mountweazle/wiki/media/", "mountweazle/brand/")):
            raise ValueError("Expected a guide or brand asset")
        blob = subprocess.check_output(
            ["git", "rev-parse", "--verify", ":" + source], cwd=ROOT, text=True
        ).strip()
        if blob != published[name]:
            print(f"Wiki copy differs from the staged original at {source}")
            return False
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--online", action="store_true", help="compare the public wiki HEAD too")
    args = parser.parse_args()
    record = json.loads(RECORD.read_text(encoding="utf-8"))
    actual = fingerprint()
    if args.online:
        actual["wiki"], published = wiki_snapshot()
        if not check_media(record["media"], published):
            return 1
    else:
        print("Offline review checks the Git index only. Wiki revision unchecked.")
    expected = record["reviewed"]
    changed = False
    for name in sorted(set(actual) | set(expected)):
        if name == "wiki" and not args.online:
            continue
        if name not in actual or actual[name] != expected.get(name):
            print(f"Review needed for {name}. Current value is {actual.get(name, 'absent')}")
            changed = True
    if changed:
        print("Compare affected pages with the change before updating wiki-review.json.")
        return 1
    print("Reviewed inputs match. Editorial accuracy still needs human review.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
