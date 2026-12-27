# SPDX-License-Identifier: MIT
"""Check completeness and consistency without treating host time as a budget."""
import argparse
from collections import Counter
from pathlib import Path

from profile_events import EVENT_LIMIT, MODULUS, START_EVENTS, ServiceTimes
from profile_report import read, validate
from stack_profile import interrupt_budget


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_service(service, retained, expected):
    """All synchronous IRQ calls must have one matching publication and return."""
    require(retained.keys() <= service.keys(), "missing USB endpoint")
    count = 0
    for ep, entry in service.items():
        require(ep in {str(i) for i in range(16)}, "USB endpoint")
        visible = retained.get(ep, {"samples": 0})
        n = entry["samples"]
        require(type(n) is int and n >= max(1, visible["samples"]), "USB sample count")
        count += n
        for key in ("handler", "service", "combined"):
            stats = entry[key]
            low, high, total = stats["minimum"], stats["maximum"], stats["total"]
            require(all(type(v) is int for v in (low, high, total)) and 0 <= low <= high,
                    "USB service range")
            known = visible.get(key, {"minimum": high, "maximum": low, "total": 0})
            remaining = n - visible["samples"]
            require(low <= known["minimum"] and high >= known["maximum"]
                    and low * remaining <= total - known["total"] <= high * remaining
                    and low * (n - 1) + high <= total <= high * (n - 1) + low,
                    "USB service totals")
            if not remaining:
                require(stats == known, "USB retained service mismatch")
        require(entry["combined"]["total"] == entry["handler"]["total"] + entry["service"]["total"],
                "USB combined total")
    require(count == expected, "incomplete USB service coverage")


def check_usb(row, *, legacy=False):
    events, counts = row["events"], row["counts"]
    require(row["source"] == "thumb-instructions" and row["host_time"] is None, "USB clock source")
    total = sum(counts.values())
    require(row["bits"] == 32 and 0 < len(events) == min(total, EVENT_LIMIT), "USB window size")
    retained = Counter(event["kind"] for event in events)
    require(all(0 < count and retained[kind] <= count for kind, count in counts.items())
            and retained.keys() <= counts.keys(), "USB event totals")
    require(all(counts[key] > 0 for key in ("attach", "setup", "bot", "irq", "published", "foreground"))
            and counts["bus-reset"] >= 2 and counts["published"] == counts["irq"], "USB coverage")
    observed = ServiceTimes()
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
        observed.observe(event)
        sequence, clock = event["sequence"], now
    require(sequence - len(events) == row["lost"], "USB loss accounting")
    if legacy:
        require("build" not in row and "service" not in row, "expected legacy USB evidence")
        return observed.endpoints
    check_service(row["service"], observed.endpoints, counts["irq"])
    return row["service"]


def check_paths(row):
    paths = row["paths"]
    omitted = row["unattributed"]
    require(type(omitted) is int and 0 <= omitted and 0 < len(paths) <= 2048, "path count")
    require(bool(omitted) == ("path-limit" in row["flags"]), "path truncation")
    children = Counter()
    total = omitted
    for i, path in enumerate(paths):
        parent = path["parent"]
        require(parent is None or type(parent) is int and 0 <= parent < i, "path order")
        kind, site = path["kind"], path["site"]
        require(kind in ("root", "call", "unresolved") and
                (kind != "root" or parent is None) and
                (parent is not None and type(site) is int if kind == "call" else site is None),
                "call edge")
        require(all(type(path[k]) is int and path[k] > 0 for k in ("entries", "exclusive", "inclusive"))
                and path["entries"] <= path["exclusive"], "path counts")
        children[parent] += path["inclusive"]
        total += path["exclusive"]
    require(total == row["instructions"], "exclusive cost")
    require(len(row["regions"]) <= 16, "region count")
    for region in row["regions"]:
        size, stride = region["size"], region["stride"]
        require(0 < size <= 4096 and stride == (size + 63) // 64, "region bounds")
        modes = {"read", "write"} if row["memory_access"] == "both" else {row["memory_access"]}
        require(region["bins"].keys() == modes, "region access modes")
        for mode, bins in region["bins"].items():
            require(len(bins) == (size + stride - 1) // stride and
                    all(type(v) is int and v >= 0 for v in bins), "region bins")
            seen = sum(t["bytes"] for t in row["traffic"]
                       if t["region"] == region["name"] and t["access"] == mode)
            require(sum(bins) == seen or "truncated" in row["flags"] and sum(bins) >= seen,
                    "memory accounting")
    for i, path in enumerate(paths):
        missing = path["inclusive"] - path["exclusive"] - children[i]
        require(0 <= missing <= omitted, "inclusive cost")


def check_pair(row, build, operation):
    require((row["status"], row["build"], row["operation"]) == ("matched", build, operation),
            "unmatched or misidentified replay")
    if "paths" in row:
        check_paths(row)
    phases = row["phases"]
    require(phases.keys() <= {"compute", "flash_busy", "watchdog"}
            and all(type(value) is int and value > 0 for value in phases.values())
            and row["instructions"] == sum(phases.values()) > 0, "missing instruction attribution")
    require(row["model_writes"] > 0 and row["model_flash_us"] > 0, "missing modeled work")
    require(row["watchdog_wait_units"] > 0 if operation == "watchdog"
            else row["watchdog_wait_units"] == 0, "terminal watchdog wait")
    require(row["functions"] and row["blocks"] and row["traffic"], "missing hot path evidence")


def check_stacks(report, directory):
    return check_models(validate(report), directory)


def check_models(metrics, directory):
    models = {}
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
        models[case] = irq
    return models


def check_traces(directory, *, legacy=False):
    results = {}
    for build in ("prod", "debug"):
        timeline = read(directory / f"{build}-usb.json")
        if not legacy:
            require(timeline.get("build") == build, "USB build identity")
        service = check_usb(timeline, legacy=legacy)
        pairs = {}
        for operation in ("critical", "routine", "watchdog"):
            pair = read(directory / f"{build}-{operation}.json")
            check_pair(pair, build, operation)
            pairs[operation] = pair
        results[build] = timeline, service, pairs
    return results


def check(report, directory):
    check_stacks(report, directory)
    check_traces(directory)


def stack_summary(models):
    yield "Stack bytes | actual hardware IRQ peak unknown"
    for build in ("prod", "debug"):
        rows = [m for m in models.values() if m["build"] == build]
        worst = max(rows, key=lambda m: m["thread_peak"])
        yield (f"{build} highest thread use {worst['thread_peak']}/{worst['thread_limit']} "
               f"({worst['protocol']})")
        nested = [m["models"][-1] for m in rows if m["models"]]
        if nested:
            yield (f"  Two-deep model, minimum free thread {min(m['thread_free'] for m in nested)}, "
                   f"IRQ {min(m['irq_free'] for m in nested)} across {len(nested)}/{len(rows)} cases")
        else:
            yield "  Two-deep model unavailable"


def trace_summary(results):
    yield "USB and journal costs in Thumb instructions | no measured hardware time"
    for build, (usb, endpoints, pairs) in results.items():
        samples = sum(m["samples"] for m in endpoints.values())
        scope = "full replay" if "service" in usb else "retained window only, build inferred from filename"
        yield (f"{build} USB {samples}/{usb['counts']['irq']} IRQ sequences ({scope}), "
               f"{usb['lost']} raw events omitted")
        yield "  EP   count   IRQ max   service max   combined max   combined mean"
        for ep in sorted(endpoints, key=int):
            entry = endpoints[ep]
            count = entry["samples"]
            combined = entry["combined"]
            yield (f"  {ep:>2} {count:7} {entry['handler']['maximum']:9} {entry['service']['maximum']:13}"
                   f" {combined['maximum']:14} {combined['total'] / count:15.1f}")
        for name, pair in pairs.items():
            phases = pair["phases"]
            yield (f"  {name} {pair['instructions']:,} total, {phases.get('compute', 0):,} compute, "
                   f"{phases.get('flash_busy', 0):,} flash busy, {phases.get('watchdog', 0):,} watchdog")
            yield "    Trace flags " + (", ".join(map(ascii, pair["flags"])) or "none")
            for fn in sorted(pair["functions"], key=lambda f: -f["exclusive"])[:3]:
                share = fn["exclusive"] / pair["instructions"]
                yield f"    {share:6.1%} exclusive  {ascii(fn['symbol'])}"
                if "OUTLINED_FUNCTION" in fn["symbol"]:
                    callers = Counter()
                    for path in pair.get("paths", []):
                        if path["symbol"] == fn["symbol"]:
                            parent = pair["paths"][path["parent"]] if path["kind"] == "call" else None
                            callers[parent["symbol"] if parent else "unresolved"] += path["exclusive"]
                    for caller, cost in callers.most_common(3):
                        yield f"      {cost:,} via {ascii(caller)}"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--stacks-only", action="store_true")
    mode.add_argument("--traces-only", action="store_true")
    parser.add_argument("--summary", action="store_true", help="print a human-readable cost summary")
    parser.add_argument("--legacy-traces", action="store_true",
                        help="read pre-summary USB traces with retained-window coverage only")
    parser.add_argument("report", type=Path, nargs="?")
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    if args.traces_only != (args.report is None):
        parser.error("supply a stack report unless using --traces-only")
    if args.legacy_traces and args.stacks_only:
        parser.error("legacy mode applies only to traces")
    if not args.traces_only:
        models = check_stacks(read(args.report), args.directory)
        print("18 stack and interrupt cases verified")
    if not args.stacks_only:
        results = check_traces(args.directory, legacy=args.legacy_traces)
        if args.legacy_traces:
            print("Legacy USB traces. Only retained sequences are available.")
        print("two USB timelines and six matched Thumb replay pairs verified")
    if args.summary:
        if not args.traces_only:
            print(*stack_summary(models), sep="\n")
        if not args.stacks_only:
            print(*trace_summary(results), sep="\n")
