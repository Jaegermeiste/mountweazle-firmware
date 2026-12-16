"""Local MountWeazle session checkpoints. Run from the checkout root."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import uuid
from datetime import datetime, timezone

FIELDS = ("milestone issue objective completed in_progress files uncommitted tests evidence "
          "assumptions blockers approvals next_action remaining references environment external "
          "operations stages").split()
SCALARS = {"milestone", "issue", "objective", "next_action"}
META = {"generation", "utc", "repository", "branch", "head"}
SENSITIVE = re.compile(
    r"(?i)(?:github_pat_|gh[pousr]_[A-Za-z0-9]{16,}|-----BEGIN [A-Z ]*PRIVATE KEY|"
    r"https?://[^/\s]+@|(?:token|password|api[_-]?key|secret)\s*[=:]\s*\S+|Bearer\s+\S+)"
)


SCHEMA = 2
EXTRA = ("session_id", "resources", "decisions")
AUTO = ("schema_version", "worktree", "tracking")
LEGACY = set(FIELDS) | META


def validate(note):
    if set(note) != set(FIELDS):
        raise ValueError("Expected exactly the fields produced by draft")
    for key, value in note.items():
        values = [value] if key in SCALARS else value
        if not isinstance(values, list) or not all(isinstance(s, str) and s.strip() for s in values):
            raise ValueError(f"Invalid field: {key}")
    if SENSITIVE.search(json.dumps(note)):
        raise ValueError("Possible credential in input; redact before saving")


def render(record):
    lines = [f"# Session checkpoint {record['generation']}", ""]
    keys = ["utc", "repository", "branch", "head", *FIELDS]
    if "schema_version" in record:
        keys.extend((*AUTO, *EXTRA))
    for key in keys:
        lines.extend(["## " + key.replace("_", " "), ""])
        value = record[key]
        lines.extend(["- " + v for v in value] or ["None recorded."] if isinstance(value, list) else [str(value)])
        lines.append("")
    return "\n".join(lines)


def generations(root):
    return sorted((p for p in root.glob("[0-9]*") if re.fullmatch(r"[0-9]{10}", p.name)), reverse=True)


def read_pair(path, generation):
    record = json.loads((path / "CHECKPOINT.json").read_text())
    if not isinstance(record, dict) or type(record.get("generation")) is not int:
        raise ValueError("Invalid checkpoint")
    if "schema_version" in record:
        if type(record["schema_version"]) is not int or record["schema_version"] != SCHEMA:
            raise ValueError("Unsupported checkpoint schema")
        if set(record) != LEGACY.union(EXTRA, AUTO):
            raise ValueError("Unexpected fields")
        validate_extra(record)
        for key in ("tracking", "worktree"):
            if not isinstance(record[key], str) or not record[key].strip():
                raise ValueError(f"Invalid metadata: {key}")
    elif set(record) != LEGACY:
        raise ValueError("Invalid legacy checkpoint")
    if record["generation"] != generation:
        raise ValueError("Generation mismatch")
    for key in ("branch", "repository", "utc", "head"):
        if not isinstance(record[key], str) or not record[key].strip():
            raise ValueError(f"Invalid metadata: {key}")
    if SENSITIVE.search(json.dumps(record)):
        raise ValueError("Possible credential")
    validate({k: record[k] for k in FIELDS})
    if (path / "SESSION_STATE.md").read_text() != render(record):
        raise ValueError("Summary mismatch")
    return record


def latest(root):
    for path in generations(root):
        try:
            return read_pair(path, int(path.name))
        except (OSError, ValueError, TypeError) as error:
            import sys
            print(f"Skipping unreadable generation {path.name}: {type(error).__name__}", file=sys.stderr)
    return None


def sync_dir(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def validate_extra(note):
    if not re.fullmatch(r"[0-9a-f]{32}", note["session_id"]):
        raise ValueError("Expected a local session identifier from draft")
    for key in ("resources", "decisions"):
        if not isinstance(note[key], list) or not all(isinstance(x, str) and x.strip() for x in note[key]):
            raise ValueError(f"Invalid field: {key}")


def checkout(repo):
    # Summarize filenames locally without copying unreviewed paths into a record.
    status = subprocess.check_output(["git", "status", "--porcelain=v1", "-z",
                                      "--no-renames", "--untracked-files=all"])
    upstream = subprocess.run(["git", "rev-parse", "--verify", "--quiet", "@{upstream}"],
                              capture_output=True, text=True)
    relation = "No cached upstream ref"
    if upstream.returncode == 0:
        ahead, behind = git("rev-list", "--left-right", "--count", "HEAD...@{upstream}").split()
        relation = f"Cached upstream {upstream.stdout.strip()}, ahead {ahead}, behind {behind}"
    return dict(repository=repo.name, branch=git("rev-parse", "--abbrev-ref", "HEAD"),
                head=git("rev-parse", "HEAD"), tracking=relation,
                worktree=f"{status.count(bytes([0]))} status entries, SHA-256 {hashlib.sha256(status).hexdigest()}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("draft").add_argument("--new-session", action="store_true")
    commands.add_parser("check")
    commands.add_parser("show").add_argument("--json", action="store_true")
    save = commands.add_parser("save")
    save.add_argument("draft", type=Path)
    save.add_argument("--after", required=True, type=int)
    args = parser.parse_args()
    repo = Path(git("rev-parse", "--show-toplevel"))
    root = repo / "docs/mountweazle/.session"
    current = latest(root)
    if args.command == "check":
        if not current:
            parser.exit(1, "No valid generation. Reconstruct state.\n")
        actual = checkout(repo)
        changes = [key for key, value in actual.items() if current.get(key) != value]
        if changes:
            parser.exit(1, "Reconcile checkpoint fields: " + ", ".join(changes) + "\n")
        print("Local Git identifiers and status listing match. Inspect diffs and live fork separately.")
    elif args.command == "show":
        if not current:
            parser.exit(1, "No valid generation; reconstruct from Git, evidence and GitHub.\n")
        print(json.dumps(current, indent=2) if args.json else render(current))
    elif args.command == "draft":
        note = {k: current[k] if current else ("" if k in SCALARS else []) for k in FIELDS}
        previous = current or {}
        note.update(session_id=previous.get("session_id") or uuid.uuid4().hex,
                    resources=previous.get("resources", []), decisions=previous.get("decisions", []))
        if args.new_session:
            note["session_id"] = uuid.uuid4().hex
        print(json.dumps(note, indent=2))
    else:
        note = json.loads(args.draft.read_text())
        if set(note) == set(FIELDS):  # Draft from the original helper
            note.update(session_id=(current or {}).get("session_id") or uuid.uuid4().hex,
                        resources=[], decisions=[])
        if set(note) != set(FIELDS).union(EXTRA):
            parser.error("Unexpected draft fields")
        validate_extra(note)
        validate({k: note[k] for k in FIELDS})
        root.mkdir(mode=0o700, exist_ok=True)
        sync_dir(root.parent)
        with (root / ".lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            current = latest(root)
            if args.after != (current["generation"] if current else 0):
                parser.error("Checkpoint advanced; reconcile before saving")
            number = max((int(p.name) for p in generations(root)), default=0) + 1
            record = dict(note, generation=number, utc=datetime.now(timezone.utc).isoformat(),
                          schema_version=SCHEMA, **checkout(repo))
            if SENSITIVE.search(json.dumps(record)):
                parser.error("Possible credential in checkpoint metadata")
            pending = Path(tempfile.mkdtemp(prefix=".pending-", dir=root))
            for name, body in (("CHECKPOINT.json", json.dumps(record, indent=2)),
                               ("SESSION_STATE.md", render(record))):
                with (pending / name).open("x") as stream:
                    stream.write(body if body.endswith("\n") else body + "\n")
                    stream.flush()
                    os.fsync(stream.fileno())
            read_pair(pending, number)
            sync_dir(pending)
            pending.rename(root / f"{number:010d}")
            sync_dir(root)
            print(f"Published generation {number}")


if __name__ == "__main__":
    main()
