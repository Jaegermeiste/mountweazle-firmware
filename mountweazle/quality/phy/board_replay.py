# SPDX-License-Identifier: MIT
"""Virtual V4.1 reset and USBFS_L vector. No debugger or device access."""
import struct

import unicorn as uc
from unicorn import arm_const as arm

from irq_replay import (BANKS, CNTR, GUARD, GUARD_BASE, INIT, IRQ, ISTR,
                        PMA, PMA_SPAN, SOURCES, STACK, START, THREAD,
                        USB, USBD, WORD, Bus, transfers, stack)

CRM = 0x40021000
ACC = 0x40015800
VTOR = 0xd08
RESET = 0x400
EXCEPTION = 16 + 20
HISTORY = 0x0c000000
PLL = 0xa869e40a


class Board(Bus):
    peer = 0
    startup_status = 0
    late_status = 0

    base = START
    initial = boot_top = INIT
    boot_base = STACK
    state = STACK + 65536
    guard = GUARD_BASE
    thread = THREAD
    irq = IRQ

    def __init__(self, image, symbols, listing, ufi, inject=None):
        self.inject = inject
        self.triggered = False
        super().__init__(image, symbols, listing, ufi)

    def challenge(self, name):
        if self.inject != name:
            return False
        self.triggered = True
        return True

    def load(self, addr):
        return WORD.unpack(self.cpu.mem_read(addr, 4))[0]

    def store(self, addr, value):
        self.cpu.mem_write(addr, WORD.pack(value))

    def initialize(self, ufi, listing):
        cpu = self.cpu
        self.enabled = self.pending = self.vtor = self.priority = 0
        self.reg = {CNTR: 3, 0x4c: 0, 0x50: 0, **dict.fromkeys(range(8), 0)}
        self.phase = "boot"
        self.host_resets = 0
        self.endpoint_stores = 0
        self.history = []
        self.peak = [0, 0]
        self.steps = [0, 0]
        cpu.mem_map(0x40010000, 4096)
        cpu.mem_map(ACC & ~4095, 4096)
        for addr, value in ((CRM, 0x83), (CRM + 20, 0x14), (CRM + 36, HISTORY),
                            (CRM + 84, 13), (0x40010800, 0x44444444),
                            (0x40010804, 0x88844444), (0x40010808, 0x1a),
                            (0x40010c00, 0x44484444), (0x40010c04, 0x44444444),
                            (0x40010c08, 0x2c0)):
            self.store(addr, value)
        cpu.mem_write(self.boot_base, b"\xa5" * (self.boot_top - self.boot_base))
        cpu.mem_write(self.guard, b"\xcc" * (self.irq - self.guard))
        cpu.mem_write(PMA, b"\xa5" * PMA_SPAN)
        # Restrict the aligned page to this layout. Hooks on permitted
        # Thumb accesses can perturb IT execution in Unicorn.
        cpu.mem_protect(PMA & ~4095, 4096, uc.UC_PROT_NONE)
        for begin, end in ((PMA & ~4095, PMA - 1), (PMA + PMA_SPAN, PMA | 4095)):
            cpu.hook_add(uc.UC_HOOK_MEM_READ | uc.UC_HOOK_MEM_WRITE, self.outside_packet,
                         begin=begin, end=end)
        cpu.mem_write(self.state, b"\xcc" * 32768)
        cpu.hook_add(uc.UC_HOOK_MEM_READ, self.clock, begin=CRM, end=CRM + 0x5f)
        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, self.restrict, begin=0x40010000, end=0x40021fff)
        cpu.hook_add(uc.UC_HOOK_CODE, self.stop, begin=self.symbols["board_stop"],
                     end=self.symbols["board_stop"])
        self.stage(ufi)
        self.corrupt()
        cpu.reg_write(arm.UC_ARM_REG_MSP, self.load(self.base))
        cpu.emu_start(self.load(self.base + 4), self.symbols["board_loop"], count=2_000_000)
        pc = cpu.reg_read(arm.UC_ARM_REG_PC)
        if self.inject:
            assert self.triggered and pc == self.symbols["board_stop"], (self.inject, hex(pc))
            assert self.reg[CNTR] & SOURCES == 0 and not self.output()
            assert cpu.reg_read(arm.UC_ARM_REG_PRIMASK) and not self.enabled and not self.reg[0x4c]
            return
        assert pc == self.symbols["board_loop"], hex(pc)
        capacity = self.boot_top - self.boot_base
        paint = cpu.mem_read(self.boot_base, capacity)
        self.boot_peak = capacity - next(i for i, byte in enumerate(paint) if byte != 0xa5)
        assert self.boot_peak < 0.8 * capacity
        assert self.vtor == self.base and self.priority == 0x60 and self.load(CRM + 4) == PLL
        assert self.load(CRM + 20) == 0x14 and self.load(CRM + 36) == HISTORY
        assert self.load(self.control + 16) == self.load(self.token) == 0
        assert all(self.word(pos) == addr for pos, addr in BANKS.items())
        assert self.history == [1, 0, SOURCES]
        assert self.reg[0x4c] == 128 and not self.endpoint_stores
        assert not any(self.reg[i] for i in range(8))
        self.phase = "run"
        self.check_thread()
        cpu.hook_add(uc.UC_HOOK_CODE, self.measure)
        cpu.hook_add(uc.UC_HOOK_MEM_READ, self.mailbox_read, begin=self.token, end=self.token + 3)

    def stage(self, ufi):
        self.cpu.mem_write(self.control, struct.pack("<8I", 0, 0, 0, 0, 0xffffffff, 0xffffffff,
                                                     int(ufi), 0x4d325553))

    def corrupt(self):
        # Each run alters one independent prerequisite. Match the intended
        # stop, since an unrelated startup failure must never count.
        for name, addr, value in (("marker", self.control + 28, 0), ("profile", self.control + 24, 2),
                                  ("history", CRM + 36, 0x2c000000),
                                  ("remap", CRM + 0x5c, 1), ("CAN", CRM + 28, 1 << 25),
                                  ("GPIO", 0x40010800, 0x44444447)):
            if self.challenge(name):
                self.store(addr, value)
        if self.challenge("stale pending"):
            self.pending = USB
        if self.challenge("stale bank"):
            self.reg[5] = 0x3005
        if self.inject in ("calibration", "PMA"):
            address = ACC + 16 if self.inject == "calibration" else PMA + 22 * 4
            self.cpu.hook_add(uc.UC_HOOK_MEM_READ, self.bad_word, begin=address, end=address)

    def bad_word(self, cpu, kind, addr, size, value, data):
        self.triggered = True
        self.store(addr, 0)

    def stop(self, cpu, addr, size, data):
        cpu.emu_stop()

    def check_thread(self, at_boundary=True):
        cpu = self.cpu
        assert cpu.reg_read(arm.UC_ARM_REG_PRIMASK) == 0
        assert cpu.reg_read(arm.UC_ARM_REG_CONTROL) == 2
        sp = cpu.reg_read(arm.UC_ARM_REG_SP)
        if at_boundary:
            assert sp == self.thread
        else:
            assert self.guard + len(GUARD) + 36 <= sp < self.thread
        assert cpu.reg_read(arm.UC_ARM_REG_MSP) == self.irq
        assert cpu.reg_read(arm.UC_ARM_REG_IPSR) == 0
        assert cpu.mem_read(self.guard, len(GUARD)) == cpu.mem_read(self.thread, len(GUARD)) == GUARD
        assert self.reg[CNTR] == SOURCES and self.enabled == USB
        assert self.load(CRM + 20) == 0x14 and self.load(CRM + 36) == HISTORY

    def measure(self, cpu, addr, size, data):
        if addr == self.until or self.interrupted:
            cpu.emu_stop()
            return
        self.count += 1
        used = (self.irq if self.handler else self.thread) - cpu.reg_read(arm.UC_ARM_REG_SP)
        assert used >= 0
        self.peak[self.handler] = max(self.peak[self.handler], used)

    def outside_packet(self, cpu, kind, addr, size, value, data):
        raise AssertionError(f"outside packet memory layout at {addr:#x}")

    def clock(self, cpu, kind, addr, size, value, data):
        # Model stabilization at first read and the read-only PLL switch status.
        current = self.load(addr)
        if addr == CRM + 0x30 and current & (1 << 24) and self.phase == "boot":
            if self.challenge("default PMA"):
                self.store(addr, current & ~(1 << 24))
            elif current == 0x03000000 and self.load(CRM + 28) == 1 << 23:
                cpu.mem_protect(PMA & ~4095, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        if addr == CRM:
            if current & 0x10000 and self.challenge("crystal"):
                return
            if current & 0x1000000 and self.challenge("PLL"):
                return
            self.store(addr, current | ((current & 0x1010000) << 1))
        elif addr == CRM + 4 and current == PLL - 8:
            if not self.challenge("switch"):
                self.store(addr, PLL)

    def restrict(self, cpu, kind, addr, size, value, data):
        assert size == 4
        if addr == CRM + 20:
            assert value in (0x14, 0x54)
            return
        assert self.phase == "boot" and cpu.reg_read(arm.UC_ARM_REG_PRIMASK)
        assert addr in {CRM, CRM + 4, CRM + 24, CRM + 28, CRM + 48, CRM + 84,
                        ACC + 4, ACC + 12, ACC + 16, ACC + 20}, hex(addr)

    def vector_read(self, cpu, offset, size, data):
        if offset == 0x414:
            assert size == 1
            return self.priority
        assert size == 4
        if offset == VTOR:
            return self.vtor
        if offset in (0x10, 0xdfc, 0x104, 0x108, 0x204, 0x208):
            return 0
        assert offset in (0x100, 0x200), hex(offset)
        return self.enabled if offset == 0x100 else self.pending

    def vector_write(self, cpu, offset, size, value, data):
        if offset == 0x414:
            assert size == 1 and self.phase == "boot" and value == 0x60
            if not self.challenge("priority"):
                self.priority = value
        elif offset == VTOR:
            assert self.phase == "boot" and value == self.base and size == 4
            if not self.challenge("VTOR"):
                self.vtor = value
        else:
            super().vector_write(cpu, offset, size, value, data)
            if offset == 0x100 and self.phase == "boot":
                self.fault |= self.late_status
                if self.challenge("arming reset"):
                    self.fault |= RESET
            if offset == 0x100 and self.challenge("late pending"):
                self.pending |= USB

    def read(self, cpu, offset, size, data):
        assert self.load(CRM + 28) == 1 << 23
        value = super().read(cpu, offset, size, data)
        if offset == (USBD & 4095) and self.inject == "EP0 delayed" and self.triggered and not value:
            # Make the single store visible only after returning the stale first sample.
            self.reg[0] = 0x3220
        return value

    def write(self, cpu, offset, size, value, data):
        assert self.load(CRM + 28) == 1 << 23
        index = offset - (USBD & 4095)
        if self.phase != "run":
            assert cpu.reg_read(arm.UC_ARM_REG_PRIMASK) and size == 4
            if index == CNTR:
                self.history.append(value)
                assert not self.enabled
                if value == 1 and self.challenge("power down"):
                    return
                if self.history == [1, 0]:
                    self.fault = self.startup_status
                    if self.challenge("startup overrun"):
                        self.fault = 0x4d00
                    if self.challenge("startup error"):
                        self.fault = 0x2400
                    if self.challenge("startup transfer"):
                        self.fault = 0x8400
                    if self.challenge("late reset") or self.challenge("late error"):
                        self.fault = 0x900
                    if self.challenge("stuck reset"):
                        self.fault = RESET
                if value == SOURCES:
                    assert self.reg[0x4c] == 128
                self.reg[CNTR] = value
                return
            if index == ISTR:
                assert not self.enabled and not self.reg[CNTR]
                assert self.reg[0x4c] == (0 if self.phase == "boot" else 128)
                assert self.fault and value == (0xffff ^ self.fault)
                assert not self.fault & ~(0xd00 if self.phase == "boot" else 0x1f00)
                if self.challenge("late reset"):
                    self.fault |= RESET
                if self.challenge("late error"):
                    self.fault |= 0x2000
                if not self.challenge("stuck reset"):
                    self.fault &= value
                return
            if index in (0x50, 0x4c):
                if value:
                    assert index == 0x4c and value == 128 and not self.enabled and not self.reg[CNTR]
                if value and self.challenge("address"):
                    return
                self.reg[index] = value
                return
            if index < CNTR:
                self.endpoint_stores += 1
                # Conservative model of the disconnected EP0 trace.
                if self.reg[0x4c] != 128 or not self.host_resets:
                    return
            if index == 0 and (self.challenge("EP0 dropped") or self.challenge("EP0 delayed")):
                return
        super().write(cpu, offset, size, value, data)
        if self.phase == "drain" and index == 0 and self.challenge("EP0 reset"):
            assert self.reg[0] == 0x3220
            self.reg[0] = 0
            self.fault |= RESET

    def interrupt(self, at_boundary=True):
        # Unicorn delegates exception entry and exception return to the host.
        # Model the basic frame, run the linked vector and require EXC_RETURN
        # to thread mode on PSP before restoring the interrupted registers.
        cpu = self.cpu
        self.check_thread(at_boundary)
        assert self.status() & self.reg[CNTR] and self.vtor == self.base
        self.pending |= USB
        saved = cpu.context_save()
        regs = (arm.UC_ARM_REG_R0, arm.UC_ARM_REG_R1, arm.UC_ARM_REG_R2, arm.UC_ARM_REG_R3,
                arm.UC_ARM_REG_R12, arm.UC_ARM_REG_LR, arm.UC_ARM_REG_PC, arm.UC_ARM_REG_XPSR)
        sp = cpu.reg_read(arm.UC_ARM_REG_SP)
        values = [cpu.reg_read(r) for r in regs]
        if sp & 4:
            values[-1] |= 1 << 9  # xPSR stack alignment padding
        frame = struct.pack("<8I", *values)
        frame_base = (sp & ~7) - len(frame)
        cpu.mem_write(frame_base, frame)
        cpu.reg_write(arm.UC_ARM_REG_PSP, frame_base)
        cpu.reg_write(arm.UC_ARM_REG_IPSR, EXCEPTION)
        cpu.reg_write(arm.UC_ARM_REG_LR, 0xfffffffd)
        assert cpu.reg_read(arm.UC_ARM_REG_SP) == self.irq
        preserved = [cpu.reg_read(arm.UC_ARM_REG_R4 + i) for i in range(8)]
        self.until = None
        self.handler = True
        self.count = 0
        self.returned = False
        cpu.emu_start(self.load(self.vtor + EXCEPTION * 4), 0, count=64)
        assert self.returned and cpu.reg_read(arm.UC_ARM_REG_MSP) == self.irq
        assert preserved == [cpu.reg_read(arm.UC_ARM_REG_R4 + i) for i in range(8)]
        assert cpu.reg_read(arm.UC_ARM_REG_PSP) == frame_base
        assert cpu.mem_read(frame_base, len(frame)) == frame
        cpu.context_restore(saved)
        self.handler = False
        self.steps[1] = max(self.steps[1], self.count)
        assert self.load(self.token) == SOURCES and not self.enabled and not self.reg[CNTR]

    def exception_return(self, cpu, number, data):
        assert self.handler and number == 8 and cpu.reg_read(arm.UC_ARM_REG_PC) == 0xfffffffc, (
            number, hex(cpu.reg_read(arm.UC_ARM_REG_PC)))
        self.returned = True
        cpu.emu_stop()

    def preempt_idle(self):
        # Interrupt an in-flight poll immediately after an empty token read.
        # The first turn must defer, leaving exactly one token and one CBW.
        cpu = self.cpu
        loop = self.symbols["board_loop"]
        self.interrupt_after_load = True
        self.count = 0
        self.until = self.symbols["board_result"]
        cpu.emu_start(loop | 1, 0, count=1000)
        assert self.interrupted and not self.load(self.token)
        self.interrupted = False
        self.out(5, self.wrapper(0x12))
        self.interrupt(at_boundary=False)
        self.until = loop
        cpu.emu_start(cpu.reg_read(arm.UC_ARM_REG_PC) | 1, 0, count=1000)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == loop and cpu.reg_read(arm.UC_ARM_REG_R0) == 2
        assert self.load(self.token) == SOURCES and self.status() == 0x8015
        self.turn()
        assert len(self.ack(4)) == 36
        self.turn()
        self.status_in()

    def advance(self):
        self.now += 5
        self.store(self.control, self.now)

    def turn(self, expected=None):
        self.advance()
        cpu = self.cpu
        loop = self.symbols["board_loop"]
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == loop
        if self.status() & SOURCES and self.enabled & USB:
            self.interrupt()
        self.count = 0
        self.until = self.symbols["board_result"]
        cpu.emu_start(loop | 1, 0, count=100_000)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == self.until
        result = cpu.reg_read(arm.UC_ARM_REG_R0)
        assert result == (expected if expected is not None else (2 if self.status() & SOURCES else 1))
        assert self.load(self.token) == 0
        if result == 0:
            assert not self.enabled and not self.reg[CNTR] and self.output() == 0
            self.phase = "drain"
        self.until = loop
        cpu.emu_start(self.symbols["board_result"] | 1, 0, count=100_000)
        self.steps[0] = max(self.steps[0], self.count)
        if result == 0 and (self.fault & ~0x900 or self.triggered):
            assert cpu.reg_read(arm.UC_ARM_REG_PC) == self.symbols["board_stop"]
            assert not self.enabled and not self.reg[CNTR] and cpu.reg_read(arm.UC_ARM_REG_PRIMASK)
            assert not self.reg[0x4c]
            return
        self.phase = "run"
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == loop
        self.check_thread()

    def host_reset(self, flags=0):
        # Only hardware reset effects. The Thumb foreground must acknowledge
        # RESET, reconstruct all banks and enable address zero on its own.
        assert self.reg[0x4c] & 128
        self.host_resets += 1
        self.reg.update(dict.fromkeys(range(8), 0))
        self.reg[0x4c] = 0
        self.fault |= RESET | flags
        self.turn(0)

    def reset_bus(self, flags=0):
        self.host_reset(flags)
        assert self.endpoint_stores == 8 * self.host_resets
        assert not self.fault and self.reg[0x4c] == 128
        self.enumerate()

    def control_read(self, kind, code, value, index, length):
        self.out(0, struct.pack("<BBHHH", kind, code, value, index, length))
        self.turn()
        reply = bytearray()
        while len(reply) < length:
            packet = self.ack(0)
            reply.extend(packet)
            self.turn()
            if len(packet) < 64:
                break
        self.out(0, b"")
        self.turn()
        return reply

    device = bytes.fromhex("12010002 ef020140 00000000 01000000 0001")

    def enumerate(self):
        device = self.device
        assert self.control_read(0x80, 6, 0x100, 0, 8) == device[:8]
        self.out(0, struct.pack("<BBHHH", 0, 5, 9, 0, 0))
        self.turn()
        assert self.reg[0x4c] == 128 and self.ack(0) == b""
        self.turn()
        assert self.reg[0x4c] == 137
        assert self.control_read(0x80, 6, 0x100, 0, 18) == device
        header = self.control_read(0x80, 6, 0x200, 0, 9)
        assert header[:5] == bytes([9, 2, 121, 0, 4])
        config = self.control_read(0x80, 6, 0x200, 0, 255)
        assert len(config) == 121 and config[:9] == header
        for pos, interface, subclass, tx, rx in ((75, 2, 4 if self.ufi else 6, 0x84, 5),
                                                 (98, 3, 6, 0x86, 7)):
            assert config[pos:pos+9] == bytes([9, 4, interface, 0, 2, 8, subclass, 0x50, 0])
            assert config[pos+11] == tx and config[pos+18] == rx
        self.setup(0, 9, 0, value=1)
        assert len(self.ack(1)) == 10
        self.turn()
        assert self.reg[5] == 0x3005
        assert self.control_read(0xa1, 0xfe, 0, 2, 1) == b"\x01"
        assert self.control_read(0xa1, 0xfe, 0, 3, 1) == b"\x00"


def run(image, symbols, listing, model=Board):
    assert WORD.unpack_from(image)[0] == model.initial
    for slot in range(1, 128):
        name = {1: "board_reset", EXCEPTION: "board_usb"}.get(slot, "board_stop")
        assert WORD.unpack_from(image, slot * 4)[0] == symbols[name] | 1
    for ufi in (False, True):
        board = model(image, symbols, listing, ufi)
        board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
        board.reset_bus()
        # Allow both simulated Minimal POSTs to settle before media work.
        for _ in range(500):
            board.turn()
        board.preempt_idle()
        transfers(board, b"journal pending\r\n")
        board.lease()
        board.reset_bus()
        board.unchanged()
        board.fault = 0x4000
        board.turn(0)
        assert board.reg[0x4c] == 0
        budget = stack.interrupt_budget(board.peak[0], [board.peak[1]] * 2)
        assert "error" not in (budget["thread_level"], budget["irq_level"]), budget
        assert board.steps[0] < 100_000 and board.steps[1] <= 64 and board.peak[1] <= 64
        print("Vector", "UFI" if ufi else "SCSI", "boot bytes", board.boot_peak,
              "peak bytes", board.peak, "max instructions", board.steps, flush=True)

    class Startup(model):
        startup_status = 0xd00
        late_status = 0x900

    for case in ("EP0 dropped", "EP0 reset"):
        stopped = Startup(image, symbols, listing, False)
        stopped.cpu.hook_add(uc.UC_HOOK_INTR, stopped.exception_return)
        stopped.inject = case
        stopped.host_reset()
        assert stopped.triggered and stopped.endpoint_stores == 1
        assert not any(stopped.reg[i] for i in range(8))
        assert stopped.fault == (RESET if case == "EP0 reset" else 0)
        assert all(stopped.word(pos) == addr for pos, addr in BANKS.items())
    board = Startup(image, symbols, listing, False)
    assert board.fault == 0x900
    for _ in range(8):
        board.turn(1)
        assert not board.endpoint_stores and not board.host_resets and not board.output()
    board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
    # The peripheral can indicate RESET with no host connected. Exercise
    # idle masking before any SETUP, then a distinct host-driven reset.
    board.host_reset()
    assert not board.fault and board.reg[0x4c] == 128
    board.fault = 0x900
    states = set()

    def sample(cpu, addr, size, data):
        states.add((board.enabled, board.reg[CNTR]))

    hook = board.cpu.hook_add(uc.UC_HOOK_CODE, sample)
    for _ in range(16):
        board.turn(1)
        assert not board.output() and not board.load(board.token)
    board.cpu.hook_del(hook)
    assert states == {(USB, SOURCES), (0, SOURCES), (0, 0)}, states
    assert board.endpoint_stores == 8
    print("Disconnected RESET: idle gating and IRQ20 restoration passed")
    board.reset_bus(0x1200)
    for flags in (0x100, 0x400, 0x800):
        Startup.startup_status = flags
        Startup.late_status = 0
        assert not Startup(image, symbols, listing, False).fault
    print("Vector EP0: dropped write and reset during readback both blocked")
    cases = ("startup overrun", "startup error", "startup transfer", "late reset",
             "late error", "stuck reset", "arming reset", "marker", "profile", "history", "remap",
             "CAN", "GPIO", "stale pending",
             "stale bank", "calibration", "PMA", "default PMA", "crystal", "PLL", "switch",
             "VTOR", "priority", "late pending", "power down", "address")
    for case in cases:
        model(image, symbols, listing, False, case)
    print(f"Vector reset: {len(cases)} startup faults blocked before enumeration")
