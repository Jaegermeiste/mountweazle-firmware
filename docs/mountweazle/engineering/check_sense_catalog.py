# SPDX-License-Identifier: MIT
"""Offline check of sense.rs, including UNUSED entries invisible to rustc."""
import json
import re
from collections import Counter

from reference_cache import CACHE, HERE, digest

SOURCE = HERE.parents[2] / "mountweazle/crates/core/src/sense.rs"


def registry(filename):
    entries = json.loads((HERE / "reference-manifest.json").read_text())
    entry = next(row for row in entries if row["file"] == filename)
    path = CACHE / filename
    if digest(path) != entry["sha256"]:
        raise ValueError(f"Unverified reference {filename}")
    return path.read_text()


def compare(label, expected, actual):
    missing = Counter(expected) - Counter(actual)
    extra = Counter(actual) - Counter(expected)
    if missing or extra:
        raise ValueError(f"{label} missing {missing}, extra {extra}")


def qualifiers(text):
    for item in text.split(","):
        if item == "NN":
            yield item  # Parameterized entry, not 256 separate assignments.
        else:
            bounds = item.split("-")
            for value in range(int(bounds[0], 16), int(bounds[-1], 16) + 1):
                yield f"{value:02X}"


def check(source):
    keys = re.findall(r'class="codes">([0-9A-F])h</td><td class="codes">([^<]+)',
                      registry("t10-sense.htm"))
    expected = [(int(code, 16), name.replace(" ", "").lower()) for code, name in keys]
    expected.append((12, "reserved"))
    key_enum = source.split("pub enum SenseKey {")[1].split("}")[0]
    actual = [(int(code, 16), name.lower()) for name, code in
              re.findall(r"(\w+)[ \t]*=[ \t]*0x([0-9a-f]+),", key_enum)]
    compare("sense keys", expected, actual)

    # Ignore empty rows in the pinned fixed-column T10 table.
    pairs = re.findall(r"^([0-9A-F]{2})h/([0-9A-F]{2}|NN)h[^\n]{17}\S",
                       registry("t10-asc.htm"), re.MULTILINE)
    if not pairs:
        raise ValueError("Review T10 table format")
    asc_enum = source.split("pub enum Asc {")[1].split("}")[0]
    indexed = []
    for line in asc_enum.splitlines():
        assignment = re.search(r"[ \t]*=[ \t]*0x([0-9a-f]{2}),", line)
        if not assignment:
            continue
        code = assignment[1].upper()
        if code == "80" and "UNUSED: MountWeazleReserved" in line:
            continue  # Local allocation outside the standard registry.
        if not line.lstrip().startswith("//"):
            indexed.append((code, "00"))
        if "ASCQ " in line:
            values = line.split("ASCQ ")[1].split()[0]
            indexed.extend((code, value) for value in qualifiers(values))
    compare("ASC/ASCQ", pairs, indexed)
    return len(actual), len({code for code, _ in pairs}), len(pairs)


if __name__ == "__main__":
    positions, families, entries = check(SOURCE.read_text())
    print(f"{positions} key positions, {families} ASC families, {entries} ASC/ASCQ entries")
