# SPDX-License-Identifier: MIT
"""Compare public T10 indexes against reviewed pins without changing the cache."""
import hashlib
import json
from pathlib import Path
from urllib.request import urlopen

MANIFEST = Path(__file__).with_name("reference-manifest.json")
LIMIT = 4 * 1024 * 1024


def review(rows, fetch=urlopen):
    checked = 0
    problems = []
    for row in rows:
        name = row["file"]
        if not name.startswith("t10-"):
            continue
        url = row["url"]
        if not row["sha256"] or not url.startswith("https://www.t10.org/") or not url.endswith(".htm"):
            raise ValueError(f"Expected pinned public T10 index for {name}")
        checked += 1
        try:
            with fetch(url, timeout=30) as response:
                data = response.read(LIMIT + 1)
            if len(data) > LIMIT or hashlib.sha256(data).hexdigest() != row["sha256"]:
                problems.append(f"{name} changed or unexpected response. Review {url}")
        except OSError as exc:
            problems.append(f"{name} unavailable ({type(exc).__name__})")
    if not checked:
        raise ValueError("No T10 indexes to review")
    return checked, problems


if __name__ == "__main__":
    count, failures = review(json.loads(MANIFEST.read_text()))
    print(f"Reviewed {count} public T10 indexes. {len(failures)} need attention.")
    for problem in failures:
        print(problem)
    raise SystemExit(bool(failures))
