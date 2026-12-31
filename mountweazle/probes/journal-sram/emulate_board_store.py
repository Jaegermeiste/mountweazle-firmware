# SPDX-License-Identifier: MIT
"""Offline board-address replay only. No debugger or file-backed NOR."""
from dataclasses import replace
from pathlib import Path
import struct

import unicorn as uc
from unicorn import arm_const as arm

from emulate_authority import Approval, Boot, HaltedSession, Owner, PIN_POWER, Recovery

import emulate_crc
import emulate_sram_loader as sram
from emulate_busy import (AHB, APB, BUSY, CFG, CLOCK_144, CRM, DONE, INTEN, MISC2, MONITOR, PROGRAM,
                          PENDING, PWC, RELOAD, RESET, STATUS, TICK, VTOR, WARNING, WDT)
from emulate_maintenance import (STATUS as MODEL_STATUS, AIRCR, INITIAL, JOURNAL, LOCK, PROVISION, RECOVERY,
                                 RECOVER_FIRST, RESET_REQUEST, SETTINGS, SOFTWARE, STORE, WORD)
from emulate_store import PAGE, SCSI, UFI, Step, prepare
from size_layout import run
from stack_profile import GUARD_BYTES, THREAD_BYTES, Profile

ROM, APP, END = 0x08000000, 0x08004000, 0x08040000
RAM, TASK = 0x20000000, 0x20008000
SHADOW = TASK + 3 * PAGE
CTRL = STATUS + 4
ID, SIZE, UID, OPTION = 0xE0042000, 0x1FFFF7E0, 0x1FFFF7E8, 0x1FFFF810
# Fictional device. Neither production UID nor live request is needed.
DEVICE = struct.pack("<3I", 1, 2, 0x07002000)
OPERATIONS = {PROVISION: ("install", INITIAL), RECOVER_FIRST: ("recover-first", RECOVERY),
              2: ("replace", SETTINGS), 3: ("critical", JOURNAL), 4: ("routine", JOURNAL)}
REFUSALS = {
    "stock": (RESET, 0x0C000000), "clock": (CFG, 0xA869E40A), "dma": (AHB, 1),
    "usb": (APB, 1 << 23), "timer": (APB - 4, 1 << 11), "irq": (0xE000E100, 1),
    "pending": (0xE000E208, 1), "debug": (ID + 4, 256), "identity": (ID, 0),
    "uid": (UID, 3), "revision": (UID + 8, 0x07000000), "density": (SIZE, 128),
    "option": (OPTION, 0x00FE), "protection": (STATUS + 20, 0),
    "unlock": (CTRL, 0), "dirty": (STATUS, DONE), "low": (MONITOR, 4),
    "edge": (PENDING, WARNING), "watchdog": (RELOAD, 0),
}


BANK_FAULTS = ("lost-owner", "erase", "sibling", "program")
HANDOFF_FAULTS = ("owner-lost", "offer-spent", "reset-again", "store-changed", "retained-edit",
                  "expired-request")


WITNESS_FAULTS = ("unwitnessed", "retained-both", "mixed-prior", "watchdog-prior",
                  "counter-wrap", "same-boot", "lost-ownership", "wrong-plan-boot")


def witness(prior, sequence, fault):
    # These controls keep a matching mailbox and permit, except for the
    # explicitly corrupted plan. They exercise the compiled gate directly.
    return {
        "unwitnessed": (0, 0, 0, 0),
        "retained-both": (sequence, SOFTWARE, sequence + 1, 7),
        "mixed-prior": (prior.sequence, 0x1c000000, sequence, 7),
        "watchdog-prior": (prior.sequence, 1 << 29, sequence, 7),
        "counter-wrap": (0xffffffff, SOFTWARE, 0, 7),
        "same-boot": (sequence, SOFTWARE, sequence, 7),
        "lost-ownership": (prior.sequence, SOFTWARE, sequence, 6),
    }.get(fault, (prior.sequence, prior.history, sequence, prior.owners))


def supervised(owner, current, request, fault):
    """Run the independent supervisor before exposing any permit to Thumb code."""
    if fault == "owner-lost":
        owner = Owner(current)  # interrupted before delivery, no restored approval
    elif fault == "offer-spent":
        spent = owner.consume(current, request)
        assert spent  # cut after delivery, before the CPU executes
    elif fault == "reset-again":
        current = replace(current, sequence=current.sequence + 1)
    elif fault == "store-changed":
        current = replace(current, store=current.store[:-1] + bytes([current.store[-1] ^ 1]))
    elif fault == "retained-edit":
        request = request[:8] + WORD.pack(current.sequence - 1) + request[12:]
    permit = owner.consume(current, request)
    assert bool(permit) == (not fault)
    assert not owner.consume(current, request)
    return request, permit


def interrupted(prior, approval):
    """Synthetic independent reads and resets, with a cut before delivery."""
    mixed = replace(prior, sequence=prior.sequence - 3, history=0x1c000000)
    supervisor = Recovery(mixed)
    supervisor.review(replace(mixed))
    supervisor.observe_clean_boot(replace(prior, sequence=prior.sequence - 2))
    supervisor.approve(approval)
    watchdog = replace(prior, sequence=prior.sequence - 1, history=1 << 29)
    outcome = supervisor.inspect(watchdog)
    assert outcome == "unchanged"
    supervisor.review(replace(watchdog))
    supervisor.observe_clean_boot(prior)
    assert tuple(b.history for b in supervisor.observations) == (mixed.history, SOFTWARE, watchdog.history, SOFTWARE)
    return supervisor


def verify_board(app, linked, build, restart_board):
    run("arm-none-eabi-objcopy", "-O", "binary", "services.elf", "board.bin", cwd=app)
    image = (app / "board.bin").read_bytes()
    assert APP + len(image) <= STORE - PAGE and linked["_ebss"] <= TASK
    assert SHADOW + END - STORE <= linked["mw_split_buffers"]
    assert linked["mw_split_buffer_end"] <= RAM + 224 * 1024
    assert callable(restart_board)
    replay(app, linked, build, image, restart_board=restart_board)


def replay(app, linked, build, image, loader=None, *, restart_board=None, caught=False, packets=False, bank=False,
           physical=False, qualification=None):
    observing = qualification == "observe"
    assert not bank or (caught and loader and not packets)
    assert not physical or bank
    status_reg = MODEL_STATUS if bank and not physical else STATUS
    key_reg, control_reg, address_reg = status_reg - 8, status_reg + 4, status_reg + 8
    if bank:
        from emulate_bank import Snapshot, exercise_bank, reject_export, reject_selectors, verify_interruption
        from store_plan import Step as BankStep
        reject_export(image)
        if qualification:
            import qualification_plan as fixtures
            from maintenance_physical import REPORT, validate
            assert physical
            validate(image, "observe" if observing else "critical-batch")
            report = "mw_observation" if observing else "mw_bank_report"
            assert linked[report] == REPORT
            assert (loader.reset, loader.trap, loader.permit) == fixtures.IMAGES[qualification][1:]
        elif physical:
            from maintenance_physical import ENTRY, PERMIT, REPORT, TRAP, validate
            validate(image)
            assert (loader.reset, loader.permit, linked["mw_bank_report"], loader.trap) == (ENTRY, PERMIT, REPORT, TRAP)

    task = sram.TASK if loader else TASK
    shadow = sram.SHADOW if loader else SHADOW
    base = sram.BASE if loader else APP
    elf = "caught.elf" if caught else "maintenance.elf" if loader else "services.elf"
    if bank:
        elf = "physical.elf" if physical else "bank.elf"
    if qualification:
        elf = qualification + ".elf"
    top = linked["_thread_stacktop"]
    assert top - linked["_thread_stackbottom"] == THREAD_BYTES
    profile = Profile(top, run("arm-none-eabi-nm", "-nC", elf, cwd=app))
    permit = linked["mw_board_permit"]
    assert base <= permit <= base + len(image) - (48 + PAGE)
    assert image[permit - base:permit - base + 48 + PAGE] == bytes(48 + PAGE)

    # Only the legacy supervisor counts simulated boots. The caught control
    # allocates an operation number for each attempt, including refusals.
    # Each independent scenario starts from a fictional clean prior boot.
    sequence = 100
    steps = []
    predicted = b"\xff" * (END - STORE)
    nominal = PIN_POWER | SOFTWARE if caught else SOFTWARE
    stop_faults = ("lost-stop", "wrong-operation", "bad-inverse", "changed-cause", "live-owner",
                   "spent-token", "old-request", "missing-offer", "wrong-plan-boot", "uid", "dma")

    def trial(before, command=PROVISION, generation=1, fault="", *, history=nominal,
              replacement=UFI, selector=None, coherent=False):
        nonlocal sequence, predicted
        prior = Boot(sequence, SOFTWARE, DEVICE, 7, before)
        boot = prior.sequence + 1
        if qualification:
            operation, token = fixture.operation, 7 if observing else 23
            command = fixtures.COMMANDS[operation]
            data, generation, slot = fixture.candidate, fixture.generation, fixture.page
            journal = True
            expected = before[:PAGE] if observing else fixture.apply(before)[slot * PAGE:(slot + 1) * PAGE]
            if fault == "wrong-payload":
                data = bytes([data[0] ^ 1]) + data[1:]
            if fault == "wrong-generation":
                generation += 1
        else:
            operation, token = OPERATIONS[command]
            journal = command in (3, 4)
            data = b"" if journal else replacement if command == 2 else SCSI
            event = struct.pack("<HIIQ", 3 if command == 3 else 2, boot, 1, 0)
            slot, expected = prepare(before, operation, generation, event if journal else data,
                                     boot_id=boot if journal else None)
        owner = None
        if caught and not qualification:
            stopped = Boot(boot, history, DEVICE, 7, before)
            if not fault or fault in ("lost-stop", "old-request", "cut"):
                handle = object()
                owner = HaltedSession(handle, stopped, uid=DEVICE, expected_store=predicted)
                result = owner.approve(Approval(operation, slot, generation, data))
                assert result == expected
        elif not qualification and (not fault or fault in HANDOFF_FAULTS):
            approval = Approval(operation, slot, generation, data)
            owner = interrupted(prior, approval) if not fault or fault == "expired-request" else Owner(prior)
            result = owner.approve(approval)
            assert result == expected

        # Only the supervisor survives the transition. Construct a new CPU
        # after approval, then check its state before delivering any permit.
        sequence += 1
        cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
        cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
        capacity = (96 if fault == "option" and not loader else 224) * 1024
        cpu.mem_map(RAM, capacity, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        window = linked["_journal_start"]
        if bank and not physical:
            cpu.mem_map(sram.CONTROLLER, sram.MAP_PAGE, sram.RW)
        if not loader:
            cpu.mem_map(ROM, END - ROM)
            cpu.mem_write(APP, image)
            cpu.mem_write(STORE, before)
            cpu.mem_protect(RAM, 0x8000, uc.UC_PROT_ALL)
        # Execute relocation and zeroing on the CPU, including stale latch bytes.
        cpu.mem_write(RAM, b"\xa5" * capacity)
        for page in (SIZE, ID, VTOR, CRM, status_reg, PWC, INTEN, WDT):
            cpu.mem_map(page & ~4095, 4096, sram.RW if loader else uc.UC_PROT_ALL)
        if "mw_crc_model" in linked:
            emulate_crc.install(cpu)

        def put(address, value):
            cpu.mem_write(address, WORD.pack(value))

        def get(address):
            return WORD.unpack(cpu.mem_read(address, 4))[0]

        cpu.mem_write(UID, DEVICE)
        for address, value in ((ID, 0x70050242), (SIZE, 256), (OPTION, 0x1FE), (RESET, history),
                               (CRM, 0x83), (AHB, 0x14), (MISC2, 13), (RELOAD, 4095), (control_reg, LOCK), (status_reg + 16, 0x03FFFFFC),
                               (status_reg + 20, 0xFFFFFFFF)):
            put(address, value)
        if fault in REFUSALS:
            register, value = REFUSALS[fault]
            if bank and sram.CONTROLLER <= register < sram.CONTROLLER + sram.MAP_PAGE:
                register += status_reg - STATUS
            put(register, value)
        target = STORE + slot * PAGE
        header = struct.pack("<3I", boot, 0 if journal else generation - 1, len(data))
        request = struct.pack("<2I", 0 if fault == "replay" else token, command) + header + data
        if fault == "mismatch":
            request = request[:8] + WORD.pack(boot + 1) + request[12:]
        address = STORE - PAGE if fault == "guard" else target
        if selector is not None:
            assert bank and fault == "selector"
            address = selector
            if coherent:
                slot = (selector - STORE) // PAGE
        offer = DEVICE + struct.pack("<6I", command, boot, 7, address, slot, generation) + header + data
        if owner is not None:
            # Use separate target observations. The other negative controls
            # deliberately inject malformed offers to test the ARM gate itself.
            observed = before if loader else bytes(cpu.mem_read(STORE, END - STORE))
            current = Boot(sequence, get(RESET), bytes(cpu.mem_read(UID, 12)), 7, observed)
            if caught:
                if fault == "old-request":
                    request = request[:8] + WORD.pack(boot - 1) + request[12:]
                issued = owner.consume(object() if fault == "lost-stop" else handle, current, request)
                assert not owner.consume(handle, current, request)
                if fault and fault != "cut":
                    assert not issued
            elif isinstance(owner, Recovery):
                if fault == "expired-request":
                    request = request[:8] + WORD.pack(boot - 2) + request[12:]
                issued = owner.consume(current, request)
                if fault:
                    assert not issued
            else:
                request, issued = supervised(owner, current, request, fault)
            if not fault or fault == "cut":
                assert issued == offer
                if caught and command != RECOVER_FIRST:
                    # The physical host builds these bytes independently of the oracle.
                    planned = Step(boot, operation, slot, generation, data)
                    assert planned.envelope(DEVICE, predicted)[:2] == (request, offer)
            offer = issued.ljust(sram.PERMIT_BYTES, b"\0")
        if fault == "wrong-copy":
            request = request[:-1] + bytes([request[-1] ^ 1])
        if fault == "wrong-plan-boot":
            offer = offer[:36] + WORD.pack(boot - 1) + offer[40:]
        if fault == "missing-boot":
            offer = offer[:16] + WORD.pack(0) + offer[20:]
        if fault == "active-owner":
            offer = offer[:20] + WORD.pack(6) + offer[24:]
        if fault == "spent-token":
            request = bytes(4) + request[4:]
        if fault in ("absent", "missing-offer"):
            offer = bytes(len(offer))
        inert = fault == "inert"
        if inert:
            assert loader
            request = offer = b""
        if loader:
            snapshot = Snapshot(before) if bank else None
            scratch = sram.POISON * len(before) if bank else before
            entry = loader.load(cpu, image, request.ljust(sram.REQUEST_BYTES, b"\0"),
                                offer.ljust(sram.PERMIT_BYTES, b"\0"), scratch, slot, inert=inert,
                                snapshot=snapshot)
            if bank:
                # The normal loader refuses any pre-existing flash mapping.
                # Add a non-executable data bank only after all guards are set.
                from test_maintenance_transfer import STOCK
                prefix = STOCK[:STORE - ROM]
                if physical:
                    # Only Unicorn has a writable simulated bank at the device
                    # address. All other SRAM templates keep read-only controls.
                    cpu.mem_protect(sram.CONTROLLER, sram.MAP_PAGE, sram.RW)
                cpu.mem_map(ROM, END - ROM, sram.RW)
                cpu.mem_write(ROM, prefix + before)
            denial = linked["request_denied"]
            if caught:
                values = [boot, boot ^ 0xffffffff, history, 7]
                for index, change in enumerate(("wrong-operation", "bad-inverse", "changed-cause", "live-owner")):
                    if fault == change:
                        values[index] ^= 1
                if fault == "wrong-operation":
                    values[1] ^= 1  # coherent pair, stale plan
                for register, value in zip((arm.UC_ARM_REG_R0, arm.UC_ARM_REG_R1,
                                            arm.UC_ARM_REG_R2, arm.UC_ARM_REG_R3), values):
                    cpu.reg_write(register, value)
        else:
            cpu.mem_write(task, request)
            cpu.mem_write(permit, offer)
            prefix = cpu.mem_read(ROM, STORE - ROM)
            cpu.reg_write(arm.UC_ARM_REG_SP, top)
            cpu.reg_write(arm.UC_ARM_REG_LR, APP | 1)
            registers = (arm.UC_ARM_REG_R0, arm.UC_ARM_REG_R1, arm.UC_ARM_REG_R2, arm.UC_ARM_REG_R3)
            for register, value in zip(registers, witness(prior, sequence, fault)):
                cpu.reg_write(register, value)
            entry, denial = linked["mw_board_start"] | 1, APP
        # An early refusal may install the SRAM vector table but must
        # never touch clocks, watchdog, power monitoring or flash, even
        # transiently. Check writes rather than just the final contents.
        early = fault in HANDOFF_FAULTS + WITNESS_FAULTS + (
            "inert", "history", "absent", "replay", "uid", "clock", "stock", "missing-boot", "active-owner")
        early = early or (caught and bool(fault) and fault not in BANK_FAULTS + ("selector", "cut", "protection"))
        if qualification and fault in ("wrong-payload", "wrong-generation", "wrong-copy", "bad-slot"):
            early = False
        transitions = []

        def startup_write(machine, access, address, width, value, context):
            if not RAM <= address < sram.END:
                assert address != RESET, "reset cause overwritten"
                if early:
                    assert (address, width, value) == (VTOR, 4, window), (fault, hex(address))
                if address in (CRM, CFG, MISC2):
                    transitions.append((address, value))

        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, startup_write, begin=sram.END, end=0xFFFFFFFF)
        cuts = []

        def capture_cut():
            cuts.append(tuple(bytes(cpu.mem_read(ROM, END - ROM)) for _ in range(2)))

        keys = launches = feeds = polls = 0
        armed = reset = expired = False
        clearing = False
        last = -2

        def read(machine, access, address, width, value, context):
            nonlocal polls
            if address == CRM:
                bits = get(CRM)
                if bits & (1 << 16) and fault != "crystal":
                    bits |= 1 << 17
                if bits & (1 << 24) and fault != "pll":
                    bits |= 1 << 25
                put(CRM, bits)
            elif address == CFG and get(CFG) & 3 == 2 and fault != "switch":
                put(CFG, get(CFG) | 8)
            elif address == TICK:
                put(TICK, (get(TICK) - 17) & 0xFFFFFF)
            elif address == status_reg and polls:
                polls -= 1
                failed = fault == "program" and launches == 2
                put(status_reg, BUSY if polls else PROGRAM if failed else DONE)
            elif ROM <= address < END:
                assert not polls, "main flash read while busy"

        def fetch(machine, address, width, context):
            assert not polls, "bank instruction fetch while busy"

        def write(machine, access, address, width, value, context):
            nonlocal keys, launches, feeds, armed, polls, reset, last, clearing
            assert cpu.reg_read(arm.UC_ARM_REG_PRIMASK)
            if observing:
                assert address == AIRCR, "observer attempted a controller, watchdog or bank write"
            if address == key_reg:
                assert not bank or not snapshot.remaining
                assert armed and not polls and get(control_reg) == LOCK and not get(status_reg)
                assert value == (0x45670123, 0xCDEF89AB)[keys % 2]
                keys += 1
                if not keys % 2:
                    put(control_reg, 0)
                    if fault == "lost-owner":
                        put(AHB, 1)
            elif address == address_reg:
                assert get(control_reg) == 2 and value == target and not launches
            elif address == control_reg:
                assert not polls
                if value == 0x42:
                    assert get(address_reg) == target and get(control_reg) == 2 and not launches
                    cpu.mem_write(target, b"\xff" * PAGE)
                    if fault == "erase":
                        cpu.mem_write(target, b"\x00")
                    launches, polls = 1, 2
                else:
                    assert value in (0, 1, 2, LOCK)
            elif address == status_reg:
                assert value == (PROGRAM if fault == "program" and launches == 2 else DONE)
                assert get(control_reg) == LOCK and get(status_reg) == value
                clearing = True
            elif ROM <= address < END:
                assert not polls and get(control_reg) == 1 and launches
                assert width == 2 and target <= address < target + PAGE and address % 2 == 0
                assert address > last and cpu.mem_read(address, width) == b"\xff\xff"
                assert value == int.from_bytes(expected[address - target:address - target + 2], "little")
                launches += 1
                if bank and address == target + PAGE - 2:
                    capture_cut()
                last, polls = address, 2
            elif address == WDT:
                if value == 0xCCCC:
                    assert not armed and get(CFG) == CLOCK_144 and get(VTOR) == window
                    armed = True
                elif value == 0xAAAA:
                    assert armed and get(control_reg) == LOCK and not polls
                    feeds += 1
                    if bank and launches in (1, 2):
                        capture_cut()
                    if fault == "cut" and launches == 2:
                        cpu.emu_stop()
                    if fault == "sibling" and feeds == 2:
                        cpu.mem_write(END - 1, b"\x00")
            elif address == AIRCR:
                assert value == RESET_REQUEST and (observing or armed) and not polls and get(control_reg) == LOCK
                reset = True
                cpu.emu_stop()
            else:
                raise AssertionError(hex(address))

        def write_only(machine, access, address, width, value, context):
            raise AssertionError("firmware read write-only erase selector")

        def clear(machine, access, address, width, value, context):
            # Apply terminal W1C on the next read, after Unicorn's store.
            nonlocal clearing
            if clearing:
                clearing = False
                put(status_reg, 0)

        def stop(machine, address, size, context):
            nonlocal expired
            expired = True
            cpu.emu_stop()

        cpu.hook_add(uc.UC_HOOK_MEM_READ, write_only, begin=address_reg, end=address_reg + 3)
        for address in (CRM, CFG, TICK, status_reg):
            cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=address, end=address)
        cpu.hook_add(uc.UC_HOOK_MEM_READ, clear, begin=status_reg, end=status_reg)
        cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=ROM, end=END - 1)
        cpu.hook_add(uc.UC_HOOK_BLOCK, fetch, begin=ROM, end=END - 1)
        for start, end in ((ROM, END - 1), (status_reg - 12, status_reg + 35), (WDT, WDT), (AIRCR, AIRCR)):
            cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write, begin=start, end=end)
        halt = linked["await_watchdog"]
        cpu.hook_add(uc.UC_HOOK_CODE, stop, begin=halt, end=halt)
        def sample(machine, address, width, context):
            profile.sample(machine.reg_read(arm.UC_ARM_REG_SP), address)

        profile.begin()
        cpu.hook_add(uc.UC_HOOK_CODE, sample)
        def execute(ram, core):
            # Compare the actual transport output against the independent
            # Unicorn placement before letting the packet model release PC.
            assert core[15] == entry & ~1 and core[17] == top
            assert core[16] == 1 << 24 and core[20] == 1
            assert [core[i] for i in range(4)] == values
            for address, length in ((base, len(image)), (task, sram.REQUEST_BYTES),
                                    (shadow, sram.STORE_BYTES)):
                offset = address - RAM
                assert cpu.mem_read(address, length) == ram[offset:offset + length]
            cpu.mem_write(RAM, bytes(ram))
            cpu.emu_start(core[15] | 1, denial, count=5_000_000)
            assert reset and not expired
            if bank and not observing:
                assert launches and keys == 2 * launches
            else:
                assert not keys and not launches
            ram[:] = cpu.mem_read(RAM, len(ram))

        if bank and not fault and command != RECOVER_FIRST:
            step = BankStep(boot, operation, slot, generation, data)
            exercise_bank(loader, image, DEVICE, history, tuple(steps), step, execute, cpu, cuts, physical=physical)
            if not observing:
                steps.append(step)
        elif packets and not fault and command != RECOVER_FIRST:
            from test_maintenance_authority import Step as HostStep, exercise_link
            step = HostStep(boot, operation, slot, generation, data)
            exercise_link(image, DEVICE, history, tuple(steps), step, execute)
            steps.append(step)
        else:
            cpu.emu_start(entry, denial, count=5_000_000)
        assert get(task) == 0 and cpu.reg_read(arm.UC_ARM_REG_PRIMASK)
        profile.finish("mw_board_start")
        bottom = linked["_thread_stackbottom"]
        assert cpu.mem_read(bottom - GUARD_BYTES, GUARD_BYTES) == b"\xa5" * GUARD_BYTES
        after = bytes(cpu.mem_read(shadow if loader and not bank else STORE, END - STORE))
        if loader:
            assert get(VTOR) == window
            if bank:
                assert prefix == cpu.mem_read(ROM, STORE - ROM)
            else:
                assert keys == launches == 0
        else:
            assert prefix == cpu.mem_read(ROM, STORE - ROM)
        assert get(RESET) == (0x0C000000 if fault == "stock" else history)
        if not fault:
            # HICK stays on. Set the PLL profile before enabling it and
            # bracket the switch with automatic stepping.
            assert transitions == [
                (CRM, 0x00010083), (CFG, CLOCK_144 & ~15), (CRM, 0x01030083),
                (MISC2, 0x3D), (CFG, CLOCK_144 & ~12), (MISC2, 0x0D),
            ], transitions
        if qualification and operation == "crash" and fault in ("", "cut", "sibling"):
            marker = cpu.mem_read(linked["MW_STORE_RETAINED"], 4)
            assert marker == (b"MWC1" if fault else bytes(4))
        if fault == "cut":
            assert bank and armed and not (reset or expired or polls)
            assert launches == 2 and keys == 4 and get(control_reg) == LOCK
            verify_interruption(DEVICE, history, BankStep(boot, operation, slot, generation, data),
                                cuts[-1], tuple(steps) if qualification else ())
        elif fault in BANK_FAULTS:
            assert expired and not reset and get(control_reg) == LOCK
            if fault == "program":
                assert keys == 4 and launches == feeds == 2 and after[PAGE - 2:PAGE] == b"\xff\xff"
            elif fault == "sibling":
                assert launches > 2 and after[-1] == 0 and after[slot * PAGE:(slot + 1) * PAGE] == expected
            else:
                assert keys == 2 and launches == int(fault == "erase") and feeds == 1
        elif fault:
            assert cpu.reg_read(arm.UC_ARM_REG_PC) == denial and not (keys or launches or armed or reset or expired), fault
            assert before == after
        else:
            assert reset and not expired and (observing or armed)
            if observing:
                assert not (armed or keys or launches or feeds or snapshot.remaining)
                assert before == after == cpu.mem_read(shadow, END - STORE)
                return after
            if loader and not bank:
                assert feeds >= 3 and get(control_reg) == LOCK
            else:
                assert keys == launches * 2 and feeds == launches + 1, (
                    command, keys, launches, feeds, expired, hex(cpu.reg_read(arm.UC_ARM_REG_PC)))
                assert after == cpu.mem_read(shadow, END - STORE)
            if caught:
                predicted = Step(boot, operation, slot, generation, data).apply(predicted)
                assert after == predicted
            assert after == before[:slot * PAGE] + expected + before[(slot + 1) * PAGE:]
            # Model the next independent observation after the ARM reset request.
            if not caught:
                outcome = owner.inspect(replace(current, sequence=boot + 1, store=after))
                assert outcome == "completed"
        return after

    blank = b"\xff" * (END - STORE)
    if qualification:
        # Each trial reconstructs only its reviewed predecessors. The
        # observation at either end never counts as a page transition.
        for index, fixture in enumerate(fixtures.PLAN):
            if observing != (fixture.operation == "observe"):
                continue
            steps = list(fixtures.PRIOR + fixtures.PLAN[1:index])
            predicted = blank
            for previous in steps:
                predicted = previous.apply(predicted)
            for fault in ("uid", "spent-token", "wrong-copy", "wrong-payload", "wrong-generation", "selector"):
                sequence = fixture.number - 1
                trial(predicted, fault=fault, selector=STORE - PAGE if fault == "selector" else None)
            if observing:
                sequence = fixture.number - 1
                trial(predicted[:PAGE - 2] + b"\xff\xff" + predicted[PAGE:], fault="bad-slot")
            else:
                sequence = fixture.number - 1
                trial(predicted, fault="cut")
                if fixture.operation == "crash":
                    sequence = fixture.number - 1
                    trial(predicted, fault="sibling")
            sequence = fixture.number - 1
            trial(predicted, history=PIN_POWER if fixture == fixtures.PLAN[-1] else nominal)
        peak = profile.peaks["mw_board_start"]
        assert peak["level"] != "error", peak
        print(f"{build} {qualification}: exact HID, refusals, readback and reset passed, stack {peak['bytes']}")
        return
    if caught:
        assert loader
        for flags in range(64):
            if flags << 26 not in (PIN_POWER, PIN_POWER | SOFTWARE):
                trial(blank, fault="history", history=flags << 26)
        for fault in stop_faults:
            trial(blank, fault=fault)
        if bank:
            for fault in ("protection", "unlock", "dirty"):
                trial(blank, fault=fault)
            for fault in BANK_FAULTS:
                trial(blank, fault=fault)
        saved = trial(blank, history=PIN_POWER)
        if bank:
            reject_selectors(trial, blank, saved)
        saved = trial(saved, 3)
        saved = trial(saved, 2, 2)
        saved = trial(saved, 4)
        trial(saved, 2, 3, replacement=SCSI)
        # Separate fixture with a known first halfword of an interrupted install.
        predicted = blank
        torn = trial(blank, fault="cut") if bank else saved[:2] + blank[2:]
        predicted = b"MW" + blank[2:]
        assert torn == predicted
        # A separate, explicitly approved spare-slot scenario on a fresh CPU.
        trial(torn, RECOVER_FIRST)
        if packets:
            assert len(steps) == 5
            print(f"{build} HID to Thumb: five single-use launches and stock returns passed")
        peak = profile.peaks["mw_board_start"]
        assert peak["level"] != "error", peak
        if bank:
            assert len(steps) == 5
            label = "device-address" if physical else "supervised"
            print(f"{build} {label} bank: six commits, five packet returns, 50 selector refusals, "
                  f"four controller faults, 15 cuts and one interrupted install, stack {peak['bytes']}, code end {loader.code_end:#x}")
            return
        print(f"{build} supervised SRAM: 62 histories and {len(stop_faults)} controls denied, "
              f"six commits in shadow only, stack {peak['bytes']}, code end {loader.code_end:#x}")
        return

    interruptions = HANDOFF_FAULTS if loader else HANDOFF_FAULTS + WITNESS_FAULTS

    def authorized(before, command=PROVISION, generation=1):
        for interruption in interruptions:
            trial(before, command, generation, interruption)
        return trial(before, command, generation)

    saved = authorized(blank)
    faults = (*REFUSALS, "absent", "mismatch", "replay", "guard", "crystal", "pll", "switch")
    if loader:
        faults += ("missing-boot", "active-owner")
    else:
        faults += ("lost-owner", "erase", "sibling", "program")
    for fault in faults:
        trial(blank, fault=fault)
    if loader:
        # Each of the six sticky flags is independent. Even an otherwise
        # valid fictional grant must fail on every non-software-only mask.
        for flags in range(64):
            history = flags << 26
            if history != SOFTWARE:
                trial(blank, fault="history", history=history)
        for history in (1 << 26, 0x0C000000, SOFTWARE):
            trial(blank, fault="inert", history=history)
        print(f"{build} guarded handoff: 63 reset histories and three inert placements refused")
    saved = authorized(saved, 3)
    saved = authorized(saved, 2, 2)
    both = authorized(saved, 4)
    authorized(saved[:2] + blank[2:], RECOVER_FIRST)
    if restart_board is not None:
        # The board model and the foreground only exchange store bytes.
        # The last critical append must follow the archive, without reusing
        # its page or overwriting either settings slot.
        archived = restart_board(both, warm=True)
        from emulate_store import crash_record
        _, record = crash_record(2)
        assert archived == both[:9 * PAGE] + record + both[10 * PAGE:]
        restored = trial(archived, 2, 3, replacement=SCSI)
        appended = trial(restored, 3, 3)
        final = trial(appended, 4, 2)
        restart_board(final, warm=False)
        # Pass only simulated NOR across the language boundary. The host
        # test independently recovers both settings slots and FAT reports.
        path = app / "cold-store.bin"
        path.write_bytes(final)
        crate = Path(__file__).resolve().parents[2] / "crates/core"
        result = run("env", f"MW_BOARD_STORE={path.resolve()}", "cargo", "test", "--frozen",
                     "--target-dir", app / "cold-host", "--test", "settings_walkthrough", "--",
                     "--ignored", "--exact", "mount_after_board_rollback", cwd=crate)
        if "test result: ok. 1 passed;" not in result:
            raise RuntimeError("missing cold-store diagnostic walkthrough")
        print(f"{build} cold-store FAT: both event snapshots, crash, active settings, backup and regeneration passed")
        print(f"{build} shared board and foreground: warm archive, rollback, both appends and cold USB passed")
    peak = profile.peaks["mw_board_start"]
    assert peak["level"] != "error", peak
    label = "guarded SRAM" if loader else "board address"
    print(f"{build} {label} authority: {len(OPERATIONS) * len(interruptions)} interrupted or changed offers denied")
    print(f"{build} {label} replay: five commands, {len(faults)} faults, "
          f"{len(image)} B image, {linked['_ebss'] - RAM} B static, stack {peak}")
