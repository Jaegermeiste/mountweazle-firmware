# SPDX-License-Identifier: MIT
"""Exercise the integrated store link with no application flash mapped."""
import struct

from unicorn import (Uc, UC_ARCH_ARM, UC_MODE_MCLASS, UC_MODE_THUMB,
                     UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE)
from unicorn.arm_const import (UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_PRIMASK,
                               UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_SP)

SRAM, STOP = 0x20000000, 0x20000020
STATUS, TICK, VTOR = 0x4002200C, 0xE000E018, 0xE000ED08
BUSY, PROGRAM, PROTECT, DONE = 1, 4, 16, 32
REJECT, TIMEOUT, ERROR, INCOMPLETE = 1, 2, 4, 8


def verify_busy(blob, symbols):
    start = symbols["_journal_start"]
    end = symbols["_journal_end"]
    assert start == symbols["journal_vectors"] and start % 512 == 0
    assert len(blob) == end - start
    for index in (2, 3):
        assert struct.unpack_from("<I", blob, index * 4)[0] == symbols["unexpected_vector"] | 1

    def trial(mask, samples, expected, ticks=10, polls=8, initial=0):
        cpu = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
        cpu.mem_map(SRAM, 32768)
        cpu.mem_map(STATUS & ~4095, 4096)
        cpu.mem_map(VTOR & ~4095, 4096)
        cpu.mem_write(start, blob)
        original = symbols["vector_table"]
        cpu.mem_write(VTOR, struct.pack("<I", original))
        top = symbols["_thread_stacktop"]
        for register, value in ((UC_ARM_REG_SP, top), (UC_ARM_REG_LR, STOP | 1),
                                (UC_ARM_REG_R0, ticks), (UC_ARM_REG_R1, polls),
                                (UC_ARM_REG_PRIMASK, mask)):
            cpu.reg_write(register, value)
        writes = []
        steps = 0
        launched = False
        observed = -1
        last = 0
        first = True
        low = top

        def protected():
            assert cpu.reg_read(UC_ARM_REG_PRIMASK) == 1
            assert cpu.mem_read(VTOR, 4) == struct.pack("<I", start)

        def execute(uc, address, size, data):
            nonlocal steps, launched, low
            assert start <= address < end
            low = min(low, uc.reg_read(UC_ARM_REG_SP))
            steps += 1
            if address == symbols["mw_busy_launch"]:
                protected()
                assert not first and not launched and observed == -1 and samples
                launched = True

        def write(uc, access, address, size, value, data):
            if symbols["_thread_stackbottom"] <= address <= top - size:
                return
            # No access to command, pending interrupt or endpoint controls.
            assert address == VTOR and size == 4 and not last & BUSY
            assert uc.reg_read(UC_ARM_REG_PRIMASK) == 1
            writes.append(value)

        def read(uc, access, address, size, value, data):
            nonlocal observed, last, first
            if SRAM <= address < SRAM + 32768:
                return
            if address == VTOR:
                return
            protected()
            assert size == 4 and address in (TICK, STATUS)
            if address == STATUS:
                if first:
                    assert not launched
                    first = False
                    last = initial
                elif not launched:
                    assert last == BUSY
                    last = DONE
                else:
                    observed += 1
                    last = samples[min(observed, len(samples) - 1)][0]
                value = last
            else:
                # Begin two ticks before wrap. Samples give cumulative time.
                elapsed = samples[min(observed, len(samples) - 1)][1] if launched else 0
                value = (2 - elapsed) & 0xffffff
            uc.mem_write(address, struct.pack("<I", value))

        cpu.hook_add(UC_HOOK_CODE, execute)
        cpu.hook_add(UC_HOOK_MEM_WRITE, write)
        cpu.hook_add(UC_HOOK_MEM_READ, read)
        cpu.emu_start(symbols["mw_busy_trial"] | 1, STOP, count=2048)
        assert first == (not ticks or not polls)
        assert low >= top - 128 and launched == bool(samples)
        if expected is None:
            protected()
            assert steps == 2048 and observed > polls and writes == [start]
            return 0
        assert cpu.reg_read(UC_ARM_REG_PC) == STOP and observed + 1 == len(samples)
        assert cpu.reg_read(UC_ARM_REG_R0) == expected
        assert cpu.reg_read(UC_ARM_REG_PRIMASK) == mask
        assert writes == ([start, original] if ticks and polls else [])
        assert steps <= 256
        return steps

    for mask in (0, 1):
        trial(mask, [], REJECT, ticks=0)
        trial(mask, [], REJECT, polls=0)
        for stale in (BUSY, DONE, PROGRAM, PROTECT):
            trial(mask, [], REJECT, initial=stale)
        trial(mask, [(DONE, 1)], 0)
        normal = trial(mask, [(BUSY, 2), (BUSY, 4), (DONE, 9)], 0)
        trial(mask, [(0, 1)], INCOMPLETE)
        trial(mask, [(DONE | PROTECT, 1)], ERROR)
        trial(mask, [(BUSY | PROGRAM, 1), (DONE, 3)], ERROR)
        trial(mask, [(BUSY, 7), (DONE, 10)], TIMEOUT)
        trial(mask, [(BUSY, 10), (BUSY, 11), (DONE | PROGRAM, 12)], TIMEOUT | ERROR)
        trial(mask, [(BUSY, 0), (BUSY, 0), (DONE, 0)], TIMEOUT, polls=2)
        trial(mask, [(BUSY, 0)], None)
    print(f"SRAM busy fence: both interrupt masks passed, three samples {normal} instructions")
