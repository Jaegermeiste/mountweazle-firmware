# SPDX-License-Identifier: MIT
"""Execute the detached store entry on the linked Thumb image, with synthetic NOR only."""
import struct
import zlib

import unicorn as uc
from unicorn import arm_const as arm

from emulate_busy import (BUSY, DIV, DONE, JOURNAL, PROGRAM, PROTECT, RELOAD, RESET,
                          SETTINGS, TICK, VTOR, WDT, WDT_RESET)
from emulate_store import MAILBOX, NOR, PAGE, SCSI, UFI, committed, start

# Only the relocated register page is mapped. The sector selector still
# carries the bank-1 address that would identify the appropriate record.
BANK = 0x60020000
KEY, STATUS, CTRL, ADDR = BANK + 4, BANK + 12, BANK + 16, BANK + 20
STORE = 0x08024800
LOCK = 0x80
AIRCR = VTOR + 4
RESET_REQUEST = 0x05FA0004
WORD = struct.Struct("<I")


def verify_maintenance(image, linked, profile):
    """Run each case on a fresh CPU. The caller reboots the returned pages."""
    base = linked["vector_table"]
    ram = 0x20000000
    window = linked["_journal_start"]
    size = linked["_journal_end"] - window
    source = linked["_journal_load"] - base
    top = linked["_thread_stacktop"]

    def trial(command, fault="", grant=None, mhz=216):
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
        cpu.mem_write(RELOAD, WORD.pack(4095))
        cpu.mem_write(VTOR, WORD.pack(base))
        for name, number in (("sysclk_mhz", mhz), ("flash_kb", 128 if fault == "density" else 256),
                             ("at32f4_series", 0 if fault == "series" else 7),
                             ("FLASH_PAGE_SIZE", 1024 if fault == "geometry" else PAGE)):
            cpu.mem_write(linked[name], WORD.pack(number))
        cpu.mem_write(CTRL, WORD.pack(0 if fault == "lock" else LOCK))
        cpu.mem_write(TICK - 8, WORD.pack(5 if fault == "source" else 1))
        cpu.mem_write(TICK - 4, WORD.pack(0xFFFFFF))
        start(cpu, 3, b"")
        cpu.mem_write(NOR, committed(SCSI, 1) * 2)
        before = cpu.mem_read(NOR, MAILBOX - NOR)
        target = NOR + PAGE * {2: 1, 3: 8, 4: 12}[command]
        if grant is None:
            grant = SETTINGS if command == 2 else JOURNAL
        expected = 0 if fault == "stale" else 1
        cpu.mem_write(MAILBOX, struct.pack("<4I", grant, command, expected, len(UFI)) + UFI)
        if fault == "reset":
            cpu.mem_write(RESET, WORD.pack(WDT_RESET))
        for register, value in ((arm.UC_ARM_REG_SP, top), (arm.UC_ARM_REG_LR, base | 1),
                                (arm.UC_ARM_REG_R0, NOR), (arm.UC_ARM_REG_R1, buffers),
                                (arm.UC_ARM_REG_R2, linked["mw_log_storage"]),
                                (arm.UC_ARM_REG_R3, MAILBOX)):
            cpu.reg_write(register, value)

        armed = active = completed = requested = expired = False
        launches = feeds = clock = polls = 0
        instructions = 0
        offset = -1
        last = -1
        checked = 0
        configured = unlocked = first_key = False
        status = DONE if fault == "flags" else 0
        tick = 2  # Cross the downcounter wrap on the very first erase.
        profile.begin()

        def step(machine, address, length, data):
            nonlocal clock, expired, instructions
            instructions += 1
            profile.sample(machine.reg_read(arm.UC_ARM_REG_SP), address)
            if armed:
                assert machine.reg_read(arm.UC_ARM_REG_PRIMASK) == 1
                if active:
                    assert window <= address < window + size
                # One pulse per 128 instructions, accelerated to one per
                # instruction during terminal waits. No wall-time inference.
                clock += 128 if address == linked["await_watchdog"] or polls > 8 else 1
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
            if address == TICK:
                # Model the design maximum in two samples at SYSCLK/8.
                # Charge the watchdog at the fastest specified oscillator.
                if polls in (1, 2):
                    if launches == 1:
                        duration = 550000 if fault == "erase-timeout" else 500000
                    else:
                        duration = 250 if fault == "write-timeout" else 200
                    tick = (tick - duration * (mhz // 8) // 2) & 0xFFFFFF
                    clock += 128 * (duration * 60 // 2000)
                machine.mem_write(TICK, WORD.pack(tick))
                return
            if address == STATUS:
                if active:
                    polls += 1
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
                checked += length

        def write(machine, access, address, length, value, data):
            nonlocal armed, feeds, clock, requested, completed, offset, last
            nonlocal configured, unlocked, first_key, status, polls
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
                assert configured and not active and not completed and not status
                assert machine.mem_read(CTRL, 4) == WORD.pack(LOCK)
                assert value == (0xCDEF89AB if first_key else 0x45670123)
                if first_key and fault != "unlock":
                    machine.mem_write(CTRL, bytes(4))
                first_key = not first_key
            elif address == ADDR:
                assert not launches and value == STORE + target - NOR
                assert machine.mem_read(CTRL, 4) == bytes(4)
            elif address == CTRL:
                if value == LOCK:
                    assert completed and not active
                else:
                    assert machine.mem_read(CTRL, 4) == bytes(4)
                    if value == 0x42:
                        assert not launches and machine.mem_read(ADDR, 4) == WORD.pack(STORE + target - NOR)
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

        cpu.hook_add(uc.UC_HOOK_CODE, step)
        cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=TICK, end=TICK + 3)
        # Limit hooks to device and media traffic. An all-memory read hook
        # perturbs Thumb IT flags during the journal iterator in Unicorn 2.1.4.
        cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=STATUS, end=STATUS + 3)
        cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=target, end=target + PAGE - 1)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=window, end=window + size - 1)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=NOR, end=MAILBOX - 1)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=WDT, end=WDT + 15)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=BANK, end=BANK + 4095)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=VTOR, end=AIRCR + 3)
        cpu.emu_start(linked["mw_store_maintain"] | 1, base, count=4_000_000)
        profile.finish("mw_store_maintain")
        key = "maintenance_fault" if fault else "maintenance_commit"
        profile.instructions[key] = max(profile.instructions.get(key, 0), instructions)
        after = cpu.mem_read(NOR, MAILBOX - NOR)
        page = after[target - NOR:target - NOR + PAGE]
        assert after[:target - NOR] == before[:target - NOR]
        assert after[target - NOR + PAGE:] == before[target - NOR + PAGE:]
        if fault in ("grant", "stale", "reset", "density", "geometry", "series", "source", "flags", "lock"):
            assert cpu.reg_read(arm.UC_ARM_REG_PC) == base and cpu.reg_read(arm.UC_ARM_REG_R0) == 5
            assert not armed and before == after
        elif fault == "unlock":
            assert expired and not requested and not launches and before == after
        elif fault == "late-body":
            assert expired and not requested and feeds == launches
            assert page[-2:] == bytes(2) and page[0] == 0
        elif fault and fault != "lost-reset":
            assert expired and not requested and launches == feeds + 1, (fault, launches, feeds)
            assert page[-2:] != bytes(2)
        else:
            assert requested and expired == (fault == "lost-reset"), (command, fault, launches, feeds)
            if command == 2:
                assert page == committed(UFI, 2)
            else:
                assert page[:4] == b"MWEV" and page[-2:] == bytes(2)
                assert int.from_bytes(page[8:12], "little") == (5 if command == 3 else 42)
                assert zlib.crc32(page[:-6]) == WORD.unpack(page[-6:-2])[0]
        return after

    trial(2, "grant", JOURNAL)
    trial(3, "grant", SETTINGS)
    trial(2, "stale")
    for fault in ("reset", "density", "geometry", "series", "source", "flags", "lock",
                  "unlock", "clear", "protection", "erase-timeout", "write-timeout"):
        trial(2, fault)
    trial(2, mhz=144)
    for fault in ("blank", "program", "body", "stuck", "marker", "late-body", "lost-reset"):
        snapshot = trial(2, fault)
        yield snapshot, True, fault == "lost-reset"
    for command in (3, 4):
        trial(command)
        trial(command, "program")
    saved = trial(2)
    print("Detached maintenance: settings, critical and routine commits, fault stops and reset passed")
    yield saved, False, True
