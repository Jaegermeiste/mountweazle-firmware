"""Verify pinned local reference files, optionally fetching missing entries."""
import argparse
import hashlib
import json
import shutil
import tempfile
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
CACHE = HERE.parent / ".references"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def check(row, fetch):
    name = row["file"]
    if name != Path(name).name or not row["url"].startswith("https://"):
        raise ValueError("Invalid reference path or URL")
    if not row["sha256"]:
        print("UNAVAILABLE", name, row["status"])
        return
    dest = CACHE / name
    if fetch and not dest.exists():
        CACHE.mkdir(exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=CACHE) as tmp:
            with urllib.request.urlopen(row["url"], timeout=60) as src:
                shutil.copyfileobj(src, tmp)
            tmp.flush()
            path = Path(tmp.name)
            if digest(path) != row["sha256"]:
                raise ValueError("Publisher bytes differ from pin")
            # Publish without replacing an existing file.
            dest.hardlink_to(path)
    if digest(dest) != row["sha256"]:
        raise ValueError("Local digest differs from pin")
    print("OK", name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fetch", action="store_true")
    parser.add_argument("files", nargs="*", help="Manifest filenames; default all")
    args = parser.parse_args()
    rows = json.loads((HERE / "reference-manifest.json").read_text())
    if set(args.files) - {row["file"] for row in rows}:
        parser.error("Unknown reference")
    failures = 0
    for row in rows:
        if args.files and row["file"] not in args.files:
            continue
        try:
            check(row, args.fetch)
        except (OSError, ValueError) as err:
            print("ERROR", row["file"], err)
            failures += 1
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
