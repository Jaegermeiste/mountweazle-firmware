"""Local MountWeazle session checkpoints. Run from the checkout root."""
import argparse
import fcntl
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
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
    for key in ("utc", "repository", "branch", "head", *FIELDS):
        lines.extend(["## " + key.replace("_", " "), ""])
        value = record[key]
        lines.extend(["- " + v for v in value] or ["None recorded."] if isinstance(value, list) else [value])
        lines.append("")
    return "\n".join(lines)


def generations(root):
    return sorted((p for p in root.glob("[0-9]*") if re.fullmatch(r"[0-9]{10}", p.name)), reverse=True)


def latest(root):
    for path in generations(root):
        try:
            record = json.loads((path / "CHECKPOINT.json").read_text())
            if set(record) != META | set(FIELDS) or record["generation"] != int(path.name):
                raise ValueError("Generation mismatch")
            validate({k: record[k] for k in FIELDS})
            if (path / "SESSION_STATE.md").read_text() != render(record):
                raise ValueError("Summary mismatch")
            return record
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("draft")
    commands.add_parser("show").add_argument("--json", action="store_true")
    save = commands.add_parser("save")
    save.add_argument("draft", type=Path)
    save.add_argument("--after", required=True, type=int)
    args = parser.parse_args()
    repo = Path(git("rev-parse", "--show-toplevel"))
    root = repo / "docs/mountweazle/.session"
    current = latest(root)
    if args.command == "show":
        if not current:
            parser.exit(1, "No valid generation; reconstruct from Git, evidence and GitHub.\n")
        print(json.dumps(current, indent=2) if args.json else render(current))
    elif args.command == "draft":
        print(json.dumps({k: current[k] if current else ("" if k in SCALARS else []) for k in FIELDS}, indent=2))
    else:
        note = json.loads(args.draft.read_text())
        validate(note)
        root.mkdir(mode=0o700, exist_ok=True)
        sync_dir(root.parent)
        with (root / ".lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            current = latest(root)
            if args.after != (current["generation"] if current else 0):
                parser.error("Checkpoint advanced; reconcile before saving")
            number = max((int(p.name) for p in generations(root)), default=0) + 1
            record = dict(note, generation=number, utc=datetime.now(timezone.utc).isoformat(),
                          repository=repo.name, branch=git("rev-parse", "--abbrev-ref", "HEAD"),
                          head=git("rev-parse", "HEAD"))
            if SENSITIVE.search(json.dumps(record)):
                parser.error("Possible credential in checkpoint metadata")
            pending = Path(tempfile.mkdtemp(prefix=".pending-", dir=root))
            for name, body in (("CHECKPOINT.json", json.dumps(record, indent=2)),
                               ("SESSION_STATE.md", render(record))):
                with (pending / name).open("x") as stream:
                    stream.write(body if body.endswith("\n") else body + "\n")
                    stream.flush()
                    os.fsync(stream.fileno())
            sync_dir(pending)
            pending.rename(root / f"{number:010d}")
            sync_dir(root)
            print(f"Published generation {number}")


if __name__ == "__main__":
    main()
