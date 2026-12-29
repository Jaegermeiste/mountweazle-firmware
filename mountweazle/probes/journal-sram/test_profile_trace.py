# SPDX-License-Identifier: MIT
"""Synthetic Thumb caller, controlled RAM traffic and failing replay pairs."""
from pathlib import Path
import json
import tempfile
import unittest

import unicorn as uc
from unicorn import arm_const as arm

from profile_evidence import check_pair, check_paths, check_traces, check_usb, stack_summary, trace_summary
from profile_hook_check import diagnose
from profile_view import render
from profile_events import EVENT_LIMIT, MODULUS, Timeline
from profile_trace import CONTEXT, Divergence, Symbols, Trace, paired
from stack_profile import IRQ_BYTES, THREAD_BYTES, interrupt_budget

CODE = 0x1000
RAM = 0x2000
STOP = CODE + 256
# push {lr}, bl leaf, adds r0,#1, pop {pc}, nop
# leaf: movs r1,#7, str r1,[r0], ldr r0,[r0], bx lr
IMAGE = bytes.fromhex("00b5 00f003f8 0130 00bd 00bf 0721 0160 0068 7047")
TABLE = Symbols("1000 000a T root\n100c 0008 t leaf")
SECRET = b"PRIVATE-TEST-PAYLOAD"


class Replay(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.change = None

    def test_standalone_traces_require_both_builds_and_all_pairs(self):
        timeline = Timeline()
        for kind in ("attach", "bus-reset", "bus-reset", "irq", "published", "foreground", "setup", "bot"):
            timeline.emit(kind, 8, endpoint=0)
        for build in ("prod", "debug"):
            timeline.save(self.folder, build)
            for operation in ("critical", "routine", "watchdog"):
                pair = dict(status="matched", build=build, operation=operation, instructions=2,
                            phases={"compute": 2}, model_writes=1, model_flash_us=250,
                            watchdog_wait_units=int(operation == "watchdog"),
                            flags=["partial"], functions=[dict(symbol="worker", exclusive=1)],
                            blocks=[1], traffic=[1])
                path = self.folder / f"{build}-{operation}.json"
                path.write_text(json.dumps(pair))
        summary = list(trace_summary(check_traces(self.folder)))
        self.assertTrue(any("1/1 IRQ sequences (full replay)" in line for line in summary))
        self.assertTrue(any("50.0% exclusive" in line for line in summary))
        self.assertTrue(any("partial" in line for line in summary))
        for path in self.folder.glob("*.json"):
            with self.subTest(missing=path.name):
                data = path.read_bytes()
                path.unlink()
                with self.assertRaises(FileNotFoundError):
                    check_traces(self.folder)
                path.write_bytes(data)

        path = self.folder / "prod-usb.json"
        path.write_bytes((self.folder / "debug-usb.json").read_bytes())
        with self.assertRaisesRegex(ValueError, "build identity"):
            check_traces(self.folder)
        for build in ("prod", "debug"):
            path = self.folder / f"{build}-usb.json"
            data = json.loads(path.read_text())
            del data["build"], data["service"]
            path.write_text(json.dumps(data))
        with self.assertRaises(ValueError):
            check_traces(self.folder)
        summary = list(trace_summary(check_traces(self.folder, legacy=True)))
        self.assertTrue(any("retained window only" in line for line in summary))

    def run_pair(self):
        def trial(sample):
            cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
            cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
            cpu.mem_map(CODE, 4096)
            cpu.mem_map(RAM, 4096)
            cpu.mem_write(CODE, IMAGE)
            cpu.mem_write(RAM + 32, SECRET)
            cpu.reg_write(arm.UC_ARM_REG_R0, RAM)
            cpu.reg_write(arm.UC_ARM_REG_SP, RAM + 4096)
            cpu.reg_write(arm.UC_ARM_REG_LR, STOP | 1)
            if sample.trace and self.change == "invalid":
                cpu.mem_write(CODE + 12, b"\x00\xde")
            sample.execute(cpu, CODE, STOP, 32, (("buffer", RAM, 4),))
            self.assertEqual(sample.pc, STOP)
            self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_R0), 8)
            sample.finish(cpu, cpu.mem_read(RAM, 128), (True,))
            if sample.trace and self.change:
                sample.state[self.change] = SECRET

        return paired(self.folder, "test", "tree", TABLE, trial)

    def test_known_costs(self):
        result = self.run_pair()
        self.assertEqual(result["status"], "matched")
        self.assertEqual(result["flags"], [])
        self.assertEqual(result["instructions"], 8)
        self.assertEqual(result["phases"], {"compute": 8})
        self.assertEqual(result["block_visits"], 3)
        check_paths(result)
        self.assertEqual(result["regions"][0]["bins"], {"read": [1] * 4, "write": [1] * 4})
        result["regions"][0]["bins"]["read"][0] = 2
        with self.assertRaisesRegex(ValueError, "memory accounting"):
            check_paths(result)
        self.assertEqual(result["functions"], [
            dict(symbol="root", exclusive=4, inclusive=8, calls=1),
            dict(symbol="leaf", exclusive=4, inclusive=4, calls=1)])
        self.assertEqual(result["traffic"], [
            dict(symbol="leaf", region="buffer", access=action, bytes=4)
            for action in ("write", "read")])

    def failure(self):
        text = (self.folder / "test-tree.json").read_text()
        self.assertNotIn(SECRET.decode(), text)
        self.assertNotIn(SECRET.hex(), text)
        row = json.loads(text)
        self.assertIn("partial", row["flags"])
        self.assertLessEqual(len(row["recent"]), CONTEXT)
        return row

    def test_differences_never_serialize_guest_data(self):
        for field in ("output", "registers", "effects", "writes", "store", "memory"):
            self.change = field
            with self.assertRaises(Divergence):
                self.run_pair()
            self.assertEqual(self.failure()["field"], field)

    def test_model_stop_is_not_an_observed_instruction(self):
        cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
        cpu.mem_map(CODE, 4096)
        cpu.mem_write(CODE, b"\x00\xbf" * 3)
        trace = Trace(TABLE)

        def model(machine, pc, size, data):
            if pc == CODE + 2:
                trace.current_phase = "watchdog"
                machine.emu_stop()

        cpu.hook_add(uc.UC_HOOK_CODE, model)
        trace.install(cpu, (), "both")
        cpu.emu_start(CODE | 1, STOP, count=3)
        self.assertEqual(trace.report(False)["phases"], {"compute": 1})

    def test_invalid_instruction(self):
        self.change = "invalid"
        with self.assertRaises(uc.UcError):
            self.run_pair()
        row = self.failure()
        self.assertEqual(row["terminal_pc"], CODE + 12)
        self.assertEqual(row["status"], "trace-failed")
        self.assertIn(CODE, row["recent"])

    def test_outlined_helper_keeps_both_sites_and_recursive_calls(self):
        trace = Trace(TABLE)
        for pc, start, symbol, following in [
            (10, 10, "caller", 14), (40, 40, "helper", None),
            (14, 10, "caller", 18), (40, 40, "helper", 44),
            (40, 40, "helper", None), (44, 40, "helper", None),
            (18, 10, "caller", None),
        ]:
            trace.visit(pc, start, symbol, following)
        row = trace.report(True)
        check_paths(row)
        paths = row["paths"]
        self.assertEqual([(p["parent"], p["site"], p["exclusive"], p["inclusive"]) for p in paths],
                         [(None, None, 3, 7), (0, 10, 1, 1), (0, 14, 2, 3), (2, 40, 1, 1)])

        paths[1]["parent"] = 1
        with self.assertRaisesRegex(ValueError, "path order"):
            check_paths(row)

    def test_it_diagnostic_preserves_unobserved_control(self):
        rows = diagnose()["cases"]
        self.assertEqual(len(rows), 8)
        for case, row in rows.items():
            if case not in ("conditional-read", "conditional-both"):
                self.assertTrue(row["matched"], case)
            self.assertEqual(row["matched"], not (row["it_changed"] or row["other_changed"]))

    def test_template_embeds_symbols_as_data(self):
        symbol = "</script><script>alert(1)</script>"
        page = render(dict(symbol=symbol))
        self.assertNotIn(symbol, page)
        self.assertNotIn("PROFILE_JSON", page)
        self.assertIn(r"\u003c/script>", page)

    def test_path_limit_keeps_exclusive_cost(self):
        from profile_trace import MAX_PATHS
        trace = Trace(TABLE)
        for pc in range(MAX_PATHS + 3):
            trace.visit(pc, pc, "jump", None)
        row = trace.report(True)
        check_paths(row)
        self.assertEqual(len(row["paths"]), MAX_PATHS)
        self.assertEqual(row["unattributed"], 3)
        self.assertIn("path-limit", row["flags"])

    def test_missing_symbols_and_unlinked_transfer(self):
        trace = Trace(TABLE)
        for address in (CODE, CODE + 12, CODE + 22):
            trace.visit(address, *TABLE.lookup(address), None)
        self.assertEqual(trace.report(False)["flags"],
                         ["partial", "tail-or-unresolved", "unknown-symbol"])


class Interrupts(unittest.TestCase):
    def test_frame_ownership_and_nested_limits(self):
        first = interrupt_budget(100, [24])
        self.assertEqual((first["thread_bytes"], first["irq_bytes"]), (136, 24))
        nested = interrupt_budget(100, [24, 40])
        self.assertEqual((nested["thread_bytes"], nested["irq_bytes"]), (136, 100))
        edge = interrupt_budget(THREAD_BYTES - 32, [IRQ_BYTES - 32, 0], alignment=0)
        self.assertEqual((edge["thread_free"], edge["irq_free"]), (0, 0))
        for thread, handlers in ((THREAD_BYTES - 32, [0]), (0, [IRQ_BYTES - 32, 0]),
                                 (0, [-4]), (0, [1]), (0, [])):
            with self.assertRaises(ValueError):
                interrupt_budget(thread, handlers)

    def test_nested_thumb_bodies_restore_interrupted_stack(self):
        # The host inserts basic exception frames. Unicorn executes the
        # three routine bodies, without pretending to dispatch the NVIC.
        cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
        cpu.mem_map(CODE, 4096)
        cpu.mem_map(RAM, 8192)
        cpu.mem_write(CODE, bytes.fromhex("0fb4 0fbc"))  # push and pop r0-r3
        thread, irq = RAM + 8192, RAM + 2048
        guards = (thread - THREAD_BYTES - 64, irq - IRQ_BYTES - 64)
        for guard in guards:
            cpu.mem_write(guard, b"G" * 64)

        def body(sp, offset):
            cpu.reg_write(arm.UC_ARM_REG_SP, sp)
            cpu.emu_start((CODE + offset) | 1, CODE + offset + 2, count=1)
            return cpu.reg_read(arm.UC_ARM_REG_SP)

        def stack_frame(sp):
            cpu.mem_write(sp - 32, b"F" * 32)
            return sp - 32

        foreground = stack_frame(body(thread, 0))
        interrupted = stack_frame(body(irq, 0))
        nested = body(interrupted, 0)
        model = interrupt_budget(16, [16, 16], alignment=0)
        self.assertEqual(thread - foreground, model["thread_bytes"])
        self.assertEqual(irq - nested, model["irq_bytes"])
        self.assertEqual(body(nested, 2), interrupted)
        for frame in (interrupted, foreground):
            self.assertEqual(cpu.mem_read(frame, 32), b"F" * 32)
        self.assertEqual(body(interrupted + 32, 2), irq)
        self.assertEqual(body(foreground + 32, 2), thread)
        for guard in guards:
            self.assertEqual(cpu.mem_read(guard, 64), b"G" * 64)

    def test_missing_or_inconsistent_evidence_stops_review(self):
        timeline = Timeline()
        for kind in ("attach", "bus-reset", "bus-reset", "irq", "published", "foreground", "setup", "bot"):
            timeline.emit(kind, 8, endpoint=0)
        row = timeline.report()
        check_usb(row)
        with self.assertRaisesRegex(ValueError, "window"):
            check_usb({**row, "events": row["events"][:-1]})
        for _ in range(EVENT_LIMIT):
            timeline.emit("bot", 1, endpoint=4)
        check_usb(timeline.report())
        row["events"][2]["sequence"] -= 1
        with self.assertRaisesRegex(ValueError, "sequence"):
            check_usb(row)
        pair = dict(status="matched", build="debug", operation="watchdog", instructions=3,
                    phases={"compute": 2, "watchdog": 1}, model_writes=3, model_flash_us=250,
                    watchdog_wait_units=128, functions=[1], blocks=[1], traffic=[1])
        check_pair(pair, "debug", "watchdog")
        for key, value in (("instructions", 4), ("status", "divergence"),
                           ("phases", {"compute": 4, "watchdog": -1}),
                           ("watchdog_wait_units", 0), ("traffic", [])):
            with self.assertRaises(ValueError):
                check_pair({**pair, key: value}, "debug", "watchdog")

    def test_unobserved_interrupts_are_unknown(self):
        rows = {build: dict(build=build, thread_peak=96, thread_limit=4096,
                            protocol="test", models=[]) for build in ("prod", "debug")}
        lines = list(stack_summary(rows))
        self.assertIn("hardware IRQ peak unknown", lines[0])
        self.assertEqual(lines.count("  Two-deep model unavailable"), 2)

    def test_service_summary_survives_eviction_and_wrap(self):
        timeline = Timeline()
        for kind in ("attach", "bus-reset", "bus-reset", "setup", "bot"):
            timeline.emit(kind)
        timeline.advance(MODULUS - 1)
        for i in range(EVENT_LIMIT):
            timeline.emit("irq", endpoint=3)
            timeline.emit("published", 2, endpoint=3)
            timeline.emit("foreground", 1000 if i == 80 else 7, endpoint=3)
        row = timeline.report()
        check_usb(row)
        self.assertEqual(row["service"]["3"]["combined"],
                         dict(minimum=9, maximum=1002, total=9 * EVENT_LIMIT + 993))
        row["service"]["3"]["combined"]["total"] += 1
        with self.assertRaises(ValueError):
            check_usb(row)

    def test_no_inferred_service_across_loss_reset_or_endpoint_change(self):
        for failure in ("loss", "reset", "endpoint"):
            timeline = Timeline()
            timeline.emit("irq", endpoint=1)
            timeline.emit("published", 1, endpoint=1)
            if failure == "reset":
                timeline.emit("bus-reset")
            timeline.emit("foreground", 4, endpoint=2 if failure == "endpoint" else 1,
                          missed=int(failure == "loss"))
            self.assertEqual(timeline.report()["service"], {})

    def test_attach_repeated_reset_and_delayed_service(self):
        timeline = Timeline()
        timeline.emit("bus-reset", MODULUS - 10)
        timeline.emit("bus-reset", 2)
        timeline.emit("setup", 1, endpoint=0, setup=[128, 6])
        timeline.emit("irq", 3, endpoint=0)
        timeline.emit("published", 3, endpoint=0)
        timeline.emit("foreground", 50, endpoint=0, missed=2)
        row = timeline.report()
        self.assertIsNone(row["host_time"])
        self.assertEqual(row["lost"], 2)
        self.assertEqual(row["counts"]["bus-reset"], 2)
        last = row["events"][-1]
        self.assertEqual((last["sequence"], last["counter"], last["wrap"]), (8, 49, 1))
        for _ in range(EVENT_LIMIT):
            timeline.emit("bot", 1, endpoint=4)
        self.assertEqual(len(timeline.report()["events"]), EVENT_LIMIT)
        self.assertEqual(timeline.report()["events"][:6], row["events"])
        self.assertEqual(timeline.lost, 8)
        with self.assertRaises(ValueError):
            timeline.emit("irq", MODULUS)


if __name__ == "__main__":
    unittest.main()
