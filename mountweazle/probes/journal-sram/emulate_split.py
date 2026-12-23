# SPDX-License-Identifier: MIT
"""Exercise the retained foreground loop against synthetic PMA, without MMIO."""
import struct

import unicorn as uc
from unicorn import arm_const as arm

from emulate_services import ARGS, WORD
from size_layout import run

FLOPPY, DIAGNOSTIC = 1, 2
BOTH = FLOPPY | DIAGNOSTIC
CLASS_RESET, BUS_RESET, LATE, HOLD_CONSOLE = 4, 8, 16, 32
# Expected toggle writes, independent of the register planner.
FIRST_IN, SECOND_IN = 0x8094, 0x8096 << 16
FIRST_OUT, SECOND_OUT = 0x9085, 0x9087 << 16
PMA_BYTES = 592
RX_SIZE = 0x8400
STARTUP_BYTES = 3 * 1024
# Validation and initial record checksums cost more than a single poll.
STARTUP_STEPS = 2_000_000
POLL_STEPS = 100_000


def verify_split(app, linked, base, capacity, ram, ram_bytes):
    binary = app / "split.bin"
    run("arm-none-eabi-objcopy", "-O", "binary", app / "services.elf", binary)
    image = binary.read_bytes()
    assert len(image) == linked["_ldat"] + linked["_edat"] - linked["_sdat"] - base
    assert len(image) <= capacity
    for name in ("mw_split_stage_in", "mw_split_read_out", "mw_split_plan"):
        assert base < linked[name] < base + len(image)
    peaks = {}
    for ufi in (False, True):
        exercise(image, linked, base, capacity, ram, ram_bytes, ufi, peaks)
    print(f"Thumb split peaks {peaks} B, thread budget "
          f"{linked['_thread_stacktop'] - linked['_thread_stackbottom']} B")


def exercise(image, linked, base, capacity, ram, ram_bytes, ufi, peaks):
    cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
    cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
    cpu.mem_map(base, capacity, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
    cpu.mem_write(base, image)
    cpu.mem_map(ram, ram_bytes, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    cpu.mem_write(linked["_sdat"], image[linked["_ldat"] - base:])
    # Independent synthetic arguments in idle memory. Bootstrap on a
    # separate measured stack to expose oversize constructors safely.
    pma = linked["u_buf"]
    state = linked["mw_split_storage"]
    log = linked["mw_log_storage"]
    assert pma + 2 * PMA_BYTES <= ram + ram_bytes
    # The last reservation before u_buf is charged to the split link.
    # Only startup may use it. Poll on the actual linked thread stack.
    top = pma
    bottom = top - STARTUP_BYTES
    assert linked["_thread_stacktop"] <= linked["mw_split_buffers"] < state < log < bottom
    assert all(address % 8 == 0 for address in (state, log, bottom, top))
    lowest = top

    def observe(machine, _pc, _size, _data):
        nonlocal lowest
        current = machine.reg_read(arm.UC_ARM_REG_SP)
        assert bottom <= current <= top, (hex(current), hex(bottom))
        lowest = min(lowest, current)

    cpu.hook_add(uc.UC_HOOK_CODE, observe)

    def call(name, *args):
        nonlocal lowest
        lowest = top
        cpu.reg_write(arm.UC_ARM_REG_SP, top)
        cpu.reg_write(arm.UC_ARM_REG_LR, base | 1)
        for register, value in zip(ARGS, args, strict=True):
            cpu.reg_write(register, value)
        steps = STARTUP_STEPS if name == "mw_split_init" else POLL_STEPS
        cpu.emu_start(linked[name] | 1, base, count=steps)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == base, (name, hex(cpu.reg_read(arm.UC_ARM_REG_PC)), top - lowest)
        assert cpu.reg_read(arm.UC_ARM_REG_SP) == top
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

    assert call("mw_split_init", state, log, int(ufi), linked["mw_split_buffers"]) == 1
    top = linked["_thread_stacktop"]
    bottom = linked["_thread_stackbottom"]
    for index, offset in ((0, 64), (2, 128), (4, 192), (10, 208), (12, 272),
                          (16, 336), (22, 400), (24, 464), (30, 528)):
        word(index, offset)
    for offset, count, tag, width in ((400, 23, FLOPPY, 12 if ufi else 6),
                                      (528, 31, DIAGNOSTIC, 6)):
        inject(offset, count, struct.pack("<4sIIBBB16s", b"USBC", tag, 36, 128,
                                          0, width, b"\x12\0\0\0\x24"))
    inject(208, 11, b"STATUS\n")

    def turn(flags, expected):
        actual = call("mw_measure_split", state, log, pma, flags)
        assert actual == expected, (ufi, flags, hex(actual), hex(expected))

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
