# SPDX-License-Identifier: MIT
"""Check completeness and consistency without treating host time as a budget."""
import argparse
from collections import Counter
from pathlib import Path

from profile_events import EVENT_LIMIT, MODULUS, START_EVENTS
from profile_report import read, validate
from stack_profile import interrupt_budget


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_usb(row):
    events, counts = row["events"], row["counts"]
    require(row["source"] == "thumb-instructions" and row["host_time"] is None, "USB clock source")
    total = sum(counts.values())
    require(row["bits"] == 32 and 0 < len(events) == min(total, EVENT_LIMIT), "USB window size")
    retained = Counter(event["kind"] for event in events)
    require(all(0 < count and retained[kind] <= count for kind, count in counts.items())
            and retained.keys() <= counts.keys(), "USB event totals")
    require(all(counts[key] > 0 for key in ("attach", "setup", "bot", "irq", "published", "foreground"))
            and counts["bus-reset"] >= 2 and counts["published"] == counts["irq"], "USB coverage")
    sequence, clock = 0, 0
    for index, event in enumerate(events):
        now = event["wrap"] * MODULUS + event["counter"]
        gap = event["sequence"] - sequence - 1
        # Only the boundary between the preserved start and rotating tail can hide emissions.
        omitted = total - len(events) if index == START_EVENTS else 0
        require(gap >= event["gap"] >= 0 and gap - event["gap"] >= omitted
                and (omitted > 0 or gap == event["gap"])
                and 0 <= event["counter"] < MODULUS and now >= clock,
                "USB sequence or counter")
        sequence, clock = event["sequence"], now
    require(sequence - len(events) == row["lost"], "USB loss accounting")


def check_pair(row, build, operation):
    require((row["status"], row["build"], row["operation"]) == ("matched", build, operation),
            "unmatched or misidentified replay")
    phases = row["phases"]
    require(phases.keys() <= {"compute", "flash_busy", "watchdog"}
            and all(type(value) is int and value > 0 for value in phases.values())
            and row["instructions"] == sum(phases.values()) > 0, "missing instruction attribution")
    require(row["model_writes"] > 0 and row["model_flash_us"] > 0, "missing modeled work")
    require(row["watchdog_wait_units"] > 0 if operation == "watchdog"
            else row["watchdog_wait_units"] == 0, "terminal watchdog wait")
    require(row["functions"] and row["blocks"] and row["traffic"], "missing hot path evidence")


def check_stacks(report, directory):
    metrics = validate(report)
    for case, values in metrics.items():
        irq = read(directory / "interrupts" / f"{case}.json")
        require(case == f"{irq['build']}-{irq['protocol']}", "interrupt workload identity")
        require(irq["target_irq_peak"] is None and values["irq.peak"] is None, "unexpected target claim")
        require((irq["irq_limit"], irq["thread_limit"]) ==
                (values["irq.capacity"], values["thread.capacity"]), "stack capacities")
        peak = max(value for key, value in values.items() if key.startswith("stack."))
        require(peak == irq["thread_peak"], "thread peak")
        body = values["handler.bytes"] if irq["handler_calls"] else None
        expected = [] if body is None else [interrupt_budget(peak, [body] * depth) for depth in (1, 2)]
        require(irq["body_bytes"] == body and irq["models"] == expected, "interrupt model")


def check_traces(directory):
    for build in ("prod", "debug"):
        check_usb(read(directory / f"{build}-usb.json"))
        for operation in ("critical", "routine", "watchdog"):
            check_pair(read(directory / f"{build}-{operation}.json"), build, operation)


def check(report, directory):
    check_stacks(report, directory)
    check_traces(directory)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--stacks-only", action="store_true")
    mode.add_argument("--traces-only", action="store_true")
    parser.add_argument("report", type=Path, nargs="?")
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    if args.traces_only != (args.report is None):
        parser.error("supply a stack report unless using --traces-only")
    if not args.traces_only:
        check_stacks(read(args.report), args.directory)
        print("18 stack and interrupt cases verified")
    if not args.stacks_only:
        check_traces(args.directory)
        print("two USB timelines and six matched Thumb replay pairs verified")
