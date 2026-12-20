"""Verify a GitHub source tarball or ZIP against the files in a local Git export."""
import argparse
import hashlib
import io
from pathlib import Path
import stat
import subprocess
import tarfile
import zipfile


def add_file(files, name, stream, mode, prefix):
    root, separator, path = name.partition("/")
    if root != prefix or not separator or any(p in ("", ".", "..") for p in path.split("/")):
        raise ValueError(f"Unexpected archive path: {name}")
    if path in files:
        raise ValueError(f"Duplicate archive member: {path}")
    files[path] = (hashlib.file_digest(stream, "sha256").digest(), bool(mode & 0o111))


def tar_files(archive, prefix):
    files = {}
    for member in archive:
        if member.isdir():
            continue
        if not member.isfile():
            raise ValueError(f"Unsupported archive member: {member.name}")
        with archive.extractfile(member) as stream:
            add_file(files, member.name, stream, member.mode, prefix)
    return files


def zip_files(path, prefix):
    files = {}
    with zipfile.ZipFile(path) as archive:
        for member in archive.infolist():
            if member.is_dir():
                continue
            mode = member.external_attr >> 16
            if stat.S_IFMT(mode) not in (0, stat.S_IFREG):
                raise ValueError(f"Unsupported archive member: {member.filename}")
            with archive.open(member) as stream:
                add_file(files, member.filename, stream, mode, prefix)
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision")
    parser.add_argument("archive", type=Path)
    parser.add_argument("--repo-name", default="mountweazle-firmware")
    args = parser.parse_args()
    sha = subprocess.check_output(["git", "rev-parse", "--verify", "--end-of-options",
                                   args.revision + "^{commit}"], text=True).strip()
    prefix = f"{args.repo_name}-{sha}"
    export = subprocess.check_output(["git", "archive", "--format=tar", "--prefix=expected/", sha])
    with tarfile.open(fileobj=io.BytesIO(export)) as archive:
        expected = tar_files(archive, "expected")
    if zipfile.is_zipfile(args.archive):
        actual = zip_files(args.archive, prefix)
    else:
        with tarfile.open(args.archive) as archive:
            actual = tar_files(archive, prefix)
    mismatches = [p for p in sorted(expected.keys() | actual.keys()) if expected.get(p) != actual.get(p)]
    if mismatches:
        parser.exit(1, "Missing, extra or changed files:\n" + "\n".join(mismatches) + "\n")
    print(f"{args.archive.name}: {len(actual)} files match Git export {sha}")


if __name__ == "__main__":
    main()
