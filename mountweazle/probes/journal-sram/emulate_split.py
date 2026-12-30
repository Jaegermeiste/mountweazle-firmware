# SPDX-License-Identifier: MIT
"""Exercise the retained foreground loop against synthetic PMA, with modeled USBD registers."""
import os
import struct

import unicorn as uc
from unicorn import arm_const as arm

from emulate_services import ARGS, WORD
from size_layout import run
from stack_profile import Profile, IRQ_BYTES, THREAD_BYTES, GUARD_BYTES

FLOPPY, DIAGNOSTIC = 1, 2
BOTH = FLOPPY | DIAGNOSTIC
CLASS_RESET, BUS_RESET, LATE, HOLD_CONSOLE = 4, 8, 16, 32
# Expected toggle writes, independent of the register planner.
FIRST_IN, SECOND_IN = 0x8094, 0x8096 << 16
FIRST_OUT, SECOND_OUT = 0x9085, 0x9087 << 16
RESET_FLOPPY = 64
PMA_BYTES = 592
RX_SIZE = 0x8400
# Validation and initial record checksums cost more than a single poll.
STARTUP_STEPS = 2_000_000
POLL_STEPS = 100_000
# Regression ceilings in executed Thumb instructions. No timing conversion.
HANDLER_LIMIT = 64
HANDLER_BYTES = 64
RESUME_LIMIT = 64
CONTROL_LIMIT = 2500
SERVICE_LIMIT = 8192


def verify_split(build, app, linked, base, capacity, ram, ram_bytes, *, writable=False, diagnostic_ram=False, traces_only=None):
    binary = app / "split.bin"
    run("arm-none-eabi-objcopy", "-O", "binary", app / "services.elf", binary)
    image = binary.read_bytes()
    assert len(image) == linked["_ldat"] + linked["_edat"] - linked["_sdat"] - base
    assert len(image) <= capacity
    for name in ("mw_split_stage_in", "mw_split_read_out", "mw_split_plan"):
        assert base < linked[name] < base + len(image)
    peaks = {}
    saved = bytearray() if "mw_store_poll" in linked else None
    if saved is not None and not traces_only:
        from emulate_busy import verify_busy
        run("arm-none-eabi-objcopy", "--dump-section", ".window=busy.bin",
            "services.elf", cwd=app)
        reset_flags = verify_busy((app / "busy.bin").read_bytes(), linked)
    restart_board = None
    selectors = (2, 0, 1, 3) if saved is not None else (2, 0, 1)
    for selector in ((0,) if writable or traces_only else selectors):
        profile = Profile(linked["_thread_stacktop"], run("arm-none-eabi-nm", "-nC", app / "services.elf"))
        folder = traces_only or os.getenv("MW_TRACE_REPORT")
        timeline = None
        if folder and selector == 0 and saved is None and not writable and not diagnostic_ram:
            from profile_events import Timeline
            timeline = Timeline()
        # The pairs create fresh CPUs and supply their own store state.
        if not traces_only or timeline:
            exercise(image, linked, base, capacity, ram, ram_bytes, selector, peaks, profile,
                     writable, diagnostic_ram, saved, timeline=timeline)
        if timeline:
            timeline.save(folder, build)
            if traces_only:
                return
        if saved is not None and selector == 0:
            import emulate_store
            from emulate_maintenance import verify_maintenance
            from zlib import crc32
            siblings = []
            captured = []
            diagnostics = None
            if folder:
                from profile_trace import Symbols
                symbols = Symbols(run("arm-none-eabi-nm", "-nSC", app / "services.elf"))
                diagnostics = folder, build, symbols

            # Preserve this foreground link and profile across the temporary
            # board link. Each invocation still constructs fresh CPU and RAM.
            def archive(pages, profile=profile):
                mailbox, record = emulate_store.crash_record(2)
                expected = bytearray(pages)
                expected[9 * emulate_store.PAGE:10 * emulate_store.PAGE] = record
                return exercise(image, linked, base, capacity, ram, ram_bytes, 1, peaks, profile,
                                False, False, pages, restart=(2, crc32(emulate_store.UFI)),
                                archive=(mailbox, expected, False))

            def restart_board(pages, *, warm, profile=profile):
                if warm:
                    return bytes(archive(pages))
                exercise(image, linked, base, capacity, ram, ram_bytes, 0, peaks, profile,
                         False, False, pages, restart=(3, crc32(emulate_store.SCSI)), cold_archive=True)
                profile.report(build, "store-scsi")

            replays = verify_maintenance(image, linked, profile, siblings, diagnostics,
                                         archive=archive, pairs_only=bool(traces_only))
            if traces_only:
                # The generator must finish without producing any restart cases.
                if next(replays, None) is not None:
                    raise RuntimeError("unexpected restart in profiler job")
                return
            # Run the shared persistence check on the foreground link only.
            from emulate_continuity import verify_continuity

            def boot_store(pages, mode, **options):
                return exercise(image, linked, base, capacity, ram, ram_bytes, mode,
                                peaks, profile, False, False, pages, **options)

            verify_continuity(boot_store, reset_flags)
            for pages, watchdog, expected in replays:
                # A first installation can also activate UFI at generation 1.
                generation, payload = expected
                # A torn page with no committed sibling must boot CDC-only.
                mode = 2 if payload is None else int(payload == emulate_store.UFI)
                pair = exercise(image, linked, base, capacity, ram, ram_bytes, mode,
                                peaks, profile, False, False, pages, restart=(generation, crc32(payload or b"")),
                                reset_flags=reset_flags if watchdog else 0)
                if mode == 2 and pair:
                    captured.append(pair)
            assert len(captured) == 1
            # Give the two slots different contents to detect ordering and
            # truncation errors even when both real cuts left only "MW".
            for pages, reason, watchdog in emulate_store.evidence_controls(saved):
                exercise(image, linked, base, capacity, ram, ram_bytes, 2, peaks, profile,
                         False, False, pages, restart=(0, 0), evidence=reason,
                         reset_flags=reset_flags if watchdog else 0)
            from settings_evidence import preserve
            preserve(build, captured[0])
            assert len(siblings) == 4
            for blocked, snapshot in siblings:
                exercise(image, linked, base, capacity, ram, ram_bytes, 0, peaks, profile,
                         False, False, snapshot, restart=(1, crc32(emulate_store.SCSI)), blocked=blocked)
                updated = exercise(image, linked, base, capacity, ram, ram_bytes, 0, peaks, profile,
                                   False, False, snapshot, restart=(1, crc32(emulate_store.SCSI)),
                                   degraded=blocked)
                exercise(image, linked, base, capacity, ram, ram_bytes, 1, peaks, profile,
                         False, False, updated, restart=(2, crc32(emulate_store.UFI)), degraded=blocked)
            print("Degraded journals: four crash and settings trials plus four activation boots passed")
            print("Foreground isolation: four same-boot sibling commits and USB checks passed")
            # Each exercise creates a new CPU and RAM. Include restart stack
            # peaks in the writing scenario and keep its saved NOR untouched.
            for snapshot, generation, crc in emulate_store.restart_cases(saved):
                exercise(image, linked, base, capacity, ram, ram_bytes, int(generation == 2),
                         peaks, profile, False, False, snapshot, restart=(generation, crc))
                exercise(image, linked, base, capacity, ram, ram_bytes, int(generation == 2),
                         peaks, profile, False, False, snapshot, restart=(generation, crc),
                         reset_flags=reset_flags)
            print("Thumb settings: 10 cold and 10 watchdog recovery boots passed")
        if saved is not None and selector == 3:
            import emulate_store
            for snapshot, case in emulate_store.archive_cases(saved):
                exercise(image, linked, base, capacity, ram, ram_bytes, 1, peaks, profile,
                         False, False, snapshot, archive=case)
                exercise(image, linked, base, capacity, ram, ram_bytes, 1, peaks, profile,
                         False, False, snapshot, archive=case, reset_flags=reset_flags)
            print("Thumb critical archive: 7 normal and 7 quarantined boots passed")
        protocol = ("scsi", "ufi", "cdc-only", "full")[selector]
        if saved is not None:
            protocol = "store-" + protocol
        # Report the store SCSI peaks only after the shared cold boot.
        if saved is None or selector != 0:
            profile.report(build, "diagnostic-ram" if diagnostic_ram else "scsi-ram" if writable else protocol)
    print(f"Thumb split peaks {peaks} B, thread budget "
          f"{linked['_thread_stacktop'] - linked['_thread_stackbottom']} B")

    return restart_board


def exercise(image, linked, base, capacity, ram, ram_bytes, selector, peaks, profile, writable, diagnostic_ram, saved, restart=None, archive=None, reset_flags=0, blocked=None, degraded=None, evidence=None, timeline=None, cold_archive=False, continuation=None):
    ufi = selector == 1
    cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
    cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
    cpu.mem_map(base, capacity, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
    cpu.mem_write(base, image)
    cpu.mem_map(ram, ram_bytes, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    cpu.mem_write(linked["_sdat"], image[linked["_ldat"] - base:])
    # Startup returns before foreground execution on the same thread stack.
    for role, size in (("thread", THREAD_BYTES), ("irq", IRQ_BYTES)):
        low = linked[f"_{role}_stackbottom"]
        guard = linked[f"_{role}_guard"]
        assert linked[f"_{role}_stacktop"] - low == size
        assert guard % GUARD_BYTES == 0 and low - guard == GUARD_BYTES
    assert linked["_irq_stacktop"] == linked["_thread_guard"]
    top = linked["_thread_stacktop"]
    bottom = linked["_thread_stackbottom"]
    pma = linked["u_buf"]
    state = linked["mw_split_storage"]
    log = linked["mw_log_storage"]
    assert pma + 2 * PMA_BYTES <= ram + ram_bytes
    assert top <= state < log < pma
    if writable or saved is not None:
        start = linked["mw_split_buffers"]
        end = linked["mw_split_buffer_end"]
        assert linked["mw_upper_start"] < start < end < linked["mw_upper_end"]
        cpu.mem_map(start, linked["mw_upper_end"] - start, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        cpu.mem_write(end, b"GUARD")
    else:
        assert top <= linked["mw_split_buffers"] < state
    assert all(address % 8 == 0 for address in (state, log, bottom, top))
    lowest = top

    instructions = 0
    in_handler = False
    irq_top = linked["_irq_stacktop"]

    def observe(machine, _pc, _size, _data):
        nonlocal lowest, instructions
        instructions += 1
        current = machine.reg_read(arm.UC_ARM_REG_SP)
        if in_handler:
            assert irq_top - IRQ_BYTES <= current <= irq_top
            profile.handler_bytes = max(profile.handler_bytes, irq_top - current)
        else:
            profile.sample(current, _pc)
        lowest = min(lowest, current)

    cpu.hook_add(uc.UC_HOOK_CODE, observe)

    def call(name, *args, fatal=False, workload=None):
        nonlocal lowest, instructions, in_handler
        instructions = 0
        in_handler = name == "mw_split_irq"
        entry = irq_top if in_handler else top
        if name == "mw_split_service":
            # Fifth AAPCS argument, retaining public-interface alignment.
            entry -= 8
            cpu.mem_write(entry, WORD.pack(args[-1]))
            args = args[:-1]
        lowest = entry
        profile.begin()
        cpu.reg_write(arm.UC_ARM_REG_SP, entry)
        cpu.reg_write(arm.UC_ARM_REG_LR, base | 1)
        assert len(args) <= len(ARGS)
        for register, value in zip(ARGS, args):
            cpu.reg_write(register, value)
        steps = STARTUP_STEPS if name in ("mw_split_init", "mw_store_poll", "mw_store_evidence") else POLL_STEPS
        until = linked["mw_crash_stop"] & ~1 if fatal else base
        cpu.emu_start(linked[name] | 1, until, count=steps)
        if timeline:
            timeline.advance(instructions)
        if fatal:
            assert cpu.reg_read(arm.UC_ARM_REG_PC) == until
            profile.finish(name + "_fault")
            return
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == base, (name, hex(cpu.reg_read(arm.UC_ARM_REG_PC)), top - lowest)
        assert cpu.reg_read(arm.UC_ARM_REG_SP) == entry
        key = workload or name
        profile.instructions[key] = max(profile.instructions.get(key, 0), instructions)
        if in_handler:
            profile.handler_calls += 1
            assert instructions <= HANDLER_LIMIT and profile.handler_bytes <= HANDLER_BYTES
        else:
            profile.finish(name)
            peaks[name] = max(peaks.get(name, 0), top - lowest)
        return cpu.reg_read(ARGS[0])

    def word(index, value):
        cpu.mem_write(pma + WORD.size * index, WORD.pack(value))

    def inject(offset, count, packet):
        for pos in range(0, len(packet), 2):
            word((offset + pos) // 2, int.from_bytes(packet[pos:pos+2], 'little'))
        word(count, RX_SIZE | len(packet))

    def packet(offset, count):
        size, = WORD.unpack(cpu.mem_read(pma + count * WORD.size, WORD.size))
        assert size <= 64
        return b"".join(cpu.mem_read(pma + 2 * (offset + pos), 2)
                        for pos in range(0, size, 2))[:size]

    # The stackless reset entry must refuse to paint with IRQs enabled.
    assert call("mw_split_paint") == 0
    cpu.reg_write(arm.UC_ARM_REG_PRIMASK, 1)
    assert call("mw_split_paint") == 1
    cpu.reg_write(arm.UC_ARM_REG_PRIMASK, 0)
    start = linked["_irq_guard"]
    assert cpu.mem_read(start, top - start) == WORD.pack(0xa55ac33c) * ((top - start) // WORD.size)
    # MaybeUninit must work with stale SRAM as well as a zero-filled BSS.
    # The final reservation ends at u_buf. Confirm the first PMA word survives.
    cpu.mem_write(log, bytes([0x55 if ufi else 0xaa]) * (pma - log))
    sentinel = b"edge"
    cpu.mem_write(pma, sentinel)
    boot = selector
    if saved is not None or "mw_crc_model" in linked:
        from emulate_busy import RESET
        cpu.mem_map(RESET & ~4095, 4096)
    if "mw_crc_model" in linked:
        import emulate_crc
        emulate_crc.install(cpu)
    if saved is not None:
        import emulate_store
        cpu.mem_write(RESET, struct.pack("<I", reset_flags))
        boot = emulate_store.start(cpu, 1 if restart else selector, saved)
    if reset_flags or (restart and selector == 2):
        def reject_write(emu, access, address, size, value, data):
            raise AssertionError(f"recovery wrote NOR at {address:#x}")
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, reject_write, begin=emulate_store.NOR,
                     end=emulate_store.MAILBOX - 1)
    assert call("mw_split_init", state, log, boot, linked["mw_split_buffers"]) == 1
    assert cpu.mem_read(pma, len(sentinel)) == sentinel
    for index, offset in ((0, 64), (2, 128), (4, 192), (10, 208), (12, 272),
                          (16, 336), (22, 400), (24, 464), (30, 528)):
        word(index, offset)
    for offset, count, tag, width in ((400, 23, FLOPPY, 12 if ufi else 6),
                                      (528, 31, DIAGNOSTIC, 6)):
        inject(offset, count, struct.pack("<4sIIBBB16s", b"USBC", tag, 36, 128,
                                          0, width, b"\x12\0\0\0\x24"))
    inject(208, 11, b"STATUS\n")

    frame = pma + 2 * PMA_BYTES
    registers = struct.Struct("<I12H")
    assert frame + registers.size <= ram + ram_bytes
    armed_in = [False, False]
    console = [False, False]

    # Model rc_w0 CTR and toggle-on-write STAT/DTOG independently of C.
    usbd = 0x40005c00
    registers_base = usbd & ~4095
    port = usbd - registers_base
    cntr = port + 0x40
    istr = port + 0x44
    peripheral = {}

    # Model a source held high across exception return even after CNTR
    # masking. Only the dedicated NVIC bit may change. A peer stays enabled.
    usb_low, peer_irq = 1 << 20, 1 << 19
    nvic = usb_low | peer_irq

    pending_vectors = peer_irq

    servicing = False

    def vector_read(_cpu, offset, size, _user):
        assert offset == 0x200 and size == 4 and not in_handler
        return pending_vectors

    def vector_write(_cpu, offset, size, value, _user):
        nonlocal nvic, pending_vectors
        assert size == 4 and value == usb_low
        if servicing:
            assert cpu.reg_read(arm.UC_ARM_REG_PRIMASK) == 1
        if offset == 0x280:
            assert not in_handler and nvic == peer_irq and peripheral[cntr] == 0
            assert pending_vectors & usb_low and not peripheral[istr] & 0xc400
            # A pulse just before the clear is lost at NVIC but remains
            # visible in ISTR. Make the handler prove it restores delivery.
            peripheral[istr] |= peripheral.pop("at_clear", 0)
            if "racing_tx" in peripheral:
                latch_completion(peripheral.pop("racing_tx"))
            pending_vectors &= ~value
            peripheral[istr] |= peripheral.pop("after_clear", 0)
        elif offset == 0x200:
            assert not in_handler and peripheral[istr] & 0xc400
            pending_vectors |= value
        elif in_handler:
            assert offset == 0x180 and nvic & usb_low
            nvic &= ~value
        else:
            assert offset == 0x100 and not nvic & usb_low
            nvic |= value

    cpu.mmio_map(0xe000e000, 4096, vector_read, None, vector_write, None)

    def read_register(_cpu, offset, size, _user):
        assert size == 4
        if in_handler:
            assert offset in (cntr, istr)
        current = peripheral[offset]
        if offset == istr and peripheral.pop("transient_ep0", False):
            # Replay the live idle-poll mismatch. EP0 itself has no CTR.
            assert not peripheral[port] & 0x8080
            assert current in (0x8004, 0x8006, 0, 0x400, 0x4000, 0x8300)
            return 0x8300
        if servicing and offset == istr and "capture_peer" in peripheral:
            # A different CTR wins priority after the dispatcher samples
            # ISTR. The original EPR still owns its unacknowledged packet.
            peer = peripheral.pop("capture_peer")
            selected = peripheral["selected"]
            latch_completion(peer)
            peripheral.update(selected=selected, after=peripheral[istr])
        return current

    def write_register(_cpu, offset, size, value, _user):
        assert size == 4
        if in_handler:
            assert offset == cntr
        if offset == cntr:
            peripheral[cntr] = value
            peripheral[istr] |= peripheral.pop("late", 0)
            return
        if offset == port + 0x4c:
            assert 128 <= value < 256
            peripheral[offset] = value
            return
        old = peripheral[offset]
        if peripheral.get("live") and offset == port + 4:
            assert value in (0x8691, 0x8601)
        elif offset == port:
            assert value & 0x070f == 0x200 and not value & 0x4040
            assert value & 0x8080 == ~old & 0x8080
            assert cpu.mem_read(pma + 12, 4) == WORD.pack(RX_SIZE)
        elif offset == peripheral.get("drain"):
            assert value & 0x4040 == 0 and value & 15 == old & 15
            if peripheral.get("race"):
                peripheral["race"] = False
                old ^= 0xd000 if old & 0x3000 else 0xd0
            if peripheral.get("stuck"):
                return
        elif value & 0x8080 == 0x8080:
            assert peripheral.get("live") and not peripheral[istr] & 0x4400
            assert offset == port + 4 * (value & 15)
            if peripheral.get("clear") == offset:
                mask = 0x7000 if value & 15 in (5, 7) else 0x70
                assert (old ^ value) & mask == (mask & 0x2020)
            else:
                assert (value & 0x7070) in (0x10, 0x1000, 0x30, 0x3000)
            if value & 0x7070 == 0x1000:
                count = (value & 15) * 4 + 3
                assert cpu.mem_read(pma + 4 * count, 4) == WORD.pack(RX_SIZE)
        else:
            assert offset == peripheral["selected"]
            assert value == (old & 15) | (0x8080 ^ (old & 0x8080))
        peripheral[offset] = ((old & value & 0x8080) | ((old ^ value) & 0x7070)
                              | (value & 0x070f))
        if value & 0x8080 == 0x8080 and "publish_fault" in peripheral:
            peripheral["after"] = peripheral.pop("publish_fault")
        if offset == port or peripheral[istr] != 0x8010:
            peripheral[istr] = peripheral["after"]
        elif peripheral.get("drain_fault"):
            peripheral[istr] |= peripheral.pop("drain_fault")

    cpu.mmio_map(registers_base, 4096, read_register, None, write_register, None)

    def capture(pending, status, after=0):
        selected = port + 4 * (status & 15)
        peripheral.update({istr: status, selected: pending, "selected": selected, "after": after})
        return call("mw_split_capture", usbd, status, 0, 0)

    def irq(pending, stopped):
        status = 0x8000 | (pending & 15) | (16 if pending & 0x8000 else 0)
        assert capture(pending, status) == pending | (stopped << 16)
        return pending, stopped

    for status in (0x15, 0x8010, 0x8015 | 0x400, 0xc015, 0x8005, 0x801f):
        assert not capture(0xa005, status)
    for invalid in (0x2005, 0xa007, 0xa805, 0xb005, 0xa085, 0xa105):
        assert not capture(invalid, 0x8015)
    for fault in (0x400, 0x4000):
        assert not capture(0xa005, 0x8015, fault)

    def completion(index):
        # Alternate DTOG across transactions. Only the addressed CTR clears.
        toggle = (turn.sequence & 1)
        if armed_in[index]:
            stopped = 0x24 + 2 * index + (toggle << 6)
            return irq(stopped | 0x80, stopped)
        stopped = 0x2005 + 2 * index + (toggle << 14)
        return irq(stopped | 0x8000, stopped)

    def turn(flags, expected, override=None, hold=None, bad_rx=False):
        turn.sequence += 1
        if timeline and flags & BUS_RESET:
            timeline.emit("bus-reset")
        if timeline and flags & (CLASS_RESET | RESET_FLOPPY):
            timeline.emit("bot-reset")
        primary = completion(0) if flags & FLOPPY else (0, 0)
        secondary = completion(1) if flags & DIAGNOSTIC else (0, 0)
        captures = []
        for index, (stopped, ctr) in enumerate(((0x2002, 0x8000), (0x23, 0x80))):
            if flags & HOLD_CONSOLE or hold == index:
                captures.extend((0, 0))
            else:
                pending = stopped | ctr if console[index] else 0
                captures.extend(irq(pending, stopped) if pending else (0, stopped))
        if bad_rx:
            captures[0] = 0x2082
        cpu.mem_write(frame, registers.pack(flags & ~(BOTH | HOLD_CONSOLE),
                                           *(override or primary), *secondary, *captures, 0, 0, 0, 0))
        actual = call("mw_measure_split", state, log, pma, frame)
        assert actual == expected, (ufi, flags, hex(actual), hex(expected))
        if flags & BUS_RESET:
            console[:] = [False, False]
            armed_in[:] = [False, False]
            return
        plans = registers.unpack(cpu.mem_read(frame, registers.size))[-2:]
        for index, (write, arm_word) in enumerate(zip(plans, (0x9082, 0x8093), strict=True)):
            if flags & HOLD_CONSOLE or hold == index:
                assert not write
            else:
                assert write in (0, arm_word), hex(write)
                console[index] = bool(write)
        if flags & RESET_FLOPPY:
            armed_in[0] = False
        if flags & CLASS_RESET:
            armed_in[1] = False
        for index, mask in enumerate((0xffff, 0xffff0000)):
            if actual & mask:
                armed_in[index] = (actual & mask) == (FIRST_IN, SECOND_IN)[index]

    # Integrated path: only ISTR, EPRs and packet bytes are supplied by
    # the host. No fabricated foreground snapshots or returned plan unpacking.
    def ep(index):
        return port + 4 * index

    enabled, unrelated = 0xc400, 0x0800
    wrap_events = False

    def step(expected=1, workload="foreground"):
        nonlocal pending_vectors, servicing
        endpoint = peripheral[istr] & 15 if peripheral[istr] & 0x8000 else None
        if timeline and peripheral[istr] & 0x400:
            timeline.emit("bus-reset")
        if not wrap_events or not peripheral[istr] & 0x8000:
            result = call("mw_split_turn", state, log, pma, usbd, workload=workload)
            if timeline:
                timeline.emit("foreground", endpoint=endpoint)
            assert result == expected, (ufi, peripheral, result, expected)
            return

        # Simulate exception acceptance followed by re-pending while held.
        assert peripheral[cntr] == enabled and nvic == peer_irq | usb_low
        pending_vectors = peer_irq
        if timeline:
            timeline.emit("irq", endpoint=endpoint)
        token = call("mw_split_irq", usbd)
        if timeline:
            timeline.emit("published", endpoint=endpoint)
        total = instructions
        assert token == enabled and peripheral[cntr] == 0
        assert nvic == peer_irq and peripheral[istr] & 0x8000
        pending_vectors |= usb_low
        prior = cpu.reg_read(arm.UC_ARM_REG_PRIMASK)
        servicing = True
        result = call("mw_split_service", state, log, pma, usbd, token, workload=workload)
        servicing = False
        if timeline:
            timeline.emit("foreground", endpoint=endpoint)
        assert result == expected, (ufi, peripheral, result, expected)
        assert cpu.reg_read(arm.UC_ARM_REG_PRIMASK) == prior
        assert peripheral[cntr] == (enabled if expected else 0)
        assert nvic == peer_irq | (usb_low if expected else 0)
        assert pending_vectors == peer_irq | (0 if expected == 1 else usb_low)
        total += instructions
        key = "irq_service_" + workload
        profile.instructions[key] = max(profile.instructions.get(key, 0), total)
        assert total <= (SERVICE_LIMIT if workload == "foreground" else CONTROL_LIMIT), (key, total)

    def configure(enumerate_device=False):
        nonlocal nvic
        nvic = usb_low | peer_irq
        peripheral.clear()
        peripheral.update({"live": True, istr: 0, "after": 0, port: 0x3220,
                           cntr: enabled})
        word(3, RX_SIZE)
        for index in range(2, 8):
            peripheral[ep(index)] = index | (0x2000 if index in (2, 5, 7) else 0x20)
        if enumerate_device:
            peripheral[ep(1)] = 0x621
            peripheral[port + 0x4c] = 128
            assert call("mw_split_attach", state) == 1
            if timeline:
                timeline.emit("attach")
            step()
            assert peripheral[ep(5)] == 0x2005
            return
        step()
        for index in (2, 5, 7):
            assert peripheral[ep(index)] == index | 0x3000

    def latch_completion(index, after=0):
        address = ep(index)
        receive = index in (2, 5, 7)
        shift = 12 if receive else 4
        assert peripheral[address] & (3 << shift) == 3 << shift
        peripheral[address] ^= 5 << shift  # VALID to NAK and new DATA toggle
        peripheral[address] |= 0x8000 if receive else 0x80
        peripheral.update({istr: 0x8000 | index | (16 if receive else 0),
                           "selected": address, "after": after})

    def complete(index, after=0, expected=1):
        latch_completion(index, after)
        if timeline:
            timeline.emit("bot" if index in (4, 5, 6, 7) else "cdc", endpoint=index)
        step(expected)

    # Configured control pipe, without direct setup or status callbacks.
    def control_event(data=None, setup=False, stale=False, expected=1):
        if timeline and setup:
            timeline.emit("setup", endpoint=0, setup=list(data[:2]))
        receive = data is not None
        if receive:
            inject(128, 3, data)
        peripheral[port] = (0x2220 | (0x8000 if receive else 0x80)
                            | (0x800 if setup else 0) | (0x80 if stale else 0))
        peripheral[istr] = 0x8010 if receive else 0x8000
        step(expected, "setup" if setup else "control_completion")
        if expected:
            assert not peripheral[port] & 0x8880
        return peripheral[port]

    def command(kind, code, index, length=0, **options):
        if kind == 2:
            peripheral["clear"] = ep(index & 15)
        try:
            return control_event(struct.pack("<BBHHH", kind, code, 0, index, length),
                                 setup=True, **options)
        finally:
            peripheral.pop("clear", None)

    def ack():
        assert packet(64, 1) == b""
        assert control_event() == 0x3220

    def response(expected):
        assert packet(64, 1) == expected
        assert control_event() == 0x3220
        assert control_event(b"") == 0x3220

    send, stall = 0x2230, 0x1210
    turn.sequence = 0
    def export_pair(allowed):
        def invoke(address):
            result = call("mw_store_evidence", state, log, address)
            assert instructions <= emulate_store.SUBMIT_LIMIT, instructions
            return result

        return emulate_store.verify_export(cpu, invoke, allowed)

    if selector == 2:
        if restart:
            if evidence is None:
                # The two captured first-halfword cuts differ only in slot one.
                evidence = "both" if saved[emulate_store.PAGE:][:2] == b"MW" else "one"
            original = export_pair(evidence == "both")
        # Start with unavailable storage. Repeated enumeration must keep both
        # BOT pairs at NAK even with valid stale CBWs in the packet banks.
        for part in (b"RECO", b"RECOVER\n"):
            turn(BUS_RESET, 1)
            configure(True)
            assert control_event(bytes([0, 5, 7, 0, 0, 0, 0, 0]), setup=True) == send
            ack()
            assert control_event(bytes([128, 6, 0, 2, 0, 0, 255, 0]), setup=True) == send
            descriptor = packet(64, 1)
            assert control_event() == send
            descriptor += packet(64, 1)
            assert len(descriptor) == 75 and descriptor[:5] == bytes([9, 2, 75, 0, 2])
            assert control_event() == control_event(b"") == 0x3220
            assert control_event(bytes([0, 9, 1, 0, 0, 0, 0, 0]), setup=True) == send
            ack()
            complete(1)
            for interface in (2, 3):
                assert command(0xa1, 0xfe, interface, 1) == stall
                assert command(0x21, 0xff, interface) == stall
            for address in (0x84, 5, 0x86, 7):
                assert command(0x82, 0, address, 2) == stall
                assert command(2, 1, address) == stall
            assert command(0x82, 0, 2, 2) == send
            response(bytes(2))
            inject(208, 11, part)
            complete(2)
            step()
            if part.endswith(b"\n"):
                assert packet(272, 13) == b"diagnostics requested for next attach\r\n"
                complete(3)
            else:
                assert peripheral[ep(3)] & 0x30 == 0x20
            for index in (4, 5, 6, 7):
                assert peripheral[ep(index)] == index | (0x2000 if index % 2 else 0x20)
        turn(BUS_RESET, 1)
        if restart:
            assert export_pair(evidence == "both") == original
            assert cpu.mem_read(emulate_store.NOR, len(saved)) == saved
            print("Recovery evidence across resets:", evidence, len(original))
        print("Thumb CDC-only recovery passed")
        return original if restart else None

    if writable:
        def secondary_halt():
            return registers.unpack(cpu.mem_read(frame, registers.size))[-4]

        if diagnostic_ram:
            exercise_diagnostic_ram(turn, inject, packet, console, cpu, linked)
            turn(BUS_RESET, 1)
            configure()
            wrap_events = True
            exercise_editor_irq(complete, inject, packet)
        else:
            exercise_writes(turn, inject, packet, secondary_halt, console)
        assert cpu.mem_read(end, 5) == b"GUARD"
        return

    if saved is not None:
        def store_usb():
            turn(BOTH, FIRST_IN | SECOND_IN)
            assert packet(336, 17)[16:32] == b"SYNTHETIC 1.44M "
            assert packet(464, 25)[16:32] == b"DIAGNOSTIC RAM  "
            turn(BOTH, FIRST_IN | SECOND_IN)
            turn(BOTH, FIRST_OUT | SECOND_OUT)

        def store_turn(command, mailbox, journal):
            role = "journal" if journal else "settings"
            if command in (7, 11):
                role = "archive_scan"
            result = call("mw_store_poll", state, log, command, mailbox, workload=role)
            if command in (7, 11):
                limit = emulate_store.ARCHIVE_LIMIT
            elif journal:
                limit = emulate_store.JOURNAL_LIMIT
            elif command == 2:
                limit = emulate_store.SUBMIT_LIMIT
            else:
                limit = emulate_store.SETTINGS_LIMIT
                peaks = profile.instructions
                peaks["settings_progress"] = max(peaks.get("settings_progress", 0), instructions)
            assert instructions <= limit, (role, command, result, instructions)
            return result

        def advance_clock(seconds):
            assert call("mw_split_tick", state, log, seconds) == 1

        if reset_flags:
            # Quarantine must outlive both clearing reset history and a USB
            # bus reset. Keep pending evidence for a later authorized boot.
            cpu.mem_write(RESET, bytes(4))
            if archive is not None:
                cpu.mem_write(linked["MW_STORE_RETAINED"], archive[0])
            for _ in range(2):
                for command in (1, 2, 3, 4):
                    assert store_turn(command, emulate_store.MAILBOX, False) == 0
                assert store_turn(7, emulate_store.MAILBOX, False) == 4
                turn(BUS_RESET, 1)
            assert cpu.mem_read(emulate_store.NOR, len(saved)) == saved
            if archive is not None:
                assert cpu.mem_read(linked["MW_STORE_RETAINED"], len(archive[0])) == archive[0]
                store_usb()
                assert cpu.mem_read(end, 5) == b"GUARD"
                return
        if restart:
            generation, crc = restart
            assert not export_pair(False)
            assert store_turn(5, emulate_store.MAILBOX, False) == generation
            assert store_turn(6, emulate_store.MAILBOX, False) == crc
            assert cpu.mem_read(emulate_store.NOR, len(saved)) == saved
        if archive is not None:
            emulate_store.archive_replay(cpu, linked["MW_STORE_RETAINED"], store_turn, archive)
            store_usb()
            assert cpu.mem_read(end, 5) == b"GUARD"
            return cpu.mem_read(emulate_store.NOR, len(saved))
        if cold_archive:
            # No retained mailbox is injected on the cold boot. Discovery
            # must find nothing to retire and must leave the archive alone.
            assert cpu.mem_read(linked["MW_STORE_RETAINED"], 4) == bytes(4)
            assert store_turn(7, emulate_store.MAILBOX, False) == 1
        if restart:
            store_usb()
            assert cpu.mem_read(emulate_store.NOR, len(saved)) == saved
            if continuation is not None:
                result = continuation(cpu, store_turn, store_usb, advance_clock)
                assert cpu.mem_read(end, 5) == b"GUARD"
                return result
            if degraded is not None:
                pages = emulate_store.degraded_replay(cpu, linked["MW_STORE_RETAINED"], store_turn,
                                                       degraded, saved, generation == 2)
                store_usb()
                assert cpu.mem_read(end, 5) == b"GUARD"
                return pages
            if blocked is not None:
                emulate_store.sibling_replay(cpu, store_turn, blocked, saved)
                store_usb()
            assert cpu.mem_read(end, 5) == b"GUARD"
            return

        emulate_store.replay(cpu, store_turn, selector, saved, store_usb, advance_clock)
        assert cpu.mem_read(end, 5) == b"GUARD"
        if not ufi:
            return

    for delayed in (False, True):
        turn(BOTH, FIRST_IN | SECOND_IN)
        assert packet(336, 17)[16:32] == b"SYNTHETIC 1.44M "
        assert packet(464, 25)[16:32] == b"DIAGNOSTIC RAM  "
        if delayed:
            turn(DIAGNOSTIC, SECOND_IN)
            turn(FLOPPY, FIRST_IN)
        else:
            turn(BOTH, FIRST_IN | SECOND_IN)
        assert packet(272, 13) == b"journal idle\r\n"
        for offset, count, tag in ((336, 17, FLOPPY), (464, 25, DIAGNOSTIC)):
            assert packet(offset, count) == struct.pack("<4sIIB", b"USBS", tag, 0, 0)
        turn(BOTH, FIRST_OUT | SECOND_OUT)
    turn(BOTH, FIRST_IN | SECOND_IN)
    turn(BOTH | CLASS_RESET, FIRST_IN)
    turn(FLOPPY, FIRST_OUT)
    assert packet(272, 13) == b"journal idle\r\n"
    # The reset diagnostic interface must handle a fresh transaction.
    # CDC is host-stalled while both storage channels progress.
    for expected in (FIRST_IN | SECOND_IN, FIRST_IN | SECOND_IN, FIRST_OUT | SECOND_OUT):
        turn(BOTH | HOLD_CONSOLE, expected)
    word(13, 0)
    turn(BOTH, FIRST_IN | SECOND_IN)
    assert packet(272, 13) == b"journal idle\r\n"
    turn(BOTH | BUS_RESET, 1)
    turn(BOTH, FIRST_IN | SECOND_IN)
    turn(BOTH, FIRST_IN | SECOND_IN)
    turn(LATE | FLOPPY, 0)
    turn(BOTH, 0)
    turn(BUS_RESET, 1)
    # A bus reset preempts queued acknowledgements at each IN phase.
    for pending in (1, 2):
        for _ in range(pending):
            turn(BOTH, FIRST_IN | SECOND_IN)
        turn(BUS_RESET | BOTH, 1)
    # A CDC-only tick must reject an alias before consuming its RX.
    word(4, 464)
    turn(0, 0)
    word(4, 192)
    turn(BOTH, 0)
    turn(BUS_RESET, 1)
    word(4, 464)
    turn(BOTH, 0)
    word(4, 192)
    turn(BUS_RESET, 1)
    turn(BOTH, FIRST_IN | SECOND_IN)

    def read_boot():
        for offset, count, tag, width, lba in ((400, 23, FLOPPY, 12 if ufi else 10, 0),
                                              (528, 31, DIAGNOSTIC, 10, 2048)):
            cdb = struct.pack(">BBIBHB", 0x28, 0, lba, 0, 1, 0)
            inject(offset, count, struct.pack("<4sIIBBB16s", b"USBC", tag, 512, 128,
                                              0, width, cdb))

    read_boot()
    # Interrupt before each data ACK and before status. Every fresh command
    # must restart at byte zero, even if an old completion was also ready.
    packets = 512 // 64
    for cut in range(packets + 1):
        turn(BUS_RESET | BOTH, 1)
        turn(BOTH, FIRST_IN | SECOND_IN)
        assert packet(336, 17)[43:54] == b"MW RAM TEST"
        assert packet(464, 25)[43:54] == b"MOUNTWEAZLE"
        for _ in range(cut):
            turn(BOTH, FIRST_IN | SECOND_IN)
    turn(BUS_RESET, 1)
    first = bytearray()
    second = bytearray()
    for index in range(packets):
        if index % 2:
            turn(DIAGNOSTIC, SECOND_IN)
            turn(FLOPPY, FIRST_IN)
        else:
            turn(BOTH, FIRST_IN | SECOND_IN)
        first.extend(packet(336, 17))
        second.extend(packet(464, 25))
    # Independent BPBs for the current generated 1.44 MB and 26-sector
    # diagnostic fixtures. Include all padding, not just the signature.
    for actual, system, fats, entries, total, media, fat_size, track, heads, serial, label in (
        (first, b"MW TEST ", 2, 224, 2880, 0xf0, 9, 18, 2, 1, b"MW RAM TEST"),
        (second, b"MWTEST  ", 1, 16, 26, 0xf8, 1, 1, 1, 0, b"MOUNTWEAZLE"),
    ):
        expected = bytearray(512)
        expected[:11] = b"\xeb\x3c\x90" + system
        struct.pack_into("<HBHBHHBHHH", expected, 11, 512, 1, 1, fats, entries, total,
                         media, fat_size, track, heads)
        if actual is second:
            struct.pack_into("<I", expected, 28, 2048)  # GPT partition start
        expected[38:40] = bytes((0x29, serial))
        expected[43:62] = label + b"FAT12   "
        expected[510:] = b"\x55\xaa"
        assert actual == expected, (label, actual[:62].hex())
    turn(BOTH, FIRST_IN | SECOND_IN)
    for offset, count, tag in ((336, 17, FLOPPY), (464, 25, DIAGNOSTIC)):
        assert packet(offset, count) == struct.pack("<4sIIB", b"USBS", tag, 0, 0)
    turn(BOTH, FIRST_OUT | SECOND_OUT)

    # Drive B must not inherit A's cached sector. While B crosses into
    # its FAT, diagnostics independently cross from the MBR to the GPT.
    def request(lun, length, cdb):
        for offset, count, tag in ((400, 23, FLOPPY), (528, 31, DIAGNOSTIC)):
            width = 12 if ufi and tag == FLOPPY else len(cdb)
            inject(offset, count, struct.pack("<4sIIBBB16s", b"USBC", tag, length,
                                              128 if length else 0,
                                              lun if tag == FLOPPY else 0, width, cdb))

    def status():
        for offset, count, tag in ((336, 17, FLOPPY), (464, 25, DIAGNOSTIC)):
            assert packet(offset, count) == struct.pack("<4sIIB", b"USBS", tag, 0, 0)
        turn(BOTH, FIRST_OUT | SECOND_OUT)

    request(1, 1024, struct.pack(">BBIBHB", 0x28, 0, 0, 0, 2, 0))
    for cut in (packets - 1, packets, packets + 1, 2 * packets):
        for _ in range(cut):
            turn(BOTH, FIRST_IN | SECOND_IN)
        turn(BUS_RESET | BOTH, 1)
    drive_b = bytearray()
    diagnostics = bytearray()
    for _ in range(2 * packets):
        turn(BOTH | HOLD_CONSOLE, FIRST_IN | SECOND_IN)
        drive_b.extend(packet(336, 17))
        diagnostics.extend(packet(464, 25))
    assert struct.unpack_from("<HB", drive_b, 19) == (1440, 0xf9)
    assert drive_b[510:] == b"\x55\xaa\xf9\xff\xff" + bytes(509)
    assert diagnostics[450] == 0xee
    assert diagnostics[510:520] == b"\x55\xaaEFI PART"
    turn(BOTH, FIRST_IN | SECOND_IN)
    status()

    # TEST UNIT READY goes directly to CSW, with no zero-length data IN.
    request(1, 0, bytes(6))
    turn(BOTH, FIRST_IN | SECOND_IN)
    status()
    for width in (6, 10, 12, 16):
        request(1, 18, bytes([3, 0, 0, 0, 18, 0]).ljust(width, b"\0"))
        turn(BOTH, FIRST_IN | SECOND_IN)
        for offset, count in ((336, 17), (464, 25)):
            assert packet(offset, count) == bytes.fromhex(
                "70 00 00 00 00 00 00 0a 00 00 00 00 00 00 00 00 00 00")
        turn(BOTH, FIRST_IN | SECOND_IN)
        status()

    # An unsupported data OUT earns failed status only after the OUT
    # halt is cleared. Other storage and CDC traffic remain serviceable.
    clear_out = 7 << 16
    clear_in = 0x86 << 16
    halt_in = 0x80b6 << 16
    halt_out = 0xb087 << 16

    def diagnostic(length, direction, cdb):
        inject(528, 31, struct.pack("<4sIIBBB16s", b"USBC", 99, length,
                                    direction, 0, len(cdb), cdb))

    def check_status(residue, result):
        assert packet(464, 25) == struct.pack("<4sIIB", b"USBS", 99, residue, result)

    # Windows diagnostics also requested 32 bytes with a 12-byte CDB.
    # Return only the fixed response and account for the 14-byte residue.
    diagnostic(32, 128, bytes([3, 0, 0, 0, 32]) + bytes(7))
    turn(DIAGNOSTIC, SECOND_IN)
    assert packet(464, 25) == bytes.fromhex(
        "70 00 00 00 00 00 00 0a 00 00 00 00 00 00 00 00 00 00")
    turn(DIAGNOSTIC, halt_in)
    turn(clear_in, SECOND_IN)
    check_status(14, 0)
    turn(DIAGNOSTIC, SECOND_OUT)

    # A well-framed unsupported command must leave BOT usable. Recover
    # the failed status, then fetch its reason in a 16-byte envelope.
    for opcode in (0x7f, 0x88):
        diagnostic(512, 128, bytes([opcode]) + bytes(15))
        turn(DIAGNOSTIC, halt_in)
        turn(clear_in, SECOND_IN)
        check_status(512, 1)
        turn(DIAGNOSTIC, SECOND_OUT)
        diagnostic(18, 128, bytes([3, 0, 0, 0, 18]) + bytes(11))
        turn(DIAGNOSTIC, SECOND_IN)
        assert packet(464, 25) == bytes.fromhex(
            "70 00 05 00 00 00 00 0a 00 00 00 00 20 00 00 00 00 00")
        turn(DIAGNOSTIC, SECOND_IN)
        check_status(0, 0)
        turn(DIAGNOSTIC, SECOND_OUT)

    diagnostic(512, 0, bytes([0xa1]) + bytes(11))
    turn(BOTH, FIRST_IN | halt_out)
    turn(FLOPPY | clear_out, FIRST_IN | SECOND_IN)
    check_status(512, 1)
    turn(BOTH, FIRST_OUT | SECOND_OUT)
    inquiry = bytes([0x12, 0, 0, 0, 36, 0])
    diagnostic(64, 128, inquiry)
    turn(DIAGNOSTIC, SECOND_IN)
    assert len(packet(464, 25)) == 36
    turn(DIAGNOSTIC, halt_in)
    turn(clear_in, SECOND_IN)
    check_status(28, 0)
    turn(DIAGNOSTIC, SECOND_OUT)
    # Direction mismatch produces phase error and then dual HALT.
    diagnostic(36, 0, inquiry)
    turn(DIAGNOSTIC, halt_out)
    turn(clear_out, SECOND_IN)
    check_status(36, 2)
    turn(DIAGNOSTIC, halt_in)
    assert registers.unpack(cpu.mem_read(frame, registers.size))[-3] == 0xb087
    turn(CLASS_RESET, 0)
    inject(528, 31, bytes(31))
    turn(DIAGNOSTIC, halt_in)
    assert registers.unpack(cpu.mem_read(frame, registers.size))[-3] == 0xb087
    turn(CLASS_RESET, 0)
    diagnostic(512, 0, bytes([0xa1]) + bytes(11))
    turn(DIAGNOSTIC, halt_out)
    turn(clear_in, 0)
    turn(BUS_RESET, 1)
    request(0, 18, bytes([3, 0, 0, 0, 18, 0]))

    # A malformed primary command must not interrupt diagnostic data.
    inject(400, 23, bytes(31))
    turn(BOTH, 0x80b4 | SECOND_IN)
    assert registers.unpack(cpu.mem_read(frame, registers.size))[-4] == 0xb085
    turn(RESET_FLOPPY | DIAGNOSTIC, SECOND_IN)
    turn(DIAGNOSTIC, SECOND_OUT)
    request(0, 18, bytes([3, 0, 0, 0, 18, 0]))
    turn(BOTH, FIRST_IN | SECOND_IN)
    turn(RESET_FLOPPY | BOTH, SECOND_IN)
    turn(DIAGNOSTIC, SECOND_OUT)

    # No ticket for a stray TX, wrong direction, uncleared or coalesced
    # CTR, changed DTOG, wrong address or a still-valid bank. Drain first.
    for invalid in ((0xa4, 0x24), (0x2085, 0x2005), (0xa005, 0xa005),
                    (0xa085, 0x2005), (0xe005, 0x2005), (0xa007, 0x2007),
                    (0xb005, 0x3005)):
        turn(BOTH, 0, invalid)
        turn(BOTH, 0)
        turn(BUS_RESET, 1)
    turn(BOTH, FIRST_IN | SECOND_IN)
    turn(BOTH, 0, (0xa005, 0x2005))
    turn(BUS_RESET | BOTH, 1)

    # Unknown no-data opcode on B yields failed CSW, independent of A.
    # Losing the REQUEST SENSE status ACK must not consume the reason.
    def sense_for(lun, key, interrupted=False, padded=False):
        request(lun, 18, bytes([3, 0, 0, 0, 18, 0]) + bytes(6 if padded else 0))
        turn(FLOPPY, FIRST_IN)
        reply = packet(336, 17)
        # Independent fixed-format wire images for NO SENSE and invalid opcode.
        expected = {
            0: bytes.fromhex("70 00 00 00 00 00 00 0a 00 00 00 00 00 00 00 00 00 00"),
            5: bytes.fromhex("70 00 05 00 00 00 00 0a 00 00 00 00 20 00 00 00 00 00"),
        }
        assert reply == expected[key], reply.hex()
        turn(FLOPPY, FIRST_IN)
        assert packet(336, 17) == struct.pack("<4sIIB", b"USBS", FLOPPY, 0, 0)
        if interrupted:
            turn(BUS_RESET | FLOPPY, 1)
        else:
            turn(FLOPPY, FIRST_OUT)

    request(1, 0, b"\xff" + bytes(5))
    turn(FLOPPY, FIRST_IN)
    assert packet(336, 17) == struct.pack("<4sIIB", b"USBS", FLOPPY, 0, 1)
    turn(FLOPPY, FIRST_OUT)
    sense_for(0, 0)
    sense_for(1, 5, interrupted=True)
    sense_for(1, 5, padded=True)
    sense_for(1, 0)
    sense_for(0, 0, padded=True)

    # Only the matching CSW ACK can retire an old reason. Exercise
    # interruption before data ACK, before CSW ACK and with a stale ticket.
    def failed_command():
        request(1, 0, b"\xff" + bytes(5))
        turn(FLOPPY, FIRST_IN)
        assert packet(336, 17) == struct.pack("<4sIIB", b"USBS", FLOPPY, 0, 1)
        turn(FLOPPY, FIRST_OUT)

    for cut in ("data", "status", "late"):
        failed_command()
        request(1, 18, bytes([3, 0, 0, 0, 18, 0]))
        turn(FLOPPY, FIRST_IN)
        assert packet(336, 17)[12] == 0x20
        if cut != "data":
            turn(FLOPPY, FIRST_IN)
        if cut == "late":
            turn(LATE | FLOPPY, 0)
            turn(BUS_RESET, 1)
        else:
            turn(RESET_FLOPPY, 0)
        sense_for(1, 5)
        sense_for(1, 0)

    failed_command()
    request(1, 36, inquiry)
    turn(FLOPPY, FIRST_IN)
    turn(FLOPPY, FIRST_IN)
    turn(FLOPPY, FIRST_OUT)
    request(1, 0, bytes([3]) + bytes(5))
    turn(FLOPPY, FIRST_IN)
    turn(FLOPPY, FIRST_OUT)
    sense_for(1, 5)

    for interrupt in (True, False):
        failed_command()
        request(1, 0, bytes(6))
        turn(FLOPPY, FIRST_IN)
        assert packet(336, 17) == struct.pack("<4sIIB", b"USBS", FLOPPY, 0, int(ufi))
        if interrupt:
            turn(RESET_FLOPPY, 0)
        else:
            turn(FLOPPY, FIRST_OUT)
        sense_for(1, 5 if interrupt or ufi else 0)

    # ACK only the console RX. Park the reply across a second command,
    # and only retire its ticket once the matching TX capture arrives.
    request(0, 0, bytes(6))
    turn(BOTH, FIRST_IN | SECOND_IN)
    assert console[0]
    turn(BOTH, FIRST_OUT | SECOND_OUT, hold=1)
    turn(BOTH, FIRST_IN | SECOND_IN, hold=0)
    assert console[1]
    turn(BOTH, FIRST_OUT | SECOND_OUT, hold=1)
    assert console[1]
    turn(BOTH, FIRST_IN | SECOND_IN, hold=0)
    turn(BOTH, 0, bad_rx=True)
    turn(BUS_RESET, 1)

    # The frozen normal configuration is already letterless. Acknowledging
    # RECOVER must not prevent the next bus reset from restoring both pairs.
    configure()
    inject(208, 11, b"RECOVER\n")
    complete(2)
    step()
    assert packet(272, 13) == b"diagnostics requested for next attach\r\n"
    complete(3)
    turn(BUS_RESET, 1)
    configure()
    inject(208, 11, b"FOLLOW DEBUG\n")
    complete(2)
    step()
    assert packet(272, 13).startswith(b"OK following")
    complete(3)
    for seconds in range(1, 61):
        assert call("mw_split_tick", state, log, seconds) == 1
    for stale in (60, 59, 0, 0xffffffff, 60 + (1 << 31)):
        assert call("mw_split_tick", state, log, stale) == 0
    step()
    line = packet(272, 13)
    assert line.startswith(b"DEBUG peak_B thread=") and b" irq=0 arena=0" in line, line
    assert 0 < int(line.split(b"=")[1].split()[0]) <= THREAD_BYTES
    complete(3)
    # Simulate one IRQ touching its stack and exercise the real arena lease
    # initialization in separately mapped synthetic RAM.
    irq_touch = 144
    cpu.mem_write(linked["_irq_stacktop"] - irq_touch, WORD.pack(0))
    upper = linked["mw_upper_start"]
    # The store variant already owns the final 32 KiB. Map only the lower lease.
    ceiling = linked["mw_split_buffers"] if saved is not None else linked["mw_upper_end"]
    cpu.mem_map(upper, ceiling - upper, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    assert call("mw_upper_init", upper, pma, 128 * 1024) == 1
    for seconds in range(61, 121):
        assert call("mw_split_tick", state, log, seconds) == 1
    step()
    assert b" irq=144 arena=8192" in packet(272, 13), packet(272, 13)
    complete(3)
    inject(208, 11, b"STOP\n")
    complete(2)
    step()
    complete(3)
    read_boot()
    for endpoint in (4, 6):
        complete(endpoint + 1)
        peripheral["transient_ep0"] = True
        complete(endpoint)
        assert not peripheral[istr] and not peripheral[port] & 0x8080
        for _ in range(packets):
            complete(endpoint)
    wrap_events = True

    # Compare whole sectors against a serialized control. At each data
    # ACK and status ACK, collide the other channel with the ICPR write.
    # The second turn must run from the restored pending bit alone.
    def ack_pair(first, second, collide):
        if not collide:
            complete(first)
            complete(second)
            return
        if capture_race:
            peripheral["capture_peer"] = second
        else:
            peripheral["racing_tx"] = second
        complete(first, expected=2)
        assert peripheral[istr] == 0x8000 | second
        assert pending_vectors == peer_irq | usb_low
        peripheral.update(selected=ep(second), after=0)
        step()
        assert peripheral[istr] == 0 and pending_vectors == peer_irq

    reference = None
    channels = ((336, 17, FLOPPY), (464, 25, DIAGNOSTIC))
    for order, capture_race in ((None, False), ((4, 6), False), ((6, 4), False),
                                ((6, 4), True), ((4, 6), True)):
        read_boot()
        complete(5)
        complete(7)
        sectors = [bytearray(), bytearray()]
        for _ in range(packets):
            inject(208, 11, b"STATUS\n")
            complete(2)
            step()
            assert packet(272, 13) == b"journal idle\r\n"
            for sector, (offset, count, _) in zip(sectors, channels):
                chunk = packet(offset, count)
                assert len(chunk) == 64
                sector.extend(chunk)
            ack_pair(*(order or (6, 4)), collide=order is not None)
            complete(3)
        assert sectors[0][43:54] == b"MW RAM TEST"
        assert sectors[1][43:54] == b"MOUNTWEAZLE"
        if reference is None:
            reference = sectors
        assert sectors == reference
        for offset, count, tag in channels:
            assert packet(offset, count) == struct.pack("<4sIIB", b"USBS", tag, 0, 0)
        ack_pair(*(order or (6, 4)), collide=order is not None)
        step()

    def setup(kind, code, index, length=0):
        cpu.mem_write(frame, struct.pack("<BBHHH", kind, code, 0, index, length))
        if kind == 2:
            peripheral["clear"] = ep(index & 15)
        result = call("mw_split_setup", state, pma, usbd, frame)
        peripheral.pop("clear", None)
        return result

    def status_ack(token):
        return call("mw_split_status", state, pma, usbd, token)

    assert setup(0xa1, 0xfe, 2, 1) == 0x101
    assert setup(0xa1, 0xfe, 3, 1) == 0x100
    assert setup(0xa1, 0xfe, 2, 2) == 1
    assert setup(0x21, 0xff, 3, 1) == 1
    for interface, tx, rx, offset, count, peer in ((2, 4, 5, 400, 23, 7), (3, 6, 7, 528, 31, 5)):
        inject(offset, count, bytes(31))
        complete(rx)
        other = peripheral[ep(peer)]
        assert setup(0x21, 0xff, interface) == 2
        assert setup(2, 1, rx) == 1  # wrong order
        stale = setup(2, 1, tx | 0x80)
        assert stale >= 0x10000
        assert setup(0xa1, 0xfe, interface, 1) == 0x103 - interface
        assert status_ack(stale) == 4
        retry = setup(2, 1, tx | 0x80)
        assert retry > stale and status_ack(stale) == 4
        assert status_ack(retry) == 2 and status_ack(retry) == 4
        assert peripheral[ep(tx)] == tx | 0x20
        token = setup(2, 1, rx)
        assert token > retry and peripheral[ep(rx)] == rx | 0x2000
        assert status_ack(token) == 2
        assert peripheral[ep(rx)] == rx | 0x3000
        assert peripheral[ep(peer)] == other

    # A single-pipe halt needs a CSW after EP0 status, not a fresh command.
    # Keep a floppy response live throughout the independent recovery.
    request(0, 0, bytes(6))
    complete(5)
    parked = packet(336, 17)
    diagnostic(512, 0, bytes([0xa1]) + bytes(11))
    complete(7)
    token = setup(2, 1, 7)
    assert token >= 0x10000 and setup(0x80, 6, 0, 18) == 3
    assert status_ack(token) == 4
    assert peripheral[ep(6)] & 0x30 == 0x20
    assert status_ack(setup(2, 1, 7)) == 2
    check_status(512, 1)
    complete(6)
    diagnostic(64, 128, inquiry)
    complete(7)
    complete(6)
    assert status_ack(setup(2, 1, 0x86)) == 2
    check_status(28, 0)
    complete(6)
    assert packet(336, 17) == parked
    complete(4)

    # Stale or changed hardware readback must not authorize a status reply.
    diagnostic(512, 0, bytes([0xa1]) + bytes(11))
    complete(7)
    token = setup(2, 1, 7)
    peripheral[ep(7)] |= 0x4000
    assert status_ack(token) == 0
    step(0)
    turn(BUS_RESET, 1)
    configure()

    # A reset or overflow during a clear invalidates the entire operation.
    for fault in (0x400, 0x4000):
        diagnostic(512, 0, bytes([0xa1]) + bytes(11))
        complete(7)
        peripheral["publish_fault"] = fault
        assert setup(2, 1, 7) == 0
        peripheral[istr] = 0
        step(0)
        turn(BUS_RESET, 1)
        configure()

    turn(BUS_RESET, 1)
    configure(True)
    assert command(0xa1, 0xfe, 2, 1) == stall
    assert command(0, 9, 0) == stall
    assert control_event(bytes([0, 5, 42, 0, 0, 0, 0, 0]), setup=True) == send
    assert control_event(bytes([128, 6, 0, 1, 0, 0, 8, 0]), setup=True, stale=True) == send
    response(bytes([18, 1, 0, 2, 239, 2, 1, 64]))
    assert peripheral[port + 0x4c] == 128
    assert control_event(bytes([0, 5, 7, 0, 0, 0, 0, 0]), setup=True) == send
    ack()
    assert peripheral[port + 0x4c] == 135
    for kind in (0x80, 0x82):
        assert command(kind, 0, 0, 2) == send
        response(bytes(2))
    assert command(0x82, 0, 0x84, 2) == stall
    assert command(0x81, 10, 0, 1) == stall
    for length in (9, 64, 65, 255):
        assert control_event(bytes([128, 6, 0, 2, 0, 0, length, 0]), setup=True) == send
        data = packet(64, 1)
        if length > 64:
            assert control_event() == send
            data += packet(64, 1)
        assert len(data) == min(length, 121) and data[:5] == bytes([9, 2, 121, 0, 4])
        assert control_event() == 0x3220
        assert control_event(b"") == 0x3220
    assert control_event(bytes([0, 9, 1, 0, 0, 0, 0, 0]), setup=True) == send
    assert peripheral[ep(1)] == 0x621
    ack()
    assert packet(192, 5) == bytes([161, 32, 0, 0, 0, 0, 2, 0, 0, 0])
    assert peripheral[ep(5)] == 0x3005 and peripheral[ep(7)] == 0x3007
    complete(1)
    assert peripheral[ep(1)] == 0x661
    assert command(128, 8, 0, 1) == send
    response(bytes([1]))
    assert control_event(bytes(7), setup=True) == stall
    assert command(0xa1, 0xfe, 2, 2) == stall
    coding = struct.pack("<IBBB", 57600, 0, 0, 8)
    assert command(0x21, 0x20, 0, 7) == 0x3220
    assert control_event(coding) == send
    ack()
    assert command(0xa1, 0x21, 0, 7) == send
    response(coding)

    for interface in range(4):
        assert command(0x81, 10, interface, 1) == send
        response(bytes(1))
        assert command(0x81, 0, interface, 2) == send
        response(bytes(2))
    for address in (0, 128, 129, 2, 131, 132, 5, 134, 7):
        assert command(0x82, 0, address, 2) == send
        response(bytes(2))
    for invalid in ((0x81, 10, 4, 1), (0x81, 0, 4, 2), (0x81, 10, 0, 2),
                    (0x82, 0, 4, 2), (0x82, 0, 0x87, 2), (0x82, 0, 0x184, 2),
                    (0x82, 0, 0x84, 1), (0x80, 0, 0, 3)):
        assert command(*invalid) == stall

    # A host can inspect a stalled pipe before clearing it. A query cannot
    # release the original CSW, change its residue or alter another endpoint.
    for address, direction, length, cdb, status_code in (
            (7, 0, 512, bytes.fromhex("2a000000000000000100"), 1),
            (0x86, 128, 192, bytes.fromhex("1a083f00c000"), 0)):
        diagnostic(length, direction, cdb)
        complete(7)
        residue = length
        if direction:
            assert packet(464, 25) == bytes([3, 0, 128, 0])
            complete(6)
            residue -= 4
        parked = [peripheral[ep(index)] for index in range(1, 8)]
        assert command(0x82, 0, address, 2) == send
        response(bytes([1, 0]))
        assert parked == [peripheral[ep(index)] for index in range(1, 8)]
        assert command(2, 1, address) == send
        ack()
        assert command(0x82, 0, address, 2) == send
        response(bytes(2))
        check_status(residue, status_code)
        complete(6)

    # BOT case 2 (Hn < Di). The no-data wrapper conflicts with INQUIRY.
    # Recover through actual EP0 completions while the other interface
    # holds a full boot sector and CDC has an unacknowledged reply.
    for interface, tx, rx, peer in ((2, 4, 5, 6), (3, 6, 7, 4)):
        read_boot()
        complete(peer + 1)
        inject(208, 11, b"STOP\n")
        complete(2)
        step()
        assert packet(272, 13) == b"OK stopped\r\n"
        request_tag = FLOPPY if tx == 4 else DIAGNOSTIC
        width = 12 if ufi and tx == 4 else 6
        inquiry = bytes([0x12, 0, 0, 0, 36, 0])
        inject(rx * 64 + 80, rx * 4 + 3,
               struct.pack("<4sIIBBB16s", b"USBC", request_tag, 0, 0, 0, width, inquiry))
        complete(rx)
        assert packet(tx * 64 + 80, tx * 4 + 1) == struct.pack("<4sIIB", b"USBS", request_tag, 0, 2)
        complete(tx)
        assert peripheral[ep(tx)] & 0x30 == 0x10
        assert peripheral[ep(rx)] & 0x3000 == 0x1000
        assert command(0x21, 0xff, interface) == send
        ack()
        for address in (tx | 0x80, rx):
            assert command(2, 1, address) == send
            ack()
        assert peripheral[ep(rx)] & 0x3000 == 0x3000
        assert packet(272, 13) == b"OK stopped\r\n"
        complete(3)
        peer_index = (peer - 4) // 2
        offset, count, peer_tag = channels[peer_index]
        recovered = bytearray()
        for _ in range(packets):
            recovered.extend(packet(offset, count))
            complete(peer)
        assert recovered == reference[peer_index]
        assert packet(offset, count) == struct.pack("<4sIIB", b"USBS", peer_tag, 0, 0)
        complete(peer)
        request(0, 0, bytes(6))
        for endpoint in (5, 7):
            complete(endpoint)
        for endpoint, (offset, count, tag) in zip((4, 6), channels):
            assert packet(offset, count) == struct.pack("<4sIIB", b"USBS", tag, 0, 0)
            complete(endpoint)
    print("BOT case 2: both EP0 recovery sequences retained sibling reads and CDC")

    for interface, tx, rx, peer in ((2, 4, 5, 6), (3, 6, 7, 4)):
        for active_in in (False, True):
            for race in (False, True):
                read_boot()
                complete(peer + 1)
                if active_in:
                    complete(rx)
                parked = packet(peer * 64 + 80, peer * 4 + 1)
                unchanged = {ep(n): peripheral[ep(n)] for n in (2, 3, peer, peer + 1)}
                active = ep(tx if active_in else rx)
                peripheral.update(drain=active, race=race)
                assert command(0x21, 0xff, interface) == send
                assert not peripheral.pop("race")
                peripheral.pop("drain")
                assert peripheral[active] & 0xb0b0 == (0x20 if active_in else 0x2000)
                ack()
                assert command(2, 1, rx) == stall
                assert command(2, 1, tx | 0x80) == send
                # Supersede a clear before status can advance the state.
                assert command(0xa1, 0xfe, interface, 1, stale=True) == send
                response(bytes([3 - interface]))
                assert command(2, 1, rx) == stall
                assert command(2, 1, tx | 0x80) == send
                ack()
                assert command(2, 1, rx) == send
                assert peripheral[ep(rx)] == rx | 0x2000
                ack()
                assert peripheral[ep(rx)] == rx | 0x3000
                assert all(peripheral[key] == value for key, value in unchanged.items())
                assert parked == packet(peer * 64 + 80, peer * 4 + 1)
                turn(BUS_RESET, 1)
                configure()

    # Re-enumerate from stopped hardware, including interrupted control,
    # active sibling reads and a notification that has not completed.
    def warm_reset():
        peripheral.update({port: 0x3220, ep(1): 0x621, cntr: 0, istr: 0, port + 0x4c: 0})
        for index in range(2, 8):
            peripheral[ep(index)] = index | (0x2000 if index in (2, 5, 7) else 0x20)
        word(3, RX_SIZE)
        def reset():
            return call("mw_split_bus_reset", state, log, pma, usbd)
        for addr, bad in ((cntr, enabled), (istr, 0x400), (istr, 0x4000),
                          (istr, 0x8000), (port + 0x4c, 128), (ep(5), 0x3005),
                          (ep(6), 0xa6), (ep(1), 0x661)):
            saved = peripheral[addr]
            peripheral[addr] = bad
            assert reset() == 0
            peripheral[addr] = saved
        word(2, 64)
        assert reset() == 0
        word(2, 128)
        assert reset() == 1
        assert instructions < POLL_STEPS
        peripheral[port + 0x4c] = 128
        peripheral[cntr] = enabled
        assert command(0xa1, 0xfe, 2, 1) == stall
        assert control_event(bytes([0, 5, 7, 0, 0, 0, 0, 0]), setup=True) == send
        ack()
        assert control_event(bytes([0, 9, 1, 0, 0, 0, 0, 0]), setup=True) == send
        ack()
        assert command(0xa1, 0xfe, 2, 1) == send
        response(bytes([1]))
        assert command(0xa1, 0xfe, 3, 1) == send
        response(bytes([0]))

    for _ in range(3):
        read_boot()
        complete(5)
        complete(7)
        assert command(0x21, 0x20, 0, 7) == 0x3220
        warm_reset()
    complete(1)
    turn(BUS_RESET, 1)
    configure()

    for fault in ("stuck", "layout", 0x400, 0x4000):
        peripheral.update(drain=ep(5), stuck=fault == "stuck")
        if fault == "layout":
            word(2, 64)
        elif fault != "stuck":
            peripheral["drain_fault"] = fault
        command(0x21, 0xff, 2, expected=0)
        assert peripheral[port] & 0x30 == 0x20
        word(2, 128)
        assert peripheral[cntr] == 0
        peripheral[istr] = 0  # Latched stop persists after the source disappears.
        step(0)
        turn(BUS_RESET, 1)
        configure()

    # A stale EP0 hint permits only one resample. Missing completion,
    # reset, overrun and a second empty EP0 hint fail without any EPR write.
    for replacement in (0, 0x400, 0x4000, 0x8300):
        peripheral[istr] = replacement
        before = peripheral.copy()
        peripheral["transient_ep0"] = True
        assert call("mw_split_turn", state, log, pma, usbd) == 0
        assert peripheral == before
        turn(BUS_RESET, 1)
        configure()

    # Reject incomplete ownership before touching the pending transfer.
    for saved, extra in ((0, 0), (0x8000, 0), (enabled, unrelated)):
        read_boot()
        latch_completion(5)
        peripheral[cntr] |= extra
        assert call("mw_split_irq", usbd) == enabled
        before = peripheral.copy()
        assert call("mw_split_service", state, log, pma, usbd, saved) == 0
        assert peripheral == before and nvic == peer_irq
        assert call("mw_split_turn", state, log, pma, usbd) == 0
        turn(BUS_RESET, 1)
        configure()

    # Execute the compiled handler body on the reserved IRQ stack.
    # Exception stacking and vector entry are outside the CPU model.
    wrap_events = False
    peripheral[cntr] = enabled | unrelated
    assert call("mw_split_irq", usbd) == 0
    assert nvic == usb_low | peer_irq
    assert peripheral[cntr] == enabled | unrelated
    for late in (0, 0x8005, 0x0400, 0x4000):
        peripheral.update({cntr: enabled | unrelated, istr: 0x8010})
        peripheral[port] = 0xaa20
        inject(128, 3, struct.pack("<BBHHH", 0xa1, 0xfe, 0, 2, 1))
        token = call("mw_split_irq", usbd)
        assert token == enabled and peripheral[cntr] == unrelated
        assert peripheral[istr] == 0x8010 and call("mw_split_irq", usbd) == 0
        step(workload="irq_max_lun")
        assert packet(64, 1) == bytes([1])
        peripheral["late"] = late
        assert call("mw_split_resume", usbd, token, 1) == (2 if late else 1)
        assert peripheral[cntr] == enabled | unrelated and peripheral[istr] == late
        if late:
            assert call("mw_split_irq", usbd) == enabled
        turn(BUS_RESET, 1)
        configure()

    for fault in (0x0400, 0x4000):
        peripheral.update({cntr: unrelated | 0x8000, istr: 0x8015, "late": fault})
        token = call("mw_split_irq", usbd)
        assert token == 0x8000
        step(0)
        assert call("mw_split_resume", usbd, token, 0) == 0
        assert call("mw_split_resume", usbd, token, 1) == 0
        assert peripheral[cntr] == unrelated and peripheral[istr] == 0x8015 | fault
        turn(BUS_RESET, 1)
        configure()

    assert profile.instructions["mw_split_resume"] <= RESUME_LIMIT
    assert all(profile.instructions["irq_service_" + name] > 0
               for name in ("foreground", "setup", "control_completion"))

    # Same latched transfer, with and without level re-pending at return.
    # Compare the current control to the explicitly selected quiet variant.
    quiet = "mw_split_resume_quiet"
    for held in (False, True):
        for variant in ("mw_split_resume", quiet):
            peripheral.update({cntr: enabled, istr: 0x8010})
            token = call("mw_split_irq", usbd)
            pending_vectors = peer_irq | (usb_low if held else 0)
            peripheral[istr] = 0
            assert call(variant, usbd, token, 1) == 1
            empty = held and variant != quiet
            assert pending_vectors == peer_irq | (usb_low if empty else 0)
            if empty:
                pending_vectors &= ~usb_low
                assert call("mw_split_irq", usbd) == 0
            assert nvic == peer_irq | usb_low

    for edge in ("before", "at_clear", "after_clear", "late", "after_enable"):
        for source in (0x8010, 0x8004, 0x8017, 0x0400, 0x4000, 0xc415):
            peripheral.update({cntr: enabled, istr: 0x8010})
            token = call("mw_split_irq", usbd)
            pending_vectors = peer_irq | usb_low
            peripheral[istr] = source if edge == "before" else 0
            if edge not in ("before", "after_enable"):
                peripheral[edge] = source
            outcome = call(quiet, usbd, token, 1)
            if edge == "before" and source & 0x4400:
                assert outcome == 0 and nvic == peer_irq and peripheral[cntr] == 0
            else:
                if edge == "after_enable":
                    assert outcome == 1 and pending_vectors == peer_irq
                    peripheral[istr] = source
                    pending_vectors |= usb_low
                else:
                    assert outcome == 2
                assert pending_vectors == peer_irq | usb_low
                pending_vectors &= ~usb_low
                assert call("mw_split_irq", usbd) == enabled
            assert peripheral[istr] == source and nvic == peer_irq
            turn(BUS_RESET, 1)
            configure()
    for mask, handled in ((enabled | unrelated, 1), (0x8000, 1), (enabled, 0)):
        peripheral.update({cntr: mask, istr: 0x8005})
        token = call("mw_split_irq", usbd)
        pending_vectors = peer_irq | usb_low
        peripheral[istr] = 0
        assert call(quiet, usbd, token, handled) == 0
        assert nvic == peer_irq and pending_vectors == peer_irq | usb_low
        turn(BUS_RESET, 1)
        configure()
    assert profile.instructions[quiet] <= RESUME_LIMIT

    # Losing the bus after CTR consumption must never arm a response.
    for fault in (0x400, 0x4000):
        complete(5, fault, 0)
        assert peripheral[ep(4)] & 0x30 == 0x20
        peripheral[istr] = 0
        step(0)
        turn(BUS_RESET, 1)
        configure()
    # A malformed wrapper stalls both floppy endpoints only. A fault
    # between the two writes must suppress the second and latch the stop.
    for fault in (0, 0x400, 0x4000):
        inject(400, 23, bytes(31))
        peripheral["publish_fault"] = fault
        complete(5, expected=int(not fault))
        assert peripheral[ep(4)] & 0x30 == 0x10
        assert peripheral[ep(5)] & 0x3000 == (0x2000 if fault else 0x1000)
        assert peripheral[ep(7)] & 0x3000 == 0x3000
        if fault:
            peripheral[istr] = 0
            step(0)
        turn(BUS_RESET, 1)
        configure()

    # Fail closed if a response would overwrite a bank still owned by USB.
    peripheral[ep(4)] |= 0x10
    sentinel = b"untouched"
    cpu.mem_write(pma + 2 * 336, sentinel)
    complete(5, expected=0)
    assert cpu.mem_read(pma + 2 * 336, len(sentinel)) == sentinel
    step(0)

    # Independent cold starts for each injected guard fault.
    output = frame
    for role, label in (("thread", b"thread"), ("irq", b"IRQ")):
        call("mw_crash_cold")
        guard = linked[f"_{role}_guard"]
        cpu.mem_write(guard, WORD.pack(0))
        call("mw_split_turn", state, log, pma, usbd, fatal=True)
        length = call("mw_crash_report", output)
        message = b"CRITICAL Rust assert " + label + b" guard\r\nsplit_memory\r\n"
        assert length == len(message) and cpu.mem_read(output, length) == message
        cpu.mem_write(guard, WORD.pack(0xa55ac33c))


def exercise_writes(turn, inject, packet, secondary_halt, console):
    """Drive the writable Thumb fixture through the same PMA and IRQ model."""
    block = 512
    out_halt = 0xb085

    in_halt = 0x80b4
    clear_in, clear_out = 0x84 << 8, 5 << 8

    def command(lun, lba, count=1, *, write=True, size=None, wrong_direction=False):
        cdb = struct.pack(">BBIBHB", 0x2a if write else 0x28, 0, lba, 0, count, 0)
        inject(400, 23, struct.pack("<4sIIBBB16s", b"USBC", FLOPPY,
                                    count * block if size is None else size,
                                    0 if write and not wrong_direction else 128, lun, len(cdb), cdb))

    def status(residue=0, result=0):
        actual = packet(336, 17)
        assert actual == struct.pack("<4sIIB", b"USBS", FLOPPY, residue, result), actual
        turn(FLOPPY, in_halt if result == 2 else FIRST_OUT)
        if result == 2:
            assert secondary_halt() == out_halt

    def read(lun, lba):
        command(lun, lba, write=False)
        data = bytearray()
        for _ in range(block // 64):
            turn(FLOPPY, FIRST_IN)
            data.extend(packet(336, 17))
        turn(FLOPPY, FIRST_IN)
        status()
        return data

    def write(lun, lba, data, cut=None):
        command(lun, lba, len(data) // block)
        turn(FLOPPY, FIRST_OUT)
        for offset in range(0, len(data), 64):
            if offset == cut:
                turn(RESET_FLOPPY, 0)
                return
            inject(400, 23, data[offset:offset+64])
            turn(FLOPPY, FIRST_IN if offset + 64 == len(data) else FIRST_OUT)
        if cut == len(data):
            turn(BUS_RESET, 1)
        else:
            status()

    def pressure(lun, data, *, reset_after=None):
        # Stage three commands in one OUT. Withhold only the IN ACK.
        # The retained suffix must prevent RX rearming during both CSWs.
        turn(BUS_RESET, 1)
        turn(0, 0)
        assert console == [True, False]
        inject(208, 11, b"STOP\nHELP\nSTOP\n")
        turn(0, 0)
        stopped = b"OK stopped\r\n"
        help_reply = b"STATUS STATS FOLLOW [level] STOP RECOVER HELP\r\n"

        def held(flags, expected):
            turn(flags, expected, hold=1)
            assert console == [False, True]
            assert packet(272, 13) == stopped

        command(lun, 10)
        boot = struct.pack(">BBIBHB", 0x28, 0, 2048, 0, 1, 0)
        inject(528, 31, struct.pack("<4sIIBBB16s", b"USBC", DIAGNOSTIC, block,
                                    128, 0, len(boot), boot))
        held(BOTH, FIRST_OUT | SECOND_IN)
        diagnostic = bytearray()
        for offset in range(0, block, 64):
            if offset == reset_after:
                # All three channels have work outstanding. A bus reset
                # discards the queued replies and the partial sector.
                turn(BUS_RESET | BOTH, 1)
                turn(0, 0)
                assert console == [True, False]
                inject(208, 11, b"HELP\n")
                turn(0, 0)
                assert packet(272, 13) == help_reply
                turn(0, 0, hold=0)
                assert console == [True, False]
                return
            diagnostic.extend(packet(464, 25))
            inject(400, 23, data[offset:offset+64])
            held(BOTH, (FIRST_IN if offset + 64 == block else FIRST_OUT) | SECOND_IN)
        assert len(diagnostic) == block and diagnostic[43:54] == b"MOUNTWEAZLE"
        assert diagnostic[-2:] == b"\x55\xaa"
        for offset, count, tag in ((336, 17, FLOPPY), (464, 25, DIAGNOSTIC)):
            assert packet(offset, count) == struct.pack("<4sIIB", b"USBS", tag, 0, 0)
        held(BOTH, FIRST_OUT | SECOND_OUT)
        turn(0, 0)
        assert packet(272, 13) == help_reply
        turn(0, 0)
        assert packet(272, 13) == stopped
        turn(0, 0, hold=0)
        assert console == [True, False]
        turn(BUS_RESET, 1)
        assert read(lun, 10) == data

    first, second = bytes(range(256)) * 2, b"B" * block
    pressure(0, first)
    pressure(1, second)
    for cut in range(0, block, 64):
        pressure(0, second, reset_after=cut)
        assert read(0, 10) == first and read(1, 10) == second
    # BOT 1.0 cases 13, 8 and 3. A valid write CDB still intends
    # one sector even if the wrapper disagrees. No OUT may be armed.
    for size, wrong_direction in ((64, False), (block, True), (0, False)):
        command(0, 10, size=size, wrong_direction=wrong_direction)
        if size:
            turn(FLOPPY, in_halt if wrong_direction else out_halt)
            turn(clear_in if wrong_direction else clear_out, FIRST_IN)
        else:
            turn(FLOPPY, FIRST_IN)
        status(size, 2)
        turn(RESET_FLOPPY, 0)
        assert read(0, 10) == first and read(1, 10) == second

    # A short OUT fails with a whole sector outstanding. An unrelated
    # class reset must neither commit the partial sector nor cancel it.
    command(0, 10)
    turn(FLOPPY, FIRST_OUT)
    inject(400, 23, second[:64])
    turn(FLOPPY, FIRST_OUT)
    turn(CLASS_RESET, 0)
    inject(400, 23, second[:31])
    turn(FLOPPY, out_halt)
    turn(clear_out, FIRST_IN)
    status(block, 1)
    assert read(0, 10) == first

    # A short packet in the second sector must credit the first only.
    # The uncommitted tail retains its old bytes, even without a reset.
    previous = read(1, 11)
    command(1, 10, 2)
    turn(FLOPPY, FIRST_OUT)
    for offset in range(0, block, 64):
        inject(400, 23, first[offset:offset+64])
        turn(FLOPPY, FIRST_OUT)
    inject(400, 23, first[:63])
    turn(FLOPPY, out_halt)
    turn(clear_out, FIRST_IN)
    status(block, 1)
    assert read(1, 10) == first and read(1, 11) == previous
    write(1, 10, second)

    # WRITE(10) must still stall on the diagnostic interface.
    diagnostic_write = struct.pack(">BBIBHB", 0x2a, 0, 2048, 0, 1, 0)
    inject(528, 31, struct.pack("<4sIIBBB16s", b"USBC", DIAGNOSTIC, block,
                                0, 0, len(diagnostic_write), diagnostic_write))
    turn(DIAGNOSTIC, 0xb087 << 16)
    turn(BUS_RESET, 1)
    for cut in range(0, block, 64):
        write(0, 10, second, cut)
        assert read(0, 10) == first and read(1, 10) == second
    write(0, 10, second + first, block + 64)
    assert read(0, 10) == second and read(0, 11) != first
    write(1, 10, first, block)
    assert read(1, 10) == first
    for lba, count, size in ((2879, 2, 1024), (10, 1, 1024), (10, 25, 12800)):
        command(0, lba, count, size=size)
        turn(FLOPPY, out_halt)
        turn(clear_out, FIRST_IN)
        status(size, 1)
        assert read(0, 10) == second
    write(0, 11, first * 23)
    command(0, 33, 2)
    turn(FLOPPY, out_halt)
    turn(BUS_RESET, 1)
    assert read(0, 33) == first
    write(0, 33, second)
    assert read(0, 33) == second
    write(1, 34, first)
    assert read(1, 34) == first


def exercise_diagnostic_ram(turn, inject, packet, console, cpu, linked):
    """Replay a bounded RAM-only editor transfer through the split Thumb adapter."""
    block = 512
    root = 2048 + 2
    first = 2048 + 8
    halt_out = 0xb087 << 16
    clear_out = 7 << 16

    def command(cdb, size, direction=0):
        inject(528, 31, struct.pack("<4sIIBBB16s", b"USBC", DIAGNOSTIC, size,
                                    direction, 0, len(cdb), cdb))

    def rw(lba, count, *, write=True, size=None, direction=None):
        cdb = struct.pack(">BBIBHB", 0x2a if write else 0x28, 0, lba, 0, count, 0)
        command(cdb, count * block if size is None else size,
                (0 if write else 128) if direction is None else direction)

    def status(residue=0, result=0):
        actual = packet(464, 25)
        assert actual == struct.pack("<4sIIB", b"USBS", DIAGNOSTIC, residue, result), actual
        turn(DIAGNOSTIC, (0x80b6 << 16) if result == 2 else SECOND_OUT)

    def reply():
        turn(DIAGNOSTIC, SECOND_IN)
        response = packet(464, 25)
        turn(DIAGNOSTIC, SECOND_IN)
        status()
        return response

    def failed(size, key, asc):
        turn(clear_out, SECOND_IN)
        status(size, 1)
        command(bytes([3, 0, 0, 0, 18, 0]), 18, 128)
        sense = reply()
        assert (sense[2], sense[12], sense[13]) == (key, asc, 0), sense

    def read(lba, count=1):
        rw(lba, count, write=False)
        data = bytearray()
        for _ in range(count * 8):
            turn(DIAGNOSTIC, SECOND_IN)
            data.extend(packet(464, 25))
        turn(DIAGNOSTIC, SECOND_IN)
        status()
        assert len(data) == count * block
        return data

    def write(lba, data, final=SECOND_IN):
        rw(lba, len(data) // block)
        turn(DIAGNOSTIC, SECOND_OUT)
        for offset in range(0, len(data), 64):
            inject(528, 31, data[offset:offset+64])
            turn(DIAGNOSTIC, final if offset + 64 == len(data) else SECOND_OUT)

    turn(BUS_RESET, 1)
    command(bytes([0x1a, 0, 63, 0, 4, 0]), 4, 128)
    assert reply() == bytes([3, 0, 0, 0])
    command(bytes([0x5a, 0, 63, 0, 0, 0, 0, 0, 8, 0]), 8, 128)
    assert reply() == bytes([0, 6]) + bytes(6)
    original = bytes(range(256)) * 2 + b"Z" * block
    write(first, original)
    status()
    assert read(first, 2) == original

    # Fault only the emulator's FAT sector. Locate the unique copy in
    # the split buffers after the read cache has moved on to staged data.
    metadata = read(root - 1, 2)
    assert read(first, 2) == original
    buffer_start = linked["mw_split_buffers"]
    buffer_size = linked["mw_split_buffer_end"] - buffer_start
    buffers = cpu.mem_read(buffer_start, buffer_size)
    fat = metadata[:block]
    assert fat[:3] == b"\xf8\xff\xff" and buffers.count(fat) == 1
    address = buffer_start + buffers.index(fat)
    # Media descriptor, status, last active link and report directory.
    damaged = bytearray(fat)
    for offset in (0, 3, 9, 23):
        damaged[offset] ^= 0x80
    cpu.mem_write(address, bytes(damaged))
    assert read(root - 1, 1) == damaged
    turn(BUS_RESET, 1)
    assert read(root - 1, 2) == metadata
    assert read(first, 2) == original
    print("Diagnostic RAM: generated FAT repaired on reset, staging retained")

    # Reject GPT, crossing the end of FAT, an oversized data phase and
    # an oversized command before OUT. Never truncate an editor write.
    for lba, count, size, key, asc in ((1, 1, 512, 7, 0x27), (2048+25, 2, 1024, 7, 0x27),
                                       (first, 1, 1024, 5, 0x24), (first, 3, 1536, 5, 0x24)):
        rw(lba, count, size=size)
        turn(DIAGNOSTIC, halt_out)
        failed(size, key, asc)

    for size, direction in ((64, 0), (512, 128), (0, 0)):
        rw(first, 1, size=size, direction=direction)
        if size:
            turn(DIAGNOSTIC, (0x80b6 << 16) if direction else halt_out)
            turn((0x86 << 16) if direction else clear_out, SECOND_IN)
        else:
            turn(DIAGNOSTIC, SECOND_IN)
        status(size, 2)
        turn(CLASS_RESET, 0)
    assert read(first, 2) == original

    # Preserve the editable root when a write also covers generated status.
    before = read(root, 2)
    proposal = bytearray(before)
    proposal[192] = 0xe5
    proposal[512] ^= 1
    write(root, proposal, halt_out)
    failed(1024, 7, 0x27)
    assert read(root, 2) == before
    write(root, proposal[:block])
    status()
    assert read(root) == proposal[:block]

    for reset in (CLASS_RESET, BUS_RESET):
        for cut in range(16):
            rw(first, 2)
            turn(DIAGNOSTIC, SECOND_OUT)
            for index in range(cut):
                inject(528, 31, bytes([index]) * 64)
                turn(DIAGNOSTIC, SECOND_OUT)
            # Even a simultaneous final OUT completion loses to reset.
            inject(528, 31, b"X" * 64)
            turn(reset | DIAGNOSTIC, int(reset == BUS_RESET))
            assert read(first, 2) == original

    for short in (0, 1, 63):
        rw(first, 2)
        turn(DIAGNOSTIC, SECOND_OUT)
        for _ in range(15):
            inject(528, 31, b"Y" * 64)
            turn(DIAGNOSTIC, SECOND_OUT)
        inject(528, 31, b"Y" * short)
        turn(DIAGNOSTIC, halt_out)
        failed(1024, 11, 0)
        assert read(first, 2) == original

    # Hold a live CDC reply while both storage channels accept distinct data.
    turn(BUS_RESET, 1)
    turn(0, 0)
    inject(208, 11, b"STOP\n")
    turn(0, 0)
    rw(first, 2)
    floppy = struct.pack(">BBIBHB", 0x2a, 0, 10, 0, 2, 0)
    inject(400, 23, struct.pack("<4sIIBBB16s", b"USBC", FLOPPY, 1024, 0, 0, 10, floppy))
    turn(BOTH, FIRST_OUT | SECOND_OUT, hold=1)
    for index in range(16):
        inject(400, 23, b"F" * 64)
        inject(528, 31, b"D" * 64)
        turn(BOTH, (FIRST_IN | SECOND_IN) if index == 15 else (FIRST_OUT | SECOND_OUT), hold=1)
        assert console[1] and packet(272, 13) == b"OK stopped\r\n"
    for offset, count, tag in ((336, 17, FLOPPY), (464, 25, DIAGNOSTIC)):
        assert packet(offset, count) == struct.pack("<4sIIB", b"USBS", tag, 0, 0)
    # Loss of the status ACK does not roll back a fully published RAM batch.
    turn(BUS_RESET, 1)
    assert read(first, 2) == b"D" * 1024
    inject(400, 23, struct.pack("<4sIIBBB16s", b"USBC", FLOPPY, 1024, 128, 0, 10,
                                bytes([0x28]) + floppy[1:]))
    for _ in range(16):
        turn(FLOPPY, FIRST_IN)
        assert packet(336, 17) == b"F" * 64
    turn(FLOPPY, FIRST_IN)
    assert packet(336, 17) == struct.pack("<4sIIB", b"USBS", FLOPPY, 0, 0)
    turn(FLOPPY, FIRST_OUT)
    print("Diagnostic RAM: protected batch, 32 reset cuts, short OUT, concurrent writes and CDC passed")


def exercise_editor_irq(complete, inject, packet):
    """Use register completions through IRQ20 and foreground, without synthetic plans."""
    def command(lba, write):
        cdb = struct.pack(">BBIBHB", 0x2a if write else 0x28, 0, lba, 0, 2, 0)
        inject(528, 31, struct.pack("<4sIIBBB16s", b"USBC", DIAGNOSTIC, 1024,
                                    0 if write else 128, 0, 10, cdb))
        complete(7)

    def status():
        assert packet(464, 25) == struct.pack("<4sIIB", b"USBS", DIAGNOSTIC, 0, 0)
        complete(6)

    def read(lba):
        command(lba, False)
        data = bytearray()
        for _ in range(16):
            data.extend(packet(464, 25))
            complete(6)
        status()
        assert len(data) == 1024
        return data

    def save(lba, data):
        command(lba, True)
        for offset in range(0, len(data), 64):
            inject(528, 31, data[offset:offset+64])
            complete(7)
        status()
        assert read(lba) == data

    # Two FAT12 clusters and one root directory entry, then rename in place.
    metadata = read(2049)
    content = b"editor\r\n" * 128
    save(2056, content)
    # Odd cluster 7 shares its low nibble with protected cluster 6.
    metadata[10] = (metadata[10] & 15) | 0x80
    metadata[11:14] = bytes([0, 255, (metadata[13] & 0xf0) | 15])
    config = 512 + 128
    entry = 512 + 192
    assert metadata[config:config+11] == b"CONFIG  INI"
    assert metadata[entry] in (0, 0xe5)
    metadata[entry:entry+32] = struct.pack("<11sB14xHI", b"EDITOR  TMP", 32, 7, len(content))
    save(2049, metadata)
    metadata[config] = 0xe5
    metadata[entry:entry+11] = b"CONFIG  INI"
    save(2049, metadata)
    assert read(2056) == content
    # Include the generated report directory in a metadata echo.
    reports = read(2048 + 15)
    echo = bytearray(reports)
    for offset in range(512, 1024, 32):
        if echo[offset + 11] == 1:
            echo[offset+18:offset+20] = b"\x95\x5d"
    command(2048 + 15, True)
    for offset in range(0, len(echo), 64):
        inject(528, 31, echo[offset:offset+64])
        complete(7)
    status()
    assert read(2048 + 15) == reports
    print("IRQ20 diagnostic RAM: two-sector data, FAT12, directory save and rename passed")
