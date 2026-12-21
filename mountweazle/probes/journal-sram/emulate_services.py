# SPDX-License-Identifier: MIT
"""Execute selected linked Thumb functions only. No board or MMIO mapping."""
import hashlib
import struct

import unicorn as uc
from unicorn import arm_const as arm

from size_layout import run

ARGS = (arm.UC_ARM_REG_R0, arm.UC_ARM_REG_R1, arm.UC_ARM_REG_R2, arm.UC_ARM_REG_R3)
PRESERVED = tuple(getattr(arm, f"UC_ARM_REG_R{i}") for i in range(4, 12))
MAX_STEPS = 50000
MAX_LENGTH = 2048
SPAN = MAX_LENGTH + 64
DATA = bytes((i * 37 + 11) % 256 for i in range(2 * SPAN))
PACKET = 64
PMA_WORDS = 256  # configuration C, two logical bytes per CPU word
WORD = struct.Struct("<I")


def verify(app, linked, base, capacity, ram, ram_bytes):
    binary = app / "services.bin"
    run("arm-none-eabi-objcopy", "-O", "binary", app / "services.elf", binary)
    image = binary.read_bytes()
    assert len(image) == linked["_ldat"] + linked["_edat"] - linked["_sdat"] - base
    cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
    cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
    cpu.mem_map(base, capacity, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
    cpu.mem_write(base, image)
    cpu.mem_map(ram, ram_bytes, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    stack = ram + ram_bytes
    stop = base  # vector table, never executed
    hits = set()
    for name in ("memcpy_fast", "memset_fast"):
        pc = linked[name]
        cpu.hook_add(uc.UC_HOOK_CODE, lambda _, addr, size, key: hits.add(key),
                     name, pc, pc)
    calls = 0

    def call(name, *args):
        nonlocal calls
        pc = linked[name]
        assert base < pc < base + len(image)
        cpu.reg_write(arm.UC_ARM_REG_SP, stack)
        cpu.reg_write(arm.UC_ARM_REG_LR, stop | 1)
        for reg in PRESERVED:
            cpu.reg_write(reg, 0xACED0000 + reg)
        for reg, value in zip(ARGS, args):
            cpu.reg_write(reg, value)
        cpu.emu_start(pc | 1, stop, count=MAX_STEPS)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == stop, (name, args)
        assert cpu.reg_read(arm.UC_ARM_REG_SP) == stack, (name, args)
        assert all(cpu.reg_read(r) == 0xACED0000 + r for r in PRESERVED), (name, args)
        calls += 1
        return cpu.reg_read(ARGS[0])

    check_memory(cpu, call, ram)
    assert hits == {"memcpy_fast", "memset_fast"}, hits
    memory_calls = calls
    check_banks(cpu, call, ram)
    print(f"Thumb {uc.__version__}: {memory_calls} memory, {calls-memory_calls} PMA calls, "
          f"both stock fast paths reached, image SHA256 {hashlib.sha256(image).hexdigest()}")


def check_memory(cpu, call, ram):
    lengths = (*range(66), 127, 128, 129, 511, 512, 513, MAX_LENGTH)
    for suffix, step in (("", 1), ("4", 4), ("8", 8)):
        for n in lengths:
            for dst in range(16, 32, step):
                for operation, src in (("cpy", SPAN + 31 - dst if not suffix else SPAN),
                                       ("move", dst - step), ("move", dst + step),
                                       ("move", dst), ("set", None), ("clr", None)):
                    cpu.mem_write(ram, DATA)
                    expected = bytearray(DATA)
                    if src is not None:
                        args = (ram + dst, ram + src, n)
                        expected[dst:dst+n] = DATA[src:src+n]
                    else:
                        value = 0x1234ABCD if operation == "set" else 0
                        args = (ram + dst, n, value) if value else (ram + dst, n)
                        expected[dst:dst+n] = bytes([value & 255]) * n
                    call("__aeabi_mem" + operation + suffix, *args)
                    assert cpu.mem_read(ram, len(DATA)) == expected, (operation, suffix, args)


def check_banks(cpu, call, ram):
    # Independent configuration C offsets and descriptor words from USB_PMA.md.
    pma_bytes = PMA_WORDS * WORD.size
    payload = ram + pma_bytes + 1  # deliberately unaligned
    count = payload + PACKET + 3
    for n in range(PACKET + 1):
        pma = bytearray(b"\xa5" * pma_bytes)
        for index, value in ((16, 336), (22, 400), (23, 0x8400 | n)):
            WORD.pack_into(pma, index * WORD.size, value)
        for i in range(0, PACKET, 2):
            WORD.pack_into(pma, (200 + i//2) * WORD.size,
                           0xFEED0000 | int.from_bytes(DATA[i:i+2], "little"))
        cpu.mem_write(ram, bytes(pma))
        cpu.mem_write(payload, DATA[:PACKET])
        assert call("mw_bulk_stage_in", ram, payload, n) == 1
        WORD.pack_into(pma, 17 * WORD.size, n)
        for i in range(0, n, 2):
            WORD.pack_into(pma, (168 + i//2) * WORD.size,
                           int.from_bytes(DATA[i:min(i+2, n)], "little"))
        assert cpu.mem_read(ram, pma_bytes) == pma
        guard = b"\xee" * (PACKET + 2)
        cpu.mem_write(payload - 1, guard)
        cpu.mem_write(count, WORD.pack(0xffffffff))
        if n:
            assert not call("mw_bulk_read_out", ram, payload, n-1, count)
            assert cpu.mem_read(payload - 1, len(guard)) == guard
            assert cpu.mem_read(count, WORD.size) == WORD.pack(0xffffffff)
        assert call("mw_bulk_read_out", ram, payload, n, count) == 1
        assert cpu.mem_read(count, WORD.size) == WORD.pack(n)
        assert cpu.mem_read(payload - 1, len(guard)) == guard[:1] + DATA[:n] + guard[n+1:]
        assert cpu.mem_read(ram, pma_bytes) == pma
    assert not call("mw_bulk_stage_in", ram, payload, PACKET+1)
    assert cpu.mem_read(ram, pma_bytes) == pma
    for invalid in (0, 0x8001, 0x8441, 0x87ff, 0xffff):
        cpu.mem_write(ram + 23 * WORD.size, WORD.pack(invalid))
        assert not call("mw_bulk_read_out", ram, payload, PACKET, count)

    # Independent golden EP4 TX and EP5 RX transitions. Status is toggle-on-one.
    halt, clear, arm_bank = 1, 2, 3
    for ep, nak1, stall1, nak0, valid0 in (
        (0x84, 0x0064, 0x0054, 0x0024, 0x0034),
        (0x05, 0x6005, 0x5005, 0x2005, 0x3005),
    ):
        for old, action, expected in ((nak1, halt, stall1), (stall1, clear, nak0),
                                      (nak1, clear, nak0), (nak0, arm_bank, valid0)):
            plan = call("mw_bulk_plan", old, ep, action)
            assert plan & 0x8080 == 0x8080
            assert old ^ (plan & 0x7070) == expected
        for old in (stall1, valid0, nak0 | 0x80, nak0 | 0x8000, nak0 | 0x100):
            assert not call("mw_bulk_plan", old, ep, arm_bank)


def check_cdc(cpu, execute, base, scratch):
    """Execute the growth link's C bridge against isolated SRAM, never MMIO."""
    tx_address, rx_address = 12, 10
    rx_start, tx_start = 208, 272
    payload = scratch + PMA_WORDS * WORD.size
    count = payload + PACKET
    for size in range(PACKET + 1):
        expected = bytearray(b"\xa5" * (PMA_WORDS * WORD.size))
        for index, value in ((rx_address, rx_start), (rx_address + 1, 0x8400 | size),
                             (tx_address, tx_start)):
            WORD.pack_into(expected, index * WORD.size, value)
        for offset in range(0, size, 2):
            pair = int.from_bytes(DATA[offset:offset + 2], "little")
            WORD.pack_into(expected, (rx_start + offset) * 2, pair)
        cpu.mem_write(scratch, bytes(expected))
        cpu.mem_write(payload, b"\xee" * PACKET)
        assert execute("mw_cdc_plan", base, scratch, 0x2002, 2) == 0x9082
        assert execute("mw_cdc_plan", base, scratch, 0x23, 0x83) == 0x8093
        assert execute("mw_cdc_read_out", base, scratch, payload, PACKET, count)
        assert cpu.mem_read(count, WORD.size) == WORD.pack(size)
        assert cpu.mem_read(payload, PACKET) == DATA[:size] + b"\xee" * (PACKET - size)
        assert execute("mw_cdc_stage_in", base, scratch, payload, size)
        WORD.pack_into(expected, (tx_address + 1) * WORD.size, size)
        for offset in range(0, size, 2):
            pair = int.from_bytes(DATA[offset:min(offset + 2, size)], "little")
            WORD.pack_into(expected, (tx_start + offset) * 2, pair)
        assert cpu.mem_read(scratch, len(expected)) == expected
    print("Thumb CDC PMA lengths 0 through 64 passed")


def verify_crash(app, linked, base, capacity, ram, ram_bytes, source):
    """Run optimized panics and a simulated warm restart. No device I/O."""
    binary = app / "crash.bin"
    run("arm-none-eabi-objcopy", "-O", "binary", app / "services.elf", binary)
    image = binary.read_bytes()
    assert len(image) <= capacity
    stop = linked["mw_crash_stop"]
    output = linked["u_buf"]  # idle in this isolated emulator
    stack = linked["_thread_stacktop"]
    start, end = linked["mw_retained_start"], linked["mw_retained_end"]
    assert linked["_edat"] <= start < end <= linked["_irq_stackbottom"]
    report_limit = 192  # Independent bound for the Rust output array.
    word_bytes = 4
    mailbox_bytes = report_limit + 2 * word_bytes  # marker and CRC
    assert end - start == mailbox_bytes and start % word_bytes == 0
    stack_bottom = linked["_thread_stackbottom"]
    assert output + report_limit < ram + ram_bytes
    lines = source.read_text().splitlines()
    for scenario, kind, marker, suffix in (
        (1, "assert", "controller_assert!(LOG,", " in mw_measure_crash"),
        (2, "panic", "assert!(scenario", ""),
    ):
        cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
        cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
        cpu.mem_map(base, capacity, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
        cpu.mem_write(base, image)
        cpu.mem_map(ram, ram_bytes, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        # BSS starts zeroed. Copy initialized statics as startup would.
        cpu.mem_write(linked["_sdat"], image[linked["_ldat"] - base:])

        # Observe SP at every instruction, including nested formatting and CRC.
        # This models an empty thread stack, without interrupts or caller frames.
        peaks = {}
        lowest = stack

        def track_stack(machine, _address, _size, _data):
            nonlocal lowest
            current = machine.reg_read(arm.UC_ARM_REG_SP)
            assert stack_bottom <= current <= stack
            lowest = min(lowest, current)

        cpu.hook_add(uc.UC_HOOK_CODE, track_stack)

        def execute(name, until, *args):
            nonlocal lowest
            lowest = stack
            cpu.reg_write(arm.UC_ARM_REG_SP, stack)
            cpu.reg_write(arm.UC_ARM_REG_LR, base | 1)
            for register, value in zip(ARGS, args):
                cpu.reg_write(register, value)
            cpu.emu_start(linked[name] | 1, until, count=MAX_STEPS)
            assert cpu.reg_read(arm.UC_ARM_REG_PC) == until, name
            peaks[name] = max(peaks.get(name, 0), stack - lowest)
            return cpu.reg_read(ARGS[0])

        if scenario == 1:
            assert output + (PMA_WORDS + 1) * WORD.size + PACKET <= ram + ram_bytes
            check_cdc(cpu, execute, base, output)
        cpu.mem_write(start, b"\xA5" * (end - start))
        assert execute("mw_crash_report", base, output) == 0xffffffff
        execute("mw_crash_cold", base)
        canary = b"after report"
        cpu.mem_write(output + report_limit, canary)
        execute("mw_measure_crash", base, 7, 41, 0)
        assert execute("mw_crash_report", base, output) == 0
        execute("mw_measure_crash", stop, 7, 42, scenario)
        length = execute("mw_crash_report", base, output)
        assert 0 < length <= report_limit
        record = bytes(cpu.mem_read(output, length)).decode("ascii")
        line, = (number for number, text in enumerate(lines, 1) if marker in text)
        prefix = f"CRITICAL Rust {kind} boot=7 last_uptime_s=42\r\nfootprint.rs:{line}:"
        assert record.startswith(prefix) and record.endswith(suffix + "\r\n"), record
        assert int(record[len(prefix):-(len(suffix) + 2)]) > 0
        # Re-enter the handler in the emulator only. The first record wins.
        execute("mw_measure_crash", stop, 7, 43, 3 - scenario)
        assert execute("mw_crash_report", base, output) == length
        assert cpu.mem_read(output, length) == record.encode()
        assert cpu.mem_read(output + report_limit, len(canary)) == canary
        # Recreate application startup with only the mailbox retained.
        saved = bytes(cpu.mem_read(start, end - start))
        cpu.mem_write(ram, bytes(ram_bytes))
        cpu.mem_write(start, saved)
        cpu.mem_write(linked["_sdat"], image[linked["_ldat"] - base:])
        assert execute("mw_crash_report", base, output) == length
        assert cpu.mem_read(output, length) == record.encode()
        cpu.mem_write(start + word_bytes, bytes([saved[word_bytes] ^ 1]))
        assert execute("mw_crash_report", base, output) == 0xffffffff
        # Recovery must not put even one complete report back on stack.
        assert peaks["mw_crash_report"] < report_limit
        print(f"Crash probe stack peaks {peaks} within {stack - stack_bottom} B")
        print("Verified terminal Thumb log and warm reconstruction", repr(record))
