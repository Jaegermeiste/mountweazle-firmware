# SPDX-License-Identifier: MIT
"""Execute the detached store entry on the linked Thumb image, with synthetic NOR only."""
import struct
import zlib

import unicorn as uc
from unicorn import arm_const as arm

from emulate_busy import (AHB, APB, CLKINT, MONITOR, PWC, PWC_CLOCK, supply, BUSY, DIV, DONE, JOURNAL, PROGRAM, PROTECT, RELOAD, RESET,
                          SETTINGS, TICK, VTOR, WDT, WDT_RESET)
from emulate_busy import CFG, CLOCK_144, CRM, FALLING, INTEN, MISC2, PENDING, RISING, WARNING
from emulate_store import MAILBOX, NOR, PAGE, SCSI, UFI, committed, prepare, start

# Only the relocated register page is mapped. The sector selector still
# carries the bank-1 address that would identify the appropriate record.
BANK = 0x60020000
KEY, STATUS, CTRL, ADDR = BANK + 4, BANK + 12, BANK + 16, BANK + 20
USD, EPPS = BANK + 28, BANK + 32
REVISION, EXTENDED, DEBUG, OWNED = (BANK + 0x100 + i * 4 for i in range(4))
SOFTWARE = 1 << 28
# Separate, read-only startup owner. Do not restore it with retained RAM.
OFFER = BANK + 4096
PLAN = OFFER + 16
SELECTOR = OFFER + 12
STORE = 0x08024800
UNLOCK_DRIFT = ("unlock-page", "unlock-density", "unlock-protection", "unlock-owner")
# One invalid observation at a time. Leave the main flash controller unmapped.
REFUSED = {
    "reset": (RESET, SOFTWARE | WDT_RESET), "window-reset": (RESET, SOFTWARE | (1 << 30)),
    "stock-reset": (RESET, 0x0C000000), "stock-clock": (CFG, 0xA869E40A),
    "other-boot": (OFFER + 4, 3), "missing-boot": (OFFER + 4, 0),
    "attached": (OFFER + 8, 6), "dma-active": (OFFER + 8, 5), "flux-active": (OFFER + 8, 3),
    "guard": (SELECTOR, STORE - PAGE), "other-slot": (SELECTOR, STORE),
    "misaligned": (SELECTOR, STORE + PAGE + 1), "past-end": (SELECTOR, STORE + 55 * PAGE),
    "wrapped-index": (PLAN, 0x200001),  # Same selector if multiplied in u32 first.
    "cold": (RESET, 1 << 27), "unknown-reset": (RESET, 0),
    "auto-wdt": (USD, 0), "fap": (USD, 6), "usd-error": (USD, 5),
    "protected": (EPPS, 0x7FFFFFFF), "mask": (REVISION, 0),
    "sram": (EXTENDED, 0xFF), "paused": (DEBUG, 1 << 8), "owned": (OWNED, 1),
    "mixed": (RESET, SOFTWARE | (1 << 26)), "bad-inverse": (EXTENDED, 0xFE),
    "dma": (AHB, 1), "dma2": (AHB, 2), "usb": (APB, PWC_CLOCK | (1 << 23)),
    "pll-216": (CFG, CLOCK_144 ^ (11 << 18)),  # x18 -> x27
    "no-pll": (CRM, 0x00030000), "bypass": (CRM, 0x03070000),
    "ahb-div": (CFG, CLOCK_144 | 128), "apb-div": (CFG, CLOCK_144 ^ 1024),
    "wrong-source": (CFG, CLOCK_144 ^ 4), "auto-step": (MISC2, 0x30),
    "masked": (INTEN, 0), "no-rise": (RISING, 0), "no-fall": (FALLING, 0),
    "pending": (PENDING, WARNING),
    "low": (MONITOR, 4), "clock-fail": (CLKINT, 128), "no-pwc": (APB, 0),
    "no-pvm": (PWC, 0), "wrong-level": (PWC, 0xd0),
    "divider": (DIV, 2), "sync": (WDT + 12, 1), "reload": (RELOAD, 1),
}
PLAN_FIELDS = ("missing-plan", "missing-command", "different-boot", "different-page",
               "different-generation", "different-expected", "different-length")
PLAN_REFUSALS = PLAN_FIELDS + ("different-data", "same-region", "oversized", "journal-data")
ADMISSION_FAULTS = ("usb", "dma", "dma2", "low", "clock-fail", "no-pwc", "no-pvm", "wrong-level",
                    "pll-216", "pending")
BUSY_WARNINGS = ("pulse", "held")
WARNINGS = BUSY_WARNINGS + ("edge", "verify-warning", "exit-warning")
LOCK = 0x80
AIRCR = VTOR + 4
RESET_REQUEST = 0x05FA0004
WORD = struct.Struct("<I")


# Command -> first store page, page count, event kind. Independent of the
# linked destination scan so a wrong pool or generation cannot self-validate.
RINGS = {3: (8, 4, 3), 4: (12, 41, 2)}
MAX_GENERATION = 0xFFFFFFFF
PROVISION = 5
INITIAL = SETTINGS | 32
RECOVER_FIRST = 6
RECOVERY = SETTINGS | 64


def journal_page(kind, generation, boot_id, sequence=1):
    event = struct.pack("<HIIQ", kind, boot_id, sequence, 0)
    body = b"MWEV" + committed(event, generation)[4:-6]
    return body + struct.pack("<IH", zlib.crc32(body), 0)


def interrupted_destinations(snapshots, command):
    """Model damage confined to the selected page. Never disturb its siblings."""
    start = PAGE * (RINGS[command][0] if command in RINGS else 1)
    before, mailbox = snapshots[command, "before-clear"]
    end = start + PAGE
    old = before[start:end]
    new = snapshots[command, "committed"][0][start:end]
    assert old[-2:] == new[-2:] == bytes(2) and old != new
    # A partial erase can leave a valid-looking stamp. A partial program
    # can leave a torn body pair or just one unprogrammed marker bit.
    erased = bytes(value | 0x55 for value in old[:-2]) + old[-2:]
    body = new[:2] + bytes(value | 0x55 for value in new[2:4]) + b"\xff" * (PAGE - 4)
    marker = new[:-2] + b"\x01\x00"
    for damaged in (erased, body, marker):
        assert damaged not in (old, new)
        yield before[:start] + damaged + before[end:], mailbox


def check_history(pages, command, point):
    """Check both rings after refusing a stale mailbox and before a new offer."""
    for pool, (first, count, kind) in RINGS.items():
        for slot in range(count):
            offset = (first + slot) * PAGE
            expected = journal_page(kind, slot + 1, 1, slot + 1)
            if pool == command and slot == 0:
                if point in ("erased", "partial"):
                    prefix = b"MW" if point == "partial" else b""
                    expected = prefix.ljust(PAGE, b"\xff")
                elif point == "committed":
                    expected = journal_page(kind, count + 1, 2)
            assert pages[offset:offset + PAGE] == expected, (command, point, pool, slot)


def verify_history_limits(trial, command, baseline):
    """Vary only the selected ring. Each attempt receives fresh authorization."""
    first, count, kind = RINGS[command]
    begin, end = first * PAGE, (first + count) * PAGE

    def with_ring(records):
        ring = b"".join(records)
        assert len(ring) == count * PAGE
        return baseline[:begin] + ring + baseline[end:]

    # Keep each page individually valid. Put the conflict at the very end
    # so accepting an early prefix would overwrite otherwise sound history.
    prefix = baseline[begin:end - PAGE]
    for name, last in (
        ("duplicate", prefix[:PAGE]),
        ("conflicting-copy", journal_page(kind, 1, 2)),
        ("wrong-slot", journal_page(kind, count + 1, 1)),
        # Congruent modulo count, but two epochs cannot coexist in one ring.
        ("stale-epoch", journal_page(kind, count * 2, 1)),
    ):
        refused = trial(command, "history", resume=(with_ring([prefix, last]), name))
        if name == "stale-epoch":
            damaged = refused

    # No committed record and no blank slot. Preserve the torn evidence.
    torn = b"MW".ljust(PAGE, b"\xff")
    trial(command, "history", resume=(with_ring([torn] * count), "torn"))

    # Slot zero holds MAX-1. Slot one is oldest and must receive MAX.
    # Use the actual resulting NOR on the following boot to test overflow.
    generations = [MAX_GENERATION - 1, *range(MAX_GENERATION - count, MAX_GENERATION - 1)]
    pages = with_ring(journal_page(kind, number, 1, slot + 1)
                      for slot, number in enumerate(generations))
    final = trial(command, resume=(pages, "last-generation"))
    exhausted = trial(command, "history", resume=(final, "exhausted"))
    return (("stale-epoch", damaged), ("exhausted", exhausted))


def shared_history(trial, archive):
    """Carry one 55-page store across detached writes and fresh foreground boots."""
    pages = b"\xff" * (MAILBOX - NOR)

    def issue(command, boot, slot, generation, payload=b"", fault=""):
        nonlocal pages
        pages = trial(command, fault, resume=(pages, "shared"),
                      intent=(boot, slot, generation, payload))

    issue(PROVISION, 1, 0, 1, SCSI)
    yield pages, False, (1, SCSI)
    issue(3, 2, 8, 1)
    issue(2, 3, 1, 2, UFI)
    issue(4, 4, 12, 1)
    yield pages, False, (2, UFI)

    # Archive a retained report in the next critical slot. Use the actual
    # foreground readback as the starting point for the rollback attempt.
    pages = archive(pages)
    issue(2, 6, 0, 3, SCSI, fault="marker")
    assert pages[:PAGE] == committed(SCSI, 3)[:-2] + b"\xff\xff"
    yield pages, True, (2, UFI)

    # A watchdog restart may read but cannot authorize another operation.
    # Supply an independent offer only on a subsequent clean boot.
    trial(2, "reset-history", reset_flags=WDT_RESET, resume=(pages, "shared"),
          intent=(7, 0, 3, SCSI))
    issue(2, 8, 0, 3, SCSI)
    issue(3, 9, 10, 3)
    issue(4, 10, 13, 2)
    yield pages, False, (3, SCSI)
    print("Shared store: install, both rings, archive, failed marker and rollback passed")


def verify_maintenance(image, linked, profile, siblings, diagnostics=None, *, archive, pairs_only=False):
    """Run each case on a fresh CPU. The caller reboots the returned pages."""
    base = linked["vector_table"]
    ram = 0x20000000
    window = linked["_journal_start"]
    size = linked["_journal_end"] - window
    source = linked["_journal_load"] - base
    top = linked["_thread_stacktop"]

    plan = linked["mw_boot_plan"]
    assert linked["_sbss"] <= plan <= linked["_ebss"] - (20 + PAGE)
    latch = linked["attempted"]
    assert linked["_sbss"] <= latch <= linked["_ebss"] - 4
    snapshots = {}
    final_launch = {}

    operations = {2: "replace", 3: "critical", 4: "routine",
                  PROVISION: "install", RECOVER_FIRST: "recover-first"}
    checked_plans = []

    def trial(command, fault="", grant=None, mhz=144, rotated=False, retained=None, resume=None,
              gate=None, inject_after=0, reset_flags=SOFTWARE, sample=None, intent=None, startup_page=None):
        cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
        cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
        cpu.mem_map(base, 128 * 1024, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
        cpu.mem_write(base, image)
        cpu.mem_map(ram, 32768)
        cpu.mem_write(window, image[source:source + size])
        cpu.mem_write(linked["_sdat"], image[linked["_ldat"] - base:])
        buffers = linked["mw_split_buffers"]
        cpu.mem_map(buffers, linked["mw_upper_end"] - buffers)
        for register in (STATUS, RESET, VTOR, WDT):
            cpu.mem_map(register & ~4095, 4096)
        # Unicorn cannot change page permissions inside a live write hook.
        # Allow host corruption only in these two trials. Trap guest stores.
        corrupt_offer = fault in ("unlock-page", "unlock-owner")
        cpu.mem_map(OFFER, 4096, uc.UC_PROT_READ | (uc.UC_PROT_WRITE if corrupt_offer else 0))

        def forbid_publication(*_):
            raise AssertionError("firmware wrote the independent startup offer")

        if corrupt_offer:
            cpu.hook_add(uc.UC_HOOK_MEM_WRITE, forbid_publication, begin=OFFER, end=OFFER + 4095)
        supply(cpu)
        if "mw_crc_model" in linked:
            import emulate_crc
            emulate_crc.install(cpu)
        cpu.mem_write(RELOAD, WORD.pack(4095))
        cpu.mem_write(VTOR, WORD.pack(base))
        for name, number in (("sysclk_mhz", mhz), ("flash_kb", 128 if fault == "density" else 256),
                             ("at32f4_series", 0 if fault == "series" else 7),
                             ("FLASH_PAGE_SIZE", 1024 if fault == "geometry" else PAGE)):
            cpu.mem_write(linked[name], WORD.pack(number))
        cpu.mem_write(CTRL, WORD.pack(0 if fault == "lock" else LOCK))
        cpu.mem_write(TICK - 8, WORD.pack(5 if fault == "source" else 1))
        cpu.mem_write(TICK - 4, WORD.pack(0xFFFFFF))
        # A fresh CPU reconstructs DATA and zeroes BSS. Only the synthetic
        # pages and mailbox survive. Never infer an offer from their bytes.
        assert cpu.mem_read(latch, 4) == bytes(4)
        expected = 0 if fault == "stale" else 1 + int(rotated)
        if command in (PROVISION, RECOVER_FIRST):
            expected = 1 if fault == "unexpected-generation" else 0
        boot_id = 2
        advance = 0
        last_generation = False
        if retained is None:
            if resume is None and command == RECOVER_FIRST:
                start(cpu, 1, snapshots[PROVISION, "partial"][0])
            elif resume is None:
                start(cpu, 3, b"")
                settings = bytes([255]) * (2 * PAGE) if command == PROVISION else committed(SCSI, 1) * 2
                cpu.mem_write(NOR, settings)
                if rotated:
                    cpu.mem_write(NOR + PAGE, committed(SCSI, 2))
            else:
                pages, point = resume
                if point in ("blank", "uncommitted"):
                    expected = 0
                boot_id = 4 if point == "exhausted" else 3
                start(cpu, 1, pages)
                last_generation = point == "last-generation"
                advance = int(point == "committed" or last_generation)
            if grant is None:
                grant = {2: SETTINGS, 3: JOURNAL, 4: JOURNAL, PROVISION: INITIAL, RECOVER_FIRST: RECOVERY}[command]
            candidate = b"invalid" if fault == "invalid-set" else UFI
            if command in RINGS:
                candidate, expected = b"", 0
        else:
            pages, mailbox = retained
            start(cpu, 1, pages)
            cpu.mem_write(MAILBOX, mailbox)
        before = cpu.mem_read(NOR, MAILBOX - NOR)
        slot = 0 if command == PROVISION else int(not rotated)
        if command in RINGS:
            slot = RINGS[command][0] + advance
        if intent is not None:
            assert resume is not None and retained is None and not rotated
            boot_id, slot, generation, candidate = intent
            expected = 0 if command in RINGS else generation - 1
        target = NOR + PAGE * slot
        predicted = None
        if retained is None:
            # Independent producer fixture, derived from known trial history.
            # Never use a value computed by the ARM planner as authority.
            if intent is None:
                generation = expected + 1
                if command in RINGS:
                    generation = MAX_GENERATION if last_generation else RINGS[command][1] + 1 + advance
            if not fault or intent is not None:
                # Before publication, require the independent history scan to
                # agree with the scripted intent. Never learn it from readback.
                journal = command in RINGS
                payload = struct.pack("<HIIQ", RINGS[command][2], boot_id, 1, 0) if journal else candidate
                checked_slot, predicted = prepare(bytes(before), operations[command], generation,
                                                  payload, boot_id=boot_id if journal else None)
                assert checked_slot == slot, (command, checked_slot, slot)
                if fault:
                    predicted = None  # Check the failed operation separately below.
            length = PAGE + 1 if fault == "oversized" else len(candidate)
            if fault == "journal-data":
                # Even a matching grant cannot give a journal command a payload.
                candidate, length = b"x", 1
            if fault != "missing-plan":
                approved = struct.pack("<5I", slot ^ int(fault == "different-page"),
                                       generation ^ int(fault == "different-generation"),
                                       boot_id, expected, length)
                cpu.mem_write(PLAN, approved + candidate)
            if fault == "different-data":
                candidate = candidate.replace(b"ms=12", b"ms=13")
                assert candidate != UFI and len(candidate) == len(UFI)
            header = struct.pack("<5I", grant, command, boot_id + int(fault == "different-boot"),
                                 expected ^ int(fault == "different-expected"),
                                 length ^ int(fault == "different-length"))
            cpu.mem_write(MAILBOX, header + candidate)
            if fault != "missing-command":
                operation = 4 if fault == "wrong-command" else command
                cpu.mem_write(OFFER, struct.pack("<4I", operation, boot_id, 7, STORE + PAGE * slot))
        cpu.mem_write(RESET, WORD.pack(reset_flags))
        cpu.mem_write(USD, WORD.pack(0x03FFFFFC))
        cpu.mem_write(EPPS, WORD.pack(0xFFFFFFFF))
        cpu.mem_write(REVISION, struct.pack("<4I", 0x1A if rotated else 0x25, 0x01FE, 0, 0))
        if fault in REFUSED:
            register, number = REFUSED[fault]
            cpu.mem_write(register, WORD.pack(number))
        for register, value in ((arm.UC_ARM_REG_SP, top), (arm.UC_ARM_REG_LR, base | 1),
                                (arm.UC_ARM_REG_R0, NOR), (arm.UC_ARM_REG_R1, buffers),
                                (arm.UC_ARM_REG_R2, linked["mw_log_storage"]),
                                (arm.UC_ARM_REG_R3, MAILBOX)):
            cpu.reg_write(register, value)

        if startup_page is not None:
            # Exercise the compiled gate alone. An allowed page still needs
            # the independent Rust history scan before controller ownership.
            assert command in operations and fault == "page-policy"
            cpu.mem_write(PLAN, WORD.pack(startup_page))
            cpu.mem_write(SELECTOR, WORD.pack((STORE + PAGE * startup_page) & 0xFFFFFFFF))
            cpu.reg_write(arm.UC_ARM_REG_R0, MAILBOX)
            cpu.reg_write(arm.UC_ARM_REG_R1, command)
            cpu.emu_start(linked["mw_maintenance_take"] | 1, base, count=50_000)
            assert cpu.reg_read(arm.UC_ARM_REG_PC) == base
            assert cpu.mem_read(MAILBOX, 4) == bytes(4) and cpu.mem_read(latch, 4) == WORD.pack(1)
            assert cpu.mem_read(CTRL, 4) == WORD.pack(LOCK) and cpu.mem_read(KEY, 4) == bytes(4)
            assert cpu.mem_read(WDT, 4) == bytes(4) and cpu.mem_read(NOR, MAILBOX - NOR) == before
            return cpu.reg_read(arm.UC_ARM_REG_R0)

        armed = active = completed = requested = expired = False
        launches = feeds = clock = polls = 0
        instructions = 0
        trace = sample.trace if sample else None
        offset = -1
        last = -1
        checked = 0
        configured = unlocked = first_key = False
        status = DONE if fault == "flags" else 0
        tick = 2  # Cross the downcounter wrap on the very first erase.
        keys = 0
        in_fault = False
        samples = 0
        startup = 0
        previous = 0
        longest_page = 0
        profile.begin()

        def capture(point):
            # Fork from the actual compiled transaction without modifying
            # the uninterrupted control. Never snapshot an in-flight write.
            if sample or fault or rotated or mhz != 144 or resume is not None:
                return
            assert not active and (command, point) not in snapshots
            mailbox = bytes(cpu.mem_read(MAILBOX, 3 * PAGE))
            assert WORD.unpack_from(mailbox)[0] == (grant if point == "before-clear" else 0)
            if point == "committed":
                final_launch[command] = launches
            snapshots[command, point] = bytes(cpu.mem_read(NOR, MAILBOX - NOR)), mailbox

        def clear_token(machine, access, address, length, value, data):
            # Unicorn invokes a write hook before the store becomes visible.
            assert address == MAILBOX and length == 4 and value == 0
            assert machine.reg_read(arm.UC_ARM_REG_PRIMASK) == 1
            assert machine.mem_read(latch, 4) == WORD.pack(1)
            capture("before-clear")

        at_injection = None
        injected = False

        def warn(machine):
            nonlocal injected
            assert not injected
            injected = True
            # Level-only injection tests the busy poll independently of
            # edge capture. A pending-only case models a recovered rail.
            register, bits = (MONITOR, 4) if fault in BUSY_WARNINGS else (PENDING, WARNING)
            machine.mem_write(register, WORD.pack(bits))


        def redirect(machine, address, length, data):
            nonlocal at_injection
            if fault == "late-clock" and launches == inject_after:
                assert at_injection is None and feeds == launches and keys == 2 * launches
                assert machine.mem_read(CTRL, 4) == WORD.pack(LOCK)
                at_injection = machine.mem_read(NOR, MAILBOX - NOR)
                register, mask = REFUSED[gate]
                machine.mem_write(register, WORD.pack(mask))
                return
            # Corrupt ABI arguments after Rust planning, before the SRAM checks.
            if fault == "same-region":
                machine.reg_write(arm.UC_ARM_REG_R2, slot ^ 1)
            elif fault == "wrong-pool":
                machine.reg_write(arm.UC_ARM_REG_R2, {PROVISION: 1, RECOVER_FIRST: 0}.get(command, 12))
            elif fault == "overflow":
                machine.reg_write(arm.UC_ARM_REG_R2, 0xFFFFFFFF)
            elif fault == "redirect":
                machine.reg_write(arm.UC_ARM_REG_R0, target + (PAGE if command != 2 else -PAGE))
            elif fault == "late-protection":
                machine.mem_write(EPPS, bytes(4))
            elif fault == "changed-plan" and launches:
                machine.mem_write(plan, WORD.pack(0))
            elif fault == "reset-after-erase" and launches:
                machine.mem_write(RESET, WORD.pack(SOFTWARE | WDT_RESET))

        def step(machine, address, length, data):
            nonlocal clock, expired, instructions
            instructions += 1
            if trace:
                waiting = address == linked["await_watchdog"] or in_fault
                # The model can stop before the observer sees the next PC.
                # Charge the phase only in the observer's instruction hook.
                trace.current_phase = "watchdog" if waiting else "flash_busy" if active else "compute"
            profile.sample(machine.reg_read(arm.UC_ARM_REG_SP), address)
            if armed:
                assert machine.reg_read(arm.UC_ARM_REG_PRIMASK) == 1
                if active or in_fault:
                    assert window <= address < window + size
                # One pulse per 128 instructions, accelerated to one per
                # instruction during terminal waits. No wall-time inference.
                accelerated = in_fault or address == linked["await_watchdog"] or polls > 8
                if trace and accelerated:
                    trace.watchdog_units += 128
                clock += 128 if accelerated else 1
                if clock >= 128 * (65536 if configured else 16384):
                    expired = True
                    machine.emu_stop()

        def launch(machine):
            nonlocal active, launches, polls, checked
            assert configured and not active and not completed and not status and launches == feeds
            assert machine.mem_read(VTOR, 4) == WORD.pack(window)
            launches += 1
            active = True
            polls = checked = 0

        def corrupt(machine):
            if fault == "blank" and launches == 1:
                machine.mem_write(target + PAGE - 1, b"\0")
            if fault == "body" and launches == 3:
                machine.mem_write(target + offset, b"\0\0")
            if fault == "late-body" and offset == PAGE - 2:
                # Correct marker, but invalidate an earlier verified byte.
                machine.mem_write(target, bytes(1))
            if fault == "marker" and offset == PAGE - 2:
                machine.mem_write(target + offset, b"\xff\xff")

        def read(machine, access, address, length, value, data):
            nonlocal polls, active, completed, checked, status, tick, clock
            nonlocal samples, previous, longest_page
            if address == TICK:
                if not armed:
                    assert machine.mem_read(MAILBOX, 4) == bytes(4)
                    samples += 1
                    if samples == 1:
                        capture("planning")
                    if samples > 1:
                        elapsed = 1000
                        if fault == "stopped":
                            elapsed = 0
                        elif fault == "deadline":
                            elapsed = 100000 * (mhz // 8)
                        elif fault == "cumulative":
                            elapsed = 25000 * (mhz // 8)
                        elif fault == "just-inside":
                            elapsed = 100000 * (mhz // 8) - 1
                        tick = (tick - elapsed) & 0xFFFFFF
                    if 2 < samples <= {2: 2, 3: 6, 4: 43, PROVISION: 2, RECOVER_FIRST: 2}[command]:
                        longest_page = max(longest_page, instructions - previous)
                    previous = instructions
                    if samples == 3 and fault == "mid-scan":
                        machine.mem_write(APB, WORD.pack(1 << 23))
                # Model the design maximum in two samples at SYSCLK/8.
                # Charge the watchdog at the fastest specified oscillator.
                if polls in (1, 2):
                    if launches == 1:
                        duration = 550000 if fault == "erase-timeout" else 500000
                    else:
                        duration = 250 if fault == "write-timeout" else 200
                    if trace:
                        trace.delay_us += duration // 2
                    tick = (tick - duration * (mhz // 8) // 2) & 0xFFFFFF
                    clock += 128 * (duration * 60 // 2000)
                machine.mem_write(TICK, WORD.pack(tick))
                return
            if address == STATUS:
                if active:
                    polls += 1
                    if launches == inject_after:
                        if polls == 1 and fault in BUSY_WARNINGS:
                            warn(machine)
                        elif polls == 2 and fault == "pulse":
                            machine.mem_write(MONITOR, WORD.pack(0))
                    status = BUSY
                    if polls > 1 and fault != "stuck":
                        active = False
                        completed = True
                        status = DONE
                        if fault == "program" and launches == 2:
                            status = PROGRAM
                        elif fault == "protection":
                            status = PROTECT
                        corrupt(machine)
                machine.mem_write(STATUS, WORD.pack(status))
                return
            assert not active
            if completed and target <= address < target + PAGE:
                assert not status and machine.mem_read(CTRL, 4) == WORD.pack(LOCK)
                assert address == target + (0 if launches == 1 else offset) + checked
                if fault == "verify-warning" and launches == inject_after and not checked:
                    warn(machine)
                checked += length

        def write(machine, access, address, length, value, data):
            nonlocal armed, feeds, clock, requested, completed, offset, last, startup
            nonlocal configured, unlocked, first_key, status, polls, keys
            if sample:
                sample.write(address, length, value)
            if NOR <= address < MAILBOX:
                assert launches and length == 2 and not address % 2 and value != 0xFFFF
                assert target <= address <= target + PAGE - length
                assert machine.mem_read(CTRL, 4) == WORD.pack(1)
                assert machine.mem_read(address, 2) == bytes([255, 255])
                offset = address - target
                launch(machine)
                return
            assert length == 4 and machine.reg_read(arm.UC_ARM_REG_PRIMASK) == 1
            if address == VTOR:
                assert value == window and not armed
            elif address == WDT and value == 0xCCCC:
                assert not armed
                capture("before-watchdog")
                startup = instructions
                assert samples == {2: 2, 3: 7, 4: 44, PROVISION: 2, RECOVER_FIRST: 2}[command]
                armed = True
            elif address == WDT and value == 0x5555:
                assert armed and not unlocked and not configured
                unlocked = True
            elif address == DIV:
                assert unlocked and value == 2
                unlocked = False
            elif address == WDT and not configured:
                assert armed and value == 0xAAAA and machine.mem_read(DIV, 4) == WORD.pack(2)
                configured = True
                clock = 0
            elif address == KEY:
                keys += 1
                if fault == "unlock-fault" and keys == 2:
                    machine.emu_stop()
                    return
                assert configured and not active and not completed and not status
                assert machine.mem_read(CTRL, 4) == WORD.pack(LOCK)
                assert value == (0xCDEF89AB if first_key else 0x45670123)
                if first_key and fault != "unlock":
                    machine.mem_write(CTRL, bytes(4))
                    if fault == "unlock-warning" and launches == 0:
                        warn(machine)
                    if fault in UNLOCK_DRIFT:
                        register, number = {
                            "unlock-page": (SELECTOR, STORE),
                            "unlock-density": (linked["flash_kb"], 128),
                            "unlock-protection": (EPPS, 0),
                            "unlock-owner": (OFFER + 8, 3),
                        }[fault]
                        machine.mem_write(register, WORD.pack(number))
                first_key = not first_key
            elif address == ADDR:
                assert not launches and value == STORE + target - NOR
                assert machine.mem_read(CTRL, 4) == bytes(4)
            elif address == CTRL:
                if value == LOCK:
                    if fault in ("unlock", "unlock-warning") + UNLOCK_DRIFT:
                        assert keys == 2 and not (active or completed or launches or feeds)
                        return
                    if fault == "edge" and launches == inject_after:
                        warn(machine)
                    assert completed and not active
                else:
                    assert machine.mem_read(CTRL, 4) == bytes(4)
                    if value == 0x42:
                        assert not launches and machine.mem_read(ADDR, 4) == WORD.pack(STORE + target - NOR)
                        # Observe readback only after the erase starts. Hooking
                        # the earlier Thumb IT marker load perturbs Unicorn.
                        cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=target, end=target + PAGE - 1)
                        launch(machine)
                        machine.mem_write(target, bytes([255]) * PAGE)
                    else:
                        assert value == 1 and launches
            elif address == STATUS:
                assert completed and not active and value == status
                assert machine.mem_read(CTRL, 4) == WORD.pack(LOCK)
                if fault != "clear":
                    status &= ~value
            elif address == WDT:
                assert value == 0xAAAA and completed and not active and not requested
                assert checked == (PAGE if launches == 1 else 2)
                if launches > 1:
                    assert offset > last
                    last = offset
                if launches == 1:
                    capture("erased")
                elif launches == 2:
                    capture("partial")
                elif offset == PAGE - 2:
                    capture("committed")
                feeds += 1
                clock = 0
                completed = False
                polls = 0
            else:
                assert address == AIRCR and value == RESET_REQUEST
                assert last == PAGE - 2 and feeds == launches and not requested
                requested = True
                if fault != "lost-reset":
                    machine.emu_stop()

        if fault == "exit-warning":
            entry = linked["mw_maintenance_exit"]
            cpu.hook_add(uc.UC_HOOK_CODE, lambda machine, *_: warn(machine), begin=entry, end=entry)
        cpu.hook_add(uc.UC_HOOK_CODE, step)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, clear_token, begin=MAILBOX, end=MAILBOX + 3)
        if fault in ("late-clock", "same-region", "wrong-pool", "overflow", "redirect",
                     "late-protection", "reset-after-erase", "changed-plan"):
            entry = linked["mw_maintenance_" + ("begin" if fault in ("same-region", "wrong-pool", "overflow") else "issue")]
            cpu.hook_add(uc.UC_HOOK_CODE, redirect, begin=entry, end=entry)
        cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=TICK, end=TICK + 3)
        # Limit hooks to device and media traffic. An all-memory read hook
        # perturbs Thumb IT flags during the journal iterator in Unicorn 2.1.4.
        cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=STATUS, end=STATUS + 3)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=window, end=window + size - 1)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=NOR, end=MAILBOX - 1)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=WDT, end=WDT + 15)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=BANK, end=BANK + 4095)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=VTOR, end=AIRCR + 3)
        if sample:
            # Never add a broad read hook. Match the original MMIO ranges.
            sample.execute(cpu, linked["mw_store_maintain"], base, 4_000_000,
                           (("status", STATUS, 4), ("timer", TICK, 4), ("watchdog", WDT, 16)))
            sample.finish(cpu, cpu.mem_read(NOR, MAILBOX - NOR),
                          (requested, expired, launches, feeds, clock, tick, samples, instructions))
        else:
            cpu.emu_start(linked["mw_store_maintain"] | 1, base, count=4_000_000)
        if fault == "unlock-fault":
            # Model dispatch through the installed HardFault vector, not
            # hardware fault generation, stacking latency or reset wiring.
            assert keys == 2 and configured and not expired
            vector = WORD.unpack(cpu.mem_read(VTOR, 4))[0]
            handler = WORD.unpack(cpu.mem_read(vector + 3 * 4, 4))[0]
            assert vector == window and handler == (linked["unexpected_vector"] | 1)
            in_fault = True
            cpu.emu_start(handler, base, count=70_000)
        assert cpu.mem_read(MAILBOX, 4) == bytes(4)
        assert cpu.mem_read(latch, 4) == WORD.pack(1)
        if retained is not None:
            assert not samples and not armed and not keys and not launches
            assert cpu.mem_read(MAILBOX + 4, len(mailbox) - 4) == mailbox[4:]
        if fault == "stale":
            # Replace the stale plan with a fully valid one. Only the
            # per-boot latch should prevent the second complete attempt.
            cpu.mem_write(PLAN, struct.pack("<5I", 1, 2, boot_id, 1, len(UFI)) + UFI)
            for token in (0, SETTINGS):
                cpu.mem_write(MAILBOX, struct.pack("<4I", token, 2, boot_id, 1))
                cpu.mem_write(OFFER, struct.pack("<4I", 2, boot_id, 7, STORE + PAGE))
                for index, value in enumerate((NOR, buffers, linked["mw_log_storage"], MAILBOX)):
                    cpu.reg_write(arm.UC_ARM_REG_R0 + index, value)
                cpu.reg_write(arm.UC_ARM_REG_LR, base | 1)
                cpu.emu_start(linked["mw_store_maintain"] | 1, base, count=10_000)
                assert cpu.mem_read(MAILBOX, 4) == bytes(4)
                assert cpu.mem_read(latch, 4) == WORD.pack(1)
                assert cpu.reg_read(arm.UC_ARM_REG_R0) == 5 and not armed and not keys
        if fault == "cumulative":
            assert samples == 5
        if fault == "mid-scan":
            assert samples == 3, samples
        assert startup <= 1_600_000 and longest_page <= 40_000, (startup, longest_page)
        for name, count in (("maintenance_startup", startup), ("maintenance_page", longest_page)):
            profile.instructions[name] = max(profile.instructions.get(name, 0), count)
        profile.finish("mw_store_maintain")
        key = "maintenance_fault" if fault else "maintenance_commit"
        profile.instructions[key] = max(profile.instructions.get(key, 0), instructions)
        after = cpu.mem_read(NOR, MAILBOX - NOR)
        page = after[target - NOR:target - NOR + PAGE]
        assert after[:target - NOR] == before[:target - NOR]
        assert after[target - NOR + PAGE:] == before[target - NOR + PAGE:]
        refused_settings = fault in ("no-active-set", "invalid-set", "unexpected-generation")
        if refused_settings:
            # A fresh grant cannot choose a destination without a trusted slot.
            assert samples == 1 and not (launches or requested or expired), point
            assert cpu.mem_read(CTRL, 4) == WORD.pack(LOCK)
        if fault == "history":
            # One startup sample and one per page. Reach the decision after
            # the last page, before watchdog startup or any controller key.
            assert samples == RINGS[command][1] + 1, (command, point, samples)
            assert not (armed or keys or launches or requested or expired), (command, point)
            assert before == after, (command, point)
            assert cpu.mem_read(CTRL, 4) == WORD.pack(LOCK)
        if fault == "reset-history":
            # Recovery must preserve the original sticky causes for inspection.
            assert not samples and not (armed or keys or launches or requested or expired)
            assert cpu.mem_read(RESET, 4) == WORD.pack(reset_flags)
            assert cpu.mem_read(CTRL, 4) == WORD.pack(LOCK)
        if fault in PLAN_REFUSALS:
            assert not (armed or keys or launches or requested or expired) and before == after, (command, fault)
            assert cpu.mem_read(CTRL, 4) == WORD.pack(LOCK)
        refused_start = fault in (
            "fast-clock", "reset-history", "history", "retained", "wrong-command", "grant", "stale",
            "density", "geometry", "series", "source", "flags", "lock", "overflow",
            "wrong-pool", "stopped", "deadline", "cumulative", "mid-scan",
        )
        if refused_settings or refused_start or fault in PLAN_REFUSALS or fault in REFUSED:
            assert cpu.reg_read(arm.UC_ARM_REG_PC) == base and cpu.reg_read(arm.UC_ARM_REG_R0) == 5
            assert not armed and not keys and before == after
        elif fault in WARNINGS:
            assert injected and configured and expired and not requested and not active
            assert cpu.mem_read(CTRL, 4) == WORD.pack(LOCK) and not status
            assert keys == 2 * launches and launches == inject_after
            assert feeds == launches - int(fault != "exit-warning")
            if fault not in BUSY_WARNINGS:
                assert cpu.mem_read(PENDING, 4) == WORD.pack(WARNING)
            if launches == final_launch[command]:
                assert after == snapshots[command, "committed"][0]
            else:
                assert after == snapshots[command, "erased" if launches == 1 else "partial"][0]
        elif fault == "late-clock":
            assert configured and expired and not requested and not unlocked
            assert cpu.mem_read(CTRL, 4) == WORD.pack(LOCK)
            assert keys == 2 * inject_after and launches == feeds == inject_after
            assert at_injection is not None and after == at_injection
        elif fault in ("redirect", "late-protection"):
            assert expired and not requested and not keys and not launches and before == after
        elif fault in ("reset-after-erase", "changed-plan"):
            assert expired and not requested and keys == 2 and launches == feeds == 1
            assert page == bytes([255]) * PAGE
        elif fault in UNLOCK_DRIFT:
            assert keys == 2 and not launches and not feeds and before == after
            assert expired and not requested and cpu.mem_read(CTRL, 4) == WORD.pack(LOCK)
        elif fault in ("unlock", "unlock-fault", "unlock-warning"):
            if fault == "unlock-warning":
                assert injected and keys == 2 and cpu.mem_read(CTRL, 4) == WORD.pack(LOCK)
            assert expired and not requested and not launches and before == after
        elif fault == "late-body":
            assert expired and not requested and feeds == launches
            assert page[-2:] == bytes(2) and page[0] == 0
        elif fault and fault not in ("lost-reset", "just-inside"):
            assert expired and not requested and launches == feeds + 1, (fault, launches, feeds)
            assert page[-2:] != bytes(2)
        else:
            assert requested and expired == (fault == "lost-reset"), (command, fault, launches, feeds)
            if command in (2, PROVISION, RECOVER_FIRST):
                assert page == committed(candidate, expected + 1)
            else:
                kind = RINGS[command][2]
                assert page == journal_page(kind, generation, boot_id), (command, page[:30])
        if predicted is not None:
            assert page == predicted and before[(target - NOR):(target - NOR) + PAGE] != page
            checked_plans.append(command)
        return after

    if diagnostics:
        from profile_trace import paired
        folder, build, symbols = diagnostics
        for command, fault, label in ((3, "", "critical"), (4, "", "routine"),
                                      (4, "program", "watchdog")):
            def replay(sample, command=command, fault=fault):
                trial(command, fault, sample=sample)

            paired(folder, build, label, symbols, replay)
    if pairs_only:
        return

    trial(3, "wrong-command")
    trial(2, "grant", JOURNAL)
    trial(3, "grant", SETTINGS)
    trial(2, "stale")
    for fault in REFUSED:
        trial(2, fault)
    trial(2, "stopped")
    trial(2, "deadline", mhz=144)
    trial(2, "just-inside", mhz=144)
    trial(4, "cumulative")
    trial(4, "mid-scan")
    trial(3, "wrong-pool")
    trial(4, "overflow")
    for command in (2, 3, 4):
        trial(command, "redirect")
    for fault in ("late-protection", "density", "geometry", "series", "source", "flags", "lock",
                  "unlock", "clear", "protection", "erase-timeout", "write-timeout"):
        trial(2, fault)
    trial(2, "unlock-warning")
    for fault in UNLOCK_DRIFT:
        trial(2, fault)
    trial(2, "changed-plan")
    print("Startup binding: four post-key changes relocked, changed plan blocked after erase")
    trial(2, rotated=True)
    trial(2, "unlock-fault")
    trial(2, "reset-after-erase")
    for fault in ("blank", "program", "body", "stuck", "marker", "late-body", "lost-reset"):
        snapshot = trial(2, fault)
        yield snapshot, True, (2, UFI) if fault == "lost-reset" else (1, SCSI)
    for command in (3, 4):
        trial(command)
        trial(command, "program")
    saved = trial(2)
    # Hold the journal, staging and receipts constant. Compare a first
    # installation with ordinary replacement and a conflicting pair.
    blank = b"\xff" * PAGE
    first = committed(SCSI, 1)
    rest = saved[2 * PAGE:]
    for name, slots in (
        ("blank", blank * 2),
        ("uncommitted", first[:-2] + b"\xff\xff" + blank),
        ("conflict", first + committed(UFI, 1)),
    ):
        trial(2, "no-active-set", resume=(slots + rest, name))
    trial(2, resume=(first + blank + rest, "single-active"))
    print("Settings entry: three unsafe starts refused, one valid replacement passed")
    points = ("before-clear", "planning", "before-watchdog", "erased", "partial", "committed")
    # Provisioning needs a distinct grant and offer, a valid candidate
    # and two fully erased slots. Neither recovery nor replacement implies it.
    for grant in (SETTINGS, JOURNAL, INITIAL & ~1):
        trial(PROVISION, "grant", grant)
    trial(2, "grant", INITIAL, resume=(blank * 2 + rest, "blank"))
    for fault in ("wrong-command", "invalid-set", "unexpected-generation", "wrong-pool", "deadline"):
        trial(PROVISION, fault)
    for slots in (first + blank, blank + first, first + committed(UFI, 1),
                  blank + blank[:-1] + b"\x00", b"\x00" + blank[1:] + blank):
        trial(PROVISION, "no-active-set", resume=(slots + rest, "occupied"))
    installed = trial(PROVISION)
    assert installed[:2 * PAGE] == committed(UFI, 1) + blank
    yield installed, False, (1, UFI)
    for point in points:
        retained = snapshots[PROVISION, point]
        pages = trial(PROVISION, "retained", retained=retained)
        assert pages == retained[0]
        if point in ("partial", "committed"):
            trial(PROVISION, "no-active-set", resume=(pages, point))
    print("First installation: generation 1, refusal cases and six retained handoffs passed")

    # Independently specified layout including every staging and receipt
    # page. The final three indices test end, multiplication wrap and guard.
    policy = {2: (SETTINGS, range(2)), PROVISION: (INITIAL, (0,)), RECOVER_FIRST: (RECOVERY, (1,)),
              3: (JOURNAL, range(8, 12)), 4: (JOURNAL, range(12, 53))}
    for command, (token, allowed) in policy.items():
        for page in (*range(56), 0x200001, 0xFFFFFFFF):
            observed = trial(command, "page-policy", startup_page=page)
            assert observed == (token if page in allowed else 0), (command, page, observed)
    print("Startup page policy: 290 command and index combinations passed")

    for command in (2, 3, 4, PROVISION, RECOVER_FIRST):
        for fault in PLAN_FIELDS:
            trial(command, fault)
        if command in RINGS:
            trial(command, "journal-data")
        else:
            trial(command, "different-data")
            trial(command, "oversized")
        if command in (2, 3, 4):
            trial(command, "same-region")
    print("Private boot plan: 46 substitutions refused before arming or unlocking")

    # Every combination of the six CRM reset flags except software alone.
    # Even a valid new plan cannot override a cold, external or mixed reset.
    # The ordinary five command controls cover software reset separately.
    for command in (2, 3, 4, PROVISION, RECOVER_FIRST):
        for bits in range(64):
            flags = bits << 26
            if flags != SOFTWARE:
                trial(command, "reset-history", reset_flags=flags)
    print("Reset history: 315 unsafe reset combinations refused with causes preserved")

    # Invalidate one prerequisite before erase, first program and a subsequent pair.
    for command in (2, 3, 4, PROVISION, RECOVER_FIRST):
        for gate in ADMISSION_FAULTS:
            for prior_operations in (0, 1, 2):
                trial(command, "late-clock", gate=gate, inject_after=prior_operations)
    print(f"Detached clock and supply faults: {15 * len(ADMISSION_FAULTS)} locked watchdog stops "
          "with unchanged store after injection")

    # Use the real interrupted page, including all bytes beyond the first
    # record. A new offer cannot reseed a used spare or erase the source.
    partial = snapshots[PROVISION, "partial"][0]
    yield partial, False, (0, None)
    for grant in (SETTINGS, INITIAL, RECOVERY & ~1):
        trial(RECOVER_FIRST, "grant", grant)
    for command in (2, PROVISION):
        trial(command, "grant", RECOVERY)
    for fault in ("wrong-command", "invalid-set", "unexpected-generation", "wrong-pool", "deadline"):
        trial(RECOVER_FIRST, fault)
    complete = committed(UFI, 1)
    body = complete[:-2] + blank[-2:]
    for slots in (blank * 2, complete + blank, first[:-2] + blank[-2:] + blank,
                  body[:-1] + b"\x00" + blank, blank[:-4] + bytes(4) + blank,
                  partial[:PAGE] + blank[:-1] + b"\x00"):
        trial(RECOVER_FIRST, "no-active-set", resume=(slots + rest, "unsafe"))
    late = trial(RECOVER_FIRST, resume=(body + blank + rest, "body"))
    assert late == body + complete + rest
    recovered = trial(RECOVER_FIRST)
    assert recovered == partial[:PAGE] + complete + partial[2 * PAGE:]
    # Derive the last operation from the nominal marker, never a fixed
    # write count. A warning cannot undo bytes already committed to NOR.
    for command in operations:
        trial(command, "fast-clock", mhz=216)
        trial(command, "pll-216")
        final = final_launch[command]
        for fault in BUSY_WARNINGS:
            for position in (1, 2, final):
                trial(command, fault, inject_after=position)
        for fault in ("edge", "verify-warning", "exit-warning"):
            trial(command, fault, inject_after=final)
    print("144 MHz only: 10 fast-clock refusals, 30 busy and 15 late warning watchdog exits passed")
    yield recovered, False, (1, UFI)
    for point in points:
        retained = snapshots[RECOVER_FIRST, point]
        pages = trial(RECOVER_FIRST, "retained", retained=retained)
        assert pages == retained[0] and pages[:PAGE] == partial[:PAGE]
        if point in ("partial", "committed"):
            trial(RECOVER_FIRST, "no-active-set", resume=(pages, point))
            yield pages, False, (1, UFI) if point == "committed" else (0, None)
    print("First recovery: spare committed, source preserved, six retained handoffs refused")
    for command in (2, 3, 4):
        for point in points:
            retained = snapshots[command, point]
            pages = trial(command, "retained", retained=retained)
            assert pages == retained[0]
            if command == 2:
                yield pages, False, (2, UFI) if point == "committed" else (1, SCSI)
            else:
                check_history(pages, command, point)
                # Issue an independent grant on a new CPU. The trial verifies
                # the entire new record and every byte outside its one page.
                trial(command, resume=(pages, point))
    for command in (2, 3, 4):
        for interrupted in interrupted_destinations(snapshots, command):
            pages = trial(command, "retained", retained=interrupted)
            assert pages == interrupted[0]
            if command == 2:
                yield pages, True, (1, SCSI)
            # The independent planner and ARM implementation must agree
            # on the exact page and generation for a fresh authorization.
            trial(command, resume=(pages, "damaged"))
    print("Nine damaged destinations: refused replay and recovered under fresh grants")
    for command in RINGS:
        histories = verify_history_limits(trial, command, snapshots[command, "before-clear"][0])
        for point, pages in histories:
            # The fresh grant must still bind the healthy pool, even when
            # the earlier command refused to plan its sibling's destination.
            healthy = 4 if command == 3 else 3
            trial(healthy, resume=(pages, point))
            siblings.append((command, pages))
    yield from shared_history(trial, archive)
    assert set(checked_plans) == set(operations)
    print(f"Independent store plans: {len(checked_plans)} prior scans and exact pages across five commands")
    print("Detached isolation: four fresh grants committed only to the healthy pool")
    print("Journal limits: 10 unsafe histories refused, both final appends passed, both wraps refused")
    print("Journal continuity: 12 fresh appends across six cuts in each ring passed")
    print("Retained handoff: 18 fresh boots refused replay, including three intact grants")
    print("Detached maintenance: settings, critical and routine commits, fault stops and reset passed")
    yield saved, False, (2, UFI)
