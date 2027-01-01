# SPDX-License-Identifier: MIT
"""SysTick register model. Only the linked foreground advances scheduler time."""
import unicorn as uc
from unicorn import arm_const as arm

from irq_replay import CNTR

MASK = (1 << 24) - 1
PER_MS = 27000
CTRL, LOAD, VAL = 0x10, 0x14, 0x18


class Counter:
    timer = 0
    reload = 0
    current = 0
    crossed = False
    race = False
    ticks = 0
    step = 5 * PER_MS

    def vector_write(self, cpu, offset, size, value, data):
        if offset not in (CTRL, LOAD, VAL):
            return super().vector_write(cpu, offset, size, value, data)
        assert size == 4 and cpu.reg_read(arm.UC_ARM_REG_PRIMASK)
        if offset == CTRL:
            assert value == int(self.phase == "boot")
            if not self.challenge("timer enable"):
                self.timer = value
        elif offset == LOAD:
            assert value == MASK and not self.timer
            if not self.challenge("timer reload"):
                self.reload = value
        else:
            assert value == 0 and not self.timer
            self.current = 0

    def vector_read(self, cpu, offset, size, data):
        if offset not in (CTRL, LOAD, VAL):
            return super().vector_read(cpu, offset, size, data)
        assert size == 4
        if offset == CTRL:
            if self.race:
                self.race = False
                self.step = self.current + 1
                self.advance()
            result = self.timer | (int(self.crossed) << 16)
            self.crossed = False
            return result
        if offset == LOAD:
            return self.reload
        if self.phase == "boot" and self.timer and not self.challenge("timer frozen"):
            self.current = (self.current - 1) & MASK
        return self.current

    def advance(self):
        self.crossed |= self.step >= (self.current or MASK + 1)
        self.current = (self.current - self.step) & MASK
        self.ticks += self.step
        self.now = self.ticks // PER_MS

    def turn(self, expected=None):
        super().turn(expected)
        assert self.load(self.control) == self.now

    def require_stop(self):
        cpu = self.cpu
        self.phase = "timer stop"
        self.count = 0
        self.until = self.symbols["board_result"]
        cpu.emu_start(self.symbols["board_loop"] | 1, 0, count=1000)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == self.symbols["board_stop"]
        assert cpu.reg_read(arm.UC_ARM_REG_PRIMASK) and not self.timer
        assert not self.enabled and not self.reg[CNTR] and not self.reg[0x4c] and not self.output()


def qualify(model, image, symbols, listing):
    def fresh(inject=None):
        return model(image, symbols, listing, False, inject)

    for fault in ("timer enable", "timer reload", "timer frozen"):
        fresh(fault)
    board = fresh()
    # Make three partial intervals add to exactly one, then sample
    # the counter at zero and again on its first tick after reload.
    for step in [1, PER_MS - 2, 1] + [50 * PER_MS] * 12 + [board.current - 601 * PER_MS, 1]:
        board.step = step
        board.turn()
    assert board.current == MASK
    board.step = 0
    for _ in range(1023):
        board.turn()
    board.require_stop()
    board = fresh()
    board.step = 50 * PER_MS + 1
    board.advance()
    board.require_stop()
    board = fresh()
    board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
    board.reset_bus()
    for _ in range(500):
        board.turn()
    board.lease()
    assert board.output() >> 8 == 2
    board.timer |= 2
    board.require_stop()
    board = fresh()
    board.reload -= 1
    board.require_stop()
    board = fresh()
    board.store(board.control, 0xffffffff)
    board.advance()
    board.require_stop()
    board = fresh()
    board.step = 50 * PER_MS
    for _ in range(12):
        board.turn()
    board.race = True
    board.step = board.current - 1
    board.turn()
    assert not board.race and board.current == MASK
    board = fresh()
    board.step = MASK + 1
    board.advance()
    board.require_stop()
    print("SysTick: fractional carry, rollover, stall, deadline, control and overflow passed")
