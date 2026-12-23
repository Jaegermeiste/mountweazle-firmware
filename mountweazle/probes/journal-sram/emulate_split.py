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

    frame = pma + 2 * PMA_BYTES
    registers = struct.Struct("<I10H")
    assert frame + registers.size <= ram + ram_bytes
    armed_in = [False, False]
    console = [False, False]

    def completion(index):
        # Alternate DTOG across transactions. Only the addressed CTR clears.
        toggle = (turn.sequence & 1)
        if armed_in[index]:
            stopped = 0x24 + 2 * index + (toggle << 6)
            return stopped | 0x80, stopped
        stopped = 0x2005 + 2 * index + (toggle << 14)
        return stopped | 0x8000, stopped

    def turn(flags, expected, override=None, hold=None, bad_rx=False):
        turn.sequence += 1
        primary = completion(0) if flags & FLOPPY else (0, 0)
        secondary = completion(1) if flags & DIAGNOSTIC else (0, 0)
        captures = []
        for index, (stopped, ctr) in enumerate(((0x2002, 0x8000), (0x23, 0x80))):
            if flags & HOLD_CONSOLE or hold == index:
                captures.extend((0, 0))
            else:
                pending = stopped | ctr if console[index] else 0
                captures.extend((pending, stopped))
        if bad_rx:
            captures[0] = 0x2082
        cpu.mem_write(frame, registers.pack(flags & ~(BOTH | HOLD_CONSOLE),
                                           *(override or primary), *secondary, *captures, 0, 0))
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
        if flags & CLASS_RESET:
            armed_in[1] = False
        for index, mask in enumerate((0xffff, 0xffff0000)):
            if actual & mask:
                armed_in[index] = (actual & mask) == (FIRST_IN, SECOND_IN)[index]

    turn.sequence = 0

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
    request(1, 18, b"\x03\0\0\0\x12\0")
    turn(BOTH, FIRST_IN | SECOND_IN)
    for offset, count in ((336, 17), (464, 25)):
        sense = packet(offset, count)
        assert len(sense) == 18 and sense[0] == 0x70 and sense[2] == 0
    turn(BOTH, FIRST_IN | SECOND_IN)
    status()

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
    def sense_for(lun, key, interrupted=False):
        request(lun, 18, b"\x03\0\0\0\x12\0")
        turn(FLOPPY, FIRST_IN)
        reply = packet(336, 17)
        assert len(reply) == 18 and reply[2] == key, reply.hex()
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
    sense_for(1, 5)
    sense_for(1, 0)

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
