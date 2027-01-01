# SPDX-License-Identifier: MIT
"""Offline M2 relocation exercise. No SWD adapter or hardware authorization."""
import struct

import unicorn as uc
from unicorn import arm_const as arm

import board_replay
from maintenance_transfer import READ_WORDS, WRITE_WORDS, windows
import sram_window as window
from irq_replay import GUARD, stack

END = 0x20038000
STATE_BYTES = 32 * 1024


def validate(image, symbols):
    if len(image) % 4 or not window.VECTORS.size < len(image) <= window.WINDOW:
        raise ValueError("invalid SRAM size")
    window.check_vectors(image, symbols["_code_start"], symbols["_code_end"])
    for slot, address in enumerate(window.VECTORS.unpack_from(image)[1:], 1):
        target = {1: "board_reset", board_replay.EXCEPTION: "board_usb"}.get(slot, "board_stop")
        if address != symbols[target] | 1:
            raise ValueError("unexpected handler")
    for symbol, expected in Ram.layout().items():
        if symbols[symbol] != expected:
            raise ValueError(f"wrong SRAM binding for {symbol}")
    if not 0 < symbols["fixture_bytes"] <= STATE_BYTES:
        raise ValueError("fixture too large")


def packets(base, length, words):
    """Share the SWD packet limits and readdressing rule, without a probe."""
    for address, offset, size in windows(base, length):
        for step in range(0, size, words * 4):
            count = min(size - step, words * 4)
            assert count % 4 == 0 and (address + step) % 1024 + count <= 1024
            yield address + step, offset + step, count


def verify_copy(image, control, before, after):
    expected = bytearray(before)
    for addr, data in ((window.BASE, image), (window.MAILBOX, control), (Ram.state + STATE_BYTES, GUARD)):
        pos = addr - window.BASE
        expected[pos:pos + len(data)] = data
    if len(before) != END - window.BASE or expected != after:
        raise ValueError("SRAM readback mismatch")


class Ram(board_replay.Board):
    base = window.BASE
    control = window.MAILBOX
    token = control + 20
    initial = window.STACK
    state = 0x20028000
    boot_base = state + STATE_BYTES + len(GUARD)
    boot_top = boot_base + 16 * 1024
    guard = 0x20035000
    thread = guard + len(GUARD) + stack.THREAD_BYTES
    irq = thread + len(GUARD) + stack.IRQ_BYTES

    @classmethod
    def layout(cls):
        return {"_vectors": cls.base, "_entry_stack": cls.initial, "_control": cls.control,
                "_fixture": cls.state, "_boot_bottom": cls.boot_base, "_boot_top": cls.boot_top,
                "_scheduled_arena_peak": cls.control + 16, "_scheduled_irq_token": cls.token,
                "_thread_guard": cls.guard, "_thread_stacktop": cls.thread, "_irq_guard": cls.thread,
                "_thread_stackbottom": cls.guard + len(GUARD), "_irq_stackbottom": cls.thread + len(GUARD),
                "_irq_stacktop": cls.irq}

    def map_memory(self, image):
        # Flash and lower SRAM are absent. Stage before granting execute permission.
        self.image = image
        cpu = self.cpu
        cpu.mem_map(self.base, END - self.base, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        cpu.mem_write(self.base, b"\x5a" * (END - self.base))

    def stage(self, ufi):
        cpu = self.cpu
        control = struct.pack("<8I", 0, 0, 0, 0, 0xffffffff, 0xffffffff, int(ufi), 0x4d325553)
        before = cpu.mem_read(self.base, END - self.base)
        for base, data in ((self.base, self.image), (self.control, control), (self.boot_base - len(GUARD), GUARD)):
            for addr, pos, count in packets(base, len(data), WRITE_WORDS):
                cpu.mem_write(addr, data[pos:pos + count])
        after = b"".join(cpu.mem_read(addr, count)
                         for addr, _, count in packets(self.base, END - self.base, READ_WORDS))
        verify_copy(self.image, control, before, after)
        cpu.mem_protect(self.base, window.WINDOW, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
        cpu.hook_add(uc.UC_HOOK_CODE, self.outside_text, begin=self.base, end=self.symbols["_code_start"] - 1)
        cpu.hook_add(uc.UC_HOOK_CODE, self.outside_text, begin=self.symbols["_code_end"], end=self.control - 1)
        window.launch_pc(self.load(self.base + 4), self.symbols["board_reset"])
        # Watch forbidden spans only. In particular, a no-op hook on valid
        # fixture writes changed Thumb IT execution during Unicorn startup.
        self.block(self.control, self.control + 4)
        self.block(self.control + 12, self.control + 16)
        self.block(self.control + 24, self.state)
        self.block(self.state + self.symbols["fixture_bytes"], self.boot_base)
        self.block(self.boot_top, self.guard)
        self.block(self.irq, END)

    def outside_text(self, cpu, addr, size, data):
        raise AssertionError(f"execution outside linked instructions at {addr:#x}")

    def block(self, begin, end):
        assert self.control <= begin < end <= END
        self.cpu.hook_add(uc.UC_HOOK_MEM_WRITE, self.denied, begin=begin, end=end - 1)

    def denied(self, cpu, access, addr, size, value, data):
        raise AssertionError(f"forbidden SRAM write at {addr:#x} during {self.phase}")

    def initialize(self, ufi, listing):
        super().initialize(ufi, listing)
        self.check_storage()
        if self.inject:
            return
        # The boot stack is retired and both run-time guards are now painted.
        self.block(self.boot_base, self.boot_top)
        self.block(self.guard, self.guard + len(GUARD))
        self.block(self.thread, self.thread + len(GUARD))
        self.block(self.control + 8, self.control + 12)

    def check_storage(self):
        end = self.state + self.symbols["fixture_bytes"]
        assert self.cpu.mem_read(end, self.boot_base - end) == bytes([0xcc]) * (
            STATE_BYTES - self.symbols["fixture_bytes"]) + GUARD
        assert self.cpu.mem_read(self.base, len(self.image)) == self.image

    def turn(self, expected=None):
        super().turn(expected)
        if self.fault or expected == 0:
            self.check_storage()
            for addr in (self.guard, self.thread):
                assert self.cpu.mem_read(addr, len(GUARD)) == GUARD


def reject_corruption(image, symbols):
    """Mutate one condition at a time and require the intended refusal."""
    checks = 0

    def refuse(message, fn, *args):
        nonlocal checks
        try:
            fn(*args)
        except ValueError as error:
            assert message in str(error), str(error)
            checks += 1
            return
        raise AssertionError(f"accepted {message}")

    refuse("unapproved image", window.payload, image)
    refuse("invalid SRAM size", validate, image[:-1], symbols)
    refuse("invalid SRAM size", validate, bytes(window.WINDOW + 4), symbols)
    refuse("bad executable extent", validate, image, dict(symbols, _code_end=window.MAILBOX + 4))
    refuse("fixture too large", validate, image, dict(symbols, fixture_bytes=STATE_BYTES + 1))
    for key, address in Ram.layout().items():
        refuse("wrong SRAM binding", validate, image, {**symbols, key: address + 4})
    for slot, word, message in ((0, Ram.initial - 4, "bad vector"),
                                (1, symbols["board_reset"], "bad vector"),
                                (board_replay.EXCEPTION, symbols["board_stop"] | 1, "unexpected handler"),
                                (127, Ram.control | 1, "bad vector")):
        damaged = bytearray(image)
        struct.pack_into("<I", damaged, slot * 4, word)
        refuse(message, validate, damaged, symbols)
    control = bytes(32)
    before = bytes(END - Ram.base)
    after = bytearray(before)
    after[:len(image)] = image
    guard = Ram.boot_base - Ram.base - len(GUARD)
    after[guard:guard + len(GUARD)] = GUARD
    verify_copy(image, control, before, after)
    for offset in (len(image) - 1, Ram.control - Ram.base + 24, guard, Ram.state - Ram.base, -1):
        damaged = after.copy()
        damaged[offset] ^= 1
        refuse("readback mismatch", verify_copy, image, control, before, damaged)
    return checks


def reject_writes(image, symbols, listing):
    # Only this sacrificial CPU gets a separate Thumb STR r0,[r1] test
    # instruction. Host mem_write bypasses guest permission checks.
    board = Ram(image, symbols, listing, False)
    cpu = board.cpu
    board.until = None
    board.count = 0
    test = 0x10000000
    cpu.mem_map(test, 4096, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
    cpu.mem_write(test, b"\x08\x60")
    forbidden = (board.control, board.control + 8, board.control + 12, board.control + 24,
                 board.initial - 4, board.state + symbols["fixture_bytes"],
                 board.boot_base - 4, board.boot_base, board.boot_top,
                 board.guard, board.thread, board.irq, END - 4)
    for addr in forbidden:
        cpu.reg_write(arm.UC_ARM_REG_R1, addr)
        try:
            cpu.emu_start(test | 1, test + 2, count=1)
        except AssertionError as error:
            assert str(error) == f"forbidden SRAM write at {addr:#x} during run"
        else:
            raise AssertionError(f"unguarded address {addr:#x}")
    protected = ((board.base - 4, uc.UC_ERR_WRITE_UNMAPPED), (board.base, uc.UC_ERR_WRITE_PROT),
                 (board.control - 4, uc.UC_ERR_WRITE_PROT), (END, uc.UC_ERR_WRITE_UNMAPPED))
    for addr, reason in protected:
        cpu.reg_write(arm.UC_ARM_REG_R1, addr)
        try:
            cpu.emu_start(test | 1, test + 2, count=1)
        except uc.UcError as error:
            assert error.errno == reason
        else:
            raise AssertionError(f"unexpected writable mapping at {addr:#x}")
    return len(forbidden) + len(protected)


def run(image, symbols, listing):
    validate(image, symbols)
    print(f"SRAM: {len(image)} image bytes, {window.WINDOW - len(image)} free, "
          f'{symbols["fixture_bytes"]} state bytes', flush=True)
    invalid = reject_corruption(image, symbols)
    writes = reject_writes(image, symbols, listing)
    print(f"SRAM: {invalid} invalid inputs and {writes} forbidden stores rejected", flush=True)
    board_replay.run(image, symbols, listing, Ram)
