# SPDX-License-Identifier: MIT
"""Exercise the integrated store link with no application flash mapped."""
import struct

from unicorn import (Uc, UC_ARCH_ARM, UC_MODE_MCLASS, UC_MODE_THUMB,
                     UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE)
from unicorn.arm_const import (UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_PRIMASK,
                               UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R2, UC_ARM_REG_SP)

SRAM, STOP = 0x20000000, 0x20000020
STATUS, TICK, VTOR = 0x4002200C, 0xE000E018, 0xE000ED08
BUSY, PROGRAM, PROTECT, DONE = 1, 4, 16, 32
REJECT, TIMEOUT, ERROR, INCOMPLETE = 1, 2, 4, 8


PWC, MONITOR, CLKINT = 0x40007000, 0x40007004, 0x40021008
PWC_CLOCK = 1 << 28


RESET, AHB, APB = 0x40021024, 0x40021014, 0x4002101C
WDT, DIV, RELOAD, UPDATE = 0x40003000, 0x40003004, 0x40003008, 0x4000300C
WDT_RESET = 1 << 29
SETTINGS, JOURNAL = 15, 23


# V4.1 private maintenance owner, 8 MHz crystal and PLL x18.
CRM, CFG, MISC2 = 0x40021000, 0x40021004, 0x40021054
CLOCK_144 = 0xA845E40A
INTEN, RISING, FALLING, PENDING = 0x40010400, 0x40010408, 0x4001040C, 0x40010414
WARNING = 1 << 16


def supply(cpu):
    cpu.mem_map(INTEN & ~4095, 4096)
    for address, value in ((CRM, 0x03030000), (CFG, CLOCK_144),
                           (INTEN, WARNING), (RISING, WARNING), (FALLING, WARNING)):
        cpu.mem_write(address, struct.pack("<I", value))
    cpu.mem_map(PWC, 4096)
    cpu.mem_write(APB, struct.pack("<I", PWC_CLOCK))
    cpu.mem_write(PWC, struct.pack("<I", 0xf0))


def verify_busy(blob, symbols):
    start = symbols["_journal_start"]
    end = symbols["_journal_end"]
    assert start == symbols["journal_vectors"] and start % 512 == 0
    assert len(blob) == end - start
    for index in (2, 3):
        assert struct.unpack_from("<I", blob, index * 4)[0] == symbols["unexpected_vector"] | 1

    def trial(mask, samples, expected, ticks=10, polls=8, initial=0,
              grant=SETTINGS, override=None, denied=False, stuck_entry=False):
        cpu = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
        cpu.mem_map(SRAM, 32768)
        cpu.mem_map(STATUS & ~4095, 4096)
        cpu.mem_map(VTOR & ~4095, 4096)
        cpu.mem_map(RESET & ~4095, 4096)
        cpu.mem_map(WDT, 4096)
        supply(cpu)
        cpu.mem_write(symbols["sysclk_mhz"], struct.pack("<I", 144))
        cpu.mem_write(RELOAD, struct.pack("<I", 4095))
        if override:
            address, value = override
            cpu.mem_write(address, struct.pack("<I", value))
        cpu.mem_write(start, blob)
        original = symbols["vector_table"]
        cpu.mem_write(VTOR, struct.pack("<I", original))
        top = symbols["_thread_stacktop"]
        for register, value in ((UC_ARM_REG_SP, top), (UC_ARM_REG_LR, STOP | 1),
                                (UC_ARM_REG_R0, ticks), (UC_ARM_REG_R1, polls), (UC_ARM_REG_R2, grant),
                                (UC_ARM_REG_PRIMASK, mask)):
            cpu.reg_write(register, value)
        writes = []
        countdown = None
        reset = 0
        claimed = symbols["claimed"]
        assert end <= claimed < SRAM + 32768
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
            nonlocal steps, launched, low, countdown, reset
            # Synthetic independent clock. Advance four LICK pulses per
            # instruction, regardless of flash status, SysTick or PRIMASK.
            if countdown is not None:
                countdown -= 4
                if countdown == 0:
                    reset = WDT_RESET
                    uc.emu_stop()
                    return
            assert start <= address < end
            low = min(low, uc.reg_read(UC_ARM_REG_SP))
            steps += 1
            if address == symbols["mw_busy_launch"]:
                protected()
                assert not first and not launched and observed == -1 and samples
                launched = True

        def write(uc, access, address, size, value, data):
            nonlocal countdown
            if symbols["_thread_stackbottom"] <= address <= top - size:
                return
            if address == claimed:
                assert size == 4 and value == grant and not writes
                assert uc.reg_read(UC_ARM_REG_PRIMASK) == 1
                assert not any(uc.mem_read(claimed, 4))
                return
            if address == WDT:
                protected()
                assert size == 4 and value == 0xCCCC and countdown is None
                assert uc.mem_read(claimed, 4) == struct.pack("<I", grant)
                countdown = 4096 * 4
                return
            # No access to flash commands, pending IRQ or endpoint controls.
            assert address == VTOR and size == 4 and not last & BUSY
            assert uc.reg_read(UC_ARM_REG_PRIMASK) == 1
            writes.append(value)

        def read(uc, access, address, size, value, data):
            nonlocal observed, last, first
            if SRAM <= address < SRAM + 32768:
                return
            if address in (RESET, AHB, APB, DIV, RELOAD, UPDATE, VTOR, PWC, MONITOR, CLKINT,
                           CRM, CFG, MISC2, INTEN, RISING, FALLING, PENDING):
                assert size == 4 and uc.reg_read(UC_ARM_REG_PRIMASK) == 1
                return
            protected()
            assert size == 4 and address in (TICK, STATUS)
            assert countdown is not None
            if address == STATUS:
                if first:
                    assert not launched
                    first = False
                    last = initial
                elif not launched:
                    assert last == BUSY
                    last = BUSY if stuck_entry else DONE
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
        cpu.emu_start(symbols["mw_busy_trial"] | 1, STOP, count=4608)
        refused = denied or not ticks or not polls
        assert first == refused and (countdown is None) == refused
        assert cpu.mem_read(claimed, 4) == struct.pack("<I", 0 if refused else grant)
        assert low >= top - 128 and launched == bool(samples)
        if expected is None:
            protected()
            assert reset == WDT_RESET and writes == [start] and last & BUSY
            assert stuck_entry or observed > polls
            return reset
        assert not reset
        assert cpu.reg_read(UC_ARM_REG_PC) == STOP and observed + 1 == len(samples)
        assert cpu.reg_read(UC_ARM_REG_R0) == expected
        assert cpu.reg_read(UC_ARM_REG_PRIMASK) == mask
        assert writes == ([start, original] if not refused else [])
        assert steps <= 256
        measured = steps
        if not refused:
            # No second lease even after a successful operation.
            cpu.reg_write(UC_ARM_REG_R0, ticks)
            cpu.reg_write(UC_ARM_REG_R1, polls)
            cpu.reg_write(UC_ARM_REG_R2, JOURNAL)
            cpu.reg_write(UC_ARM_REG_LR, STOP | 1)
            cpu.emu_start(symbols["mw_busy_trial"] | 1, STOP, count=128)
            assert cpu.reg_read(UC_ARM_REG_PC) == STOP and cpu.reg_read(UC_ARM_REG_R0) == REJECT
            assert cpu.reg_read(UC_ARM_REG_PRIMASK) == mask and writes == [start, original]
        return measured

    for mask in (0, 1):
        for grant in range(32):
            if grant not in (SETTINGS, JOURNAL):
                trial(mask, [], REJECT, grant=grant, denied=True)
        trial(mask, [], REJECT, grant=0x8000000F, denied=True)
        for register in ((RESET, WDT_RESET), (RESET, 1 << 30), (AHB, 1), (AHB, 2),
                         (APB, PWC_CLOCK | (1 << 23)), (PWC, 0), (PWC, 0xd0),
                         (APB, 0), (MONITOR, 4), (CLKINT, 128), (DIV, 1), (RELOAD, 4094), (UPDATE, 1), (UPDATE, 2)):
            trial(mask, [], REJECT, override=register, denied=True)
        trial(mask, [(DONE, 1)], 0, grant=JOURNAL)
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
        trial(mask, [], None, initial=BUSY, stuck_entry=True)
        flags = trial(mask, [(BUSY, 0)], None)
    print(f"Detached SRAM and independent watchdog: both masks passed, three samples {normal} instructions")
    return flags
