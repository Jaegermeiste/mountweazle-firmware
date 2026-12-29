# SPDX-License-Identifier: MIT
"""AT32F403A RM 2.06 chapter 10, word and byte non-reflected CRC profile."""
import struct
import unicorn as uc

from emulate_busy import AHB

BASE = 0x40023000
ENABLE = 1 << 6
WORD = struct.Struct("<I")


def install(cpu):
    """Require explicit initialization for each acquisition of the gated unit."""
    state = None
    initialized = set()

    def access(machine, kind, address, size, value, _):
        nonlocal state
        tail = kind == uc.UC_MEM_WRITE and address == BASE and size == 1
        if (size != 4 and not tail) or not WORD.unpack(machine.mem_read(AHB, 4))[0] & ENABLE:
            raise AssertionError("ungated or narrow CRC access")
        offset = address - BASE
        if kind == uc.UC_MEM_READ:
            if offset or state is None:
                raise AssertionError("invalid CRC read")
            machine.mem_write(BASE, WORD.pack(state))
            state = None
        elif offset in (16, 20):
            if value != {16: 0xffffffff, 20: 0x04c11db7}[offset]:
                raise AssertionError("unexpected CRC configuration")
            initialized.add(offset)
        elif offset == 8 and value == 1 and initialized == {16, 20}:
            initialized.clear()
            state = 0xffffffff
        elif offset == 0 and state is not None:
            state ^= value << (32 - 8 * size)
            for _ in range(8 * size):
                state = ((state << 1) & 0xffffffff) ^ (0x04c11db7 if state >> 31 else 0)
        else:
            raise AssertionError("unexpected CRC operation")

    # Decode the alias separately from the firmware. A bad address must
    # never grant the clock, even if it lands on this same mapped page.
    alias = 0x42420298

    def gate(machine, kind, address, size, value, _):
        if address != alias or size != 4 or value not in (0, 1) or kind != uc.UC_MEM_WRITE:
            raise AssertionError("invalid CRC clock alias")
        clocks, = WORD.unpack(machine.mem_read(AHB, 4))
        machine.mem_write(AHB, WORD.pack((clocks & ~ENABLE) | (ENABLE if value else 0)))

    page = alias & ~4095
    cpu.mem_map(page, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    cpu.hook_add(uc.UC_HOOK_MEM_READ | uc.UC_HOOK_MEM_WRITE, gate, begin=page, end=page + 4095)
    cpu.mem_map(BASE, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    cpu.hook_add(uc.UC_HOOK_MEM_READ | uc.UC_HOOK_MEM_WRITE, access, begin=BASE, end=BASE + 4095)
