# SPDX-License-Identifier: MIT
"""Check the Rust core against the reviewed gaps in QUALITY_RELEASE.md."""
from pathlib import Path
import re
import sys

# LLVM report counts include function-level gaps hidden in the merged listing.
# Maximum missed lines and branch outcomes per file. Default is zero for both.
LIMITS = {
    "arena.rs": (0, 1),
    "bulk_io.rs": (1, 3),
    "completion.rs": (0, 1),
    "composite.rs": (1, 4),
    "console.rs": (0, 1),
    "device_recovery.rs": (1, 5),
    "diagnostic_disk.rs": (0, 3),
    "diagnostic_fat.rs": (1, 15),
    "diagnostic_store.rs": (0, 2),
    "flash_service.rs": (3, 3),
    "foreground.rs": (1, 1),
    "journal_pools.rs": (1, 7),
    "native_usb.rs": (0, 10),
    "persistence.rs": (5, 10),
    "record.rs": (0, 2),
    "retained.rs": (0, 7),
    "scsi.rs": (1, 0),
    "settings.rs": (2, 2),
    "snapshot.rs": (0, 3),
    "status_submission.rs": (0, 13),
    "telemetry.rs": (4, 1),
    "transport.rs": (1, 1),
}

# Keep the location AND text so other gains cannot mask a new missed line.
REVIEWED = {
    ("bulk_io.rs", 243, "Kind::Out => Err(Error::WrongPhase),"),
    ("composite.rs", 219, "return None;"),
    ("diagnostic_fat.rs", 368, "return Err(Error::Corrupt);"),
    ("flash_service.rs", 211, "self.failed(Fault::Readback);"),
    ("foreground.rs", 78, "return Err(Error::Stale);"),
    ("scsi.rs", 217, "_ => return Err(Sense::BAD_FIELD),"),
    ("transport.rs", 191, "_ => return Err(Error::WrongPhase),"),
}


# M2 is checked independently. The release guard and defensive exits
# are reviewed in M2_SIMULATION.md. No exception carries over from M1.
SIM_LIMITS = {"controller.rs": (14, 30), "profile.rs": (0, 2), "health.rs": (0, 1)}
SIM_REVIEWED = {
    ("controller.rs", 253, "return false;"),
    ("controller.rs", 371, "}"),
    ("controller.rs", 550, "self.fail(role, Fault::Mechanism);"),
    ("controller.rs", 551, "return;"),
    ("controller.rs", 612, "self.fail(role, Fault::Sensor);"),
    ("controller.rs", 613, "return;"),
}


def check(directory, mode, suite="core"):
    if suite == "core":
        limits, reviewed = LIMITS, REVIEWED
    elif suite == "drive-sim":
        limits, reviewed = SIM_LIMITS, SIM_REVIEWED
    else:
        raise SystemExit("Unknown coverage suite")
    source = Path(__file__).resolve().parents[1] / "crates" / suite / "src"
    modules = {path.name for path in source.rglob("*.rs")} - {"lib.rs"}
    measured = set()
    totals = [0, 0, 0, 0]
    summary = None
    for row in (directory / f"{mode}-report.txt").read_text().splitlines():
        fields = row.split()
        if not fields or fields[0] not in modules | {"TOTAL"}:
            continue
        name = fields[0]
        counts = [int(fields[index]) for index in (7, 8, 10, 11)]
        if name == "TOTAL":
            summary = counts
            continue
        if name in measured or not counts[0]:
            raise SystemExit(f"Missing or duplicate measurement for {name}")
        measured.add(name)
        totals = [a + b for a, b in zip(totals, counts)]
        lines, branches = limits.get(name, (0, 0))
        if counts[1] > lines or counts[3] > branches:
            raise SystemExit(f"Review {name} missed lines {counts[1]} and branches {counts[3]}")
    if not modules or modules != measured or totals != summary:
        raise SystemExit(f"Incomplete LLVM report. Check {sorted(modules ^ measured)} and totals")
    if mode == "branches" and not totals[2]:
        raise SystemExit("No branch instrumentation")

    missed = set()
    listed = set()
    name = None
    for row in (directory / f"{mode}-lines.txt").read_text().splitlines():
        if row.endswith(".rs:") and "|" not in row:
            name = Path(row[:-1]).name
            listed.add(name)
        match = re.fullmatch(r"\s*(\d+)\|\s*0\|(.*)", row)
        if match:
            missed.add((name, int(match[1]), match[2].strip()))
    if listed != modules or missed != reviewed:
        raise SystemExit(f"Review listing {listed ^ modules}, new gaps {missed - reviewed}, "
                         f"retire {reviewed - missed}")
    print(f"{len(measured)} modules, {len(missed)} reviewed source lines, totals {totals}")


if __name__ == "__main__":
    check(Path(sys.argv[1]), *sys.argv[2:])
