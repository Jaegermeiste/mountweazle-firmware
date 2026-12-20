# SPDX-License-Identifier: MIT
"""Compare the Git index and public wiki with the last human guide review."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]
RECORD = Path(__file__).with_name("wiki-review.json")
WIKI = "https://github.com/Jaegermeiste/mountweazle-firmware.wiki.git"


# Keep this allowlist narrow. Unknown files and syntax retain full review.
INTERNAL_TEST_DIRS = ("mountweazle/quality/", "mountweazle/crates/core/tests/")
PYTHON_TEST_DIRS = {
    "docs/mountweazle/engineering", "mountweazle/tools/updater", "mountweazle/probes/wsl",
}
CI_REQUIREMENTS = {
    ".github/ci/requirements-build-tools.txt",
    ".github/ci/requirements-firmware.txt",
    ".github/ci/requirements-pip.txt",
    "mountweazle/probes/journal-sram/requirements-emulator.txt",
}
ACTION_PIN = re.compile(
    rb"(uses: [A-Za-z0-9_./-]+@)[0-9a-f]{40}(?: # v[0-9]+(?:\.[0-9]+)*)?"
)
PACKAGE_PIN = re.compile(
    rb"^([A-Za-z0-9_.-]+==)[0-9][A-Za-z0-9_.+-]*(?: --hash=sha256:[0-9a-f]{64})+$",
    re.MULTILINE,
)


def internal_only(path):
    relative = PurePosixPath(path)
    return (path == ".github/dependabot.yml" or path.startswith(INTERNAL_TEST_DIRS)
            or (str(relative.parent) in PYTHON_TEST_DIRS and relative.match("test_*.py")))


def workflow_input(content):
    """Normalize only full action pins at step depth in our block-style jobs."""
    lines = content.split(b"\n")
    steps_key = b"    steps:"
    key_indent = steps_key.index(b"steps:")
    list_marker = b"- "
    in_steps = False
    step_indent = None
    for index, line in enumerate(lines):
        body = line.lstrip(b" ")
        if not body or body.startswith(b"#"):
            continue
        indent = len(line) - len(body)
        if indent <= key_indent and not body.startswith(list_marker):
            in_steps = line == steps_key
            step_indent = None
            continue
        if not in_steps:
            continue
        if step_indent is None and body.startswith(list_marker):
            step_indent = indent
        if step_indent is None:
            continue
        if indent == step_indent and body.startswith(list_marker):
            body = body[len(list_marker):]
        elif indent != step_indent + len(list_marker):
            continue
        match = ACTION_PIN.fullmatch(body)
        if match:
            lines[index] = line[:-len(body)] + match[1] + b"<pin>"
    return b"\n".join(lines)


def review_entry(path, metadata, filename):
    mode, blob, stage = metadata.split()
    if mode in (b"100644", b"100755"):
        if internal_only(path):
            return None
        workflow = path.startswith(".github/workflows/") and path.endswith((".yml", ".yaml"))
        if workflow or path in CI_REQUIREMENTS:
            # Always use the index blob, including in a shallow Actions checkout.
            content = subprocess.check_output(["git", "cat-file", "blob", blob], cwd=ROOT)
            normalized = (workflow_input(content) if workflow else
                          PACKAGE_PIN.sub(rb"\g<1><pin>", content))
            metadata = b" ".join((mode, hashlib.sha256(normalized).hexdigest().encode(), stage))
    return metadata + b"\t" + filename + b"\0"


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
        reviewed = review_entry(path, metadata, filename)
        if reviewed is not None:
            groups.setdefault(group(path), hashlib.sha256()).update(reviewed)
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
