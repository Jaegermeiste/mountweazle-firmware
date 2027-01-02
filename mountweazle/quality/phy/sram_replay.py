# SPDX-License-Identifier: MIT
"""Offline M2 relocation exercise. No SWD adapter or hardware authorization."""
import struct
from hashlib import sha256

import unicorn as uc
from unicorn import arm_const as arm

import board_replay
import time_replay
from test_maintenance_transfer import UID as TEST_UID
from maintenance_transfer import UID, READ_WORDS, WRITE_WORDS, windows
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


class Ram(time_replay.Counter, board_replay.Board):
    protected = False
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
        return {"_ep0_trace": cls.control + 44, "_timer": cls.control + 32, "_vectors": cls.base, "_entry_stack": cls.initial, "_control": cls.control,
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
        control = struct.pack("<8I", 0, 0, 0, int(self.protected), 0xffffffff, 0xffffffff,
                              int(ufi), 0x4d325553)
        before = cpu.mem_read(self.base, END - self.base)
        self.place(control)
        after = b"".join(cpu.mem_read(addr, count)
                         for addr, _, count in packets(self.base, END - self.base, READ_WORDS))
        verify_copy(self.image, control, before, after)
        cpu.mem_protect(self.base, window.WINDOW, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
        cpu.hook_add(uc.UC_HOOK_CODE, self.outside_text, begin=self.base, end=self.symbols["_code_start"] - 1)
        cpu.hook_add(uc.UC_HOOK_CODE, self.outside_text, begin=self.symbols["_code_end"], end=self.control - 1)
        window.launch_pc(self.load(self.base + 4), self.symbols["board_reset"])
        # Watch forbidden spans only. In particular, a no-op hook on valid
        # fixture writes changed Thumb IT execution during Unicorn startup.
        self.block(self.control + 12, self.control + 16)
        self.block(self.control + 24, self.control + 32)
        if "mw_private_bind" in self.symbols:
            assert self.symbols["_bot_trace"] == self.control + 80
            self.block(self.control + 76, self.control + 80)
            self.block(self.control + 208, self.state)
        else:
            self.block(self.control + 76, self.state)
        self.block(self.state + self.symbols["fixture_bytes"], self.boot_base)
        self.block(self.boot_top, self.guard)
        self.block(self.irq, END)

    def outside_text(self, cpu, addr, size, data):
        raise AssertionError(f"execution outside linked instructions at {addr:#x}")

    def place(self, control):
        for base, data in ((self.base, self.image), (self.control, control), (self.boot_base - len(GUARD), GUARD)):
            for addr, pos, count in packets(base, len(data), WRITE_WORDS):
                self.cpu.mem_write(addr, data[pos:pos + count])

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
        assert not self.load(self.control + 44)
        # The boot stack is retired and both run-time guards are now painted.
        self.block(self.boot_base, self.boot_top)
        self.block(self.guard, self.guard + len(GUARD))
        self.block(self.thread, self.thread + len(GUARD))
        self.block(self.control + 8, self.control + 12)

    def host_reset(self, flags=0):
        super().host_reset(flags)
        if self.host_resets == 1:
            self.block(self.control + 44, self.control + 76)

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


class PrivateRam(Ram):
    """Opt-in private descriptor contract with synthetic factory words."""
    device = bytes.fromhex("12010002 ef020140 09120100 01000001 0201")

    def map_memory(self, image):
        super().map_memory(image)
        self.cpu.mem_map(UID & ~4095, 4096, uc.UC_PROT_READ)
        uid = TEST_UID
        if self.challenge("blank UID"):
            uid = bytes(12)
        if self.challenge("erased UID"):
            uid = bytes([255]) * 12
        self.cpu.mem_write(UID, uid)
        self.uid_reads = []
        self.cpu.hook_add(uc.UC_HOOK_MEM_READ, self.uid_read, begin=UID & ~4095, end=0x1fffffff)

    def uid_read(self, cpu, kind, addr, size, value, data):
        assert self.phase == "boot" and size == 4 and UID <= addr < UID + 12
        self.uid_reads.append(addr)

    def enumerate(self):
        super().enumerate()
        assert sorted(self.uid_reads) == [UID, UID + 4, UID + 8]
        assert self.control_read(0x80, 6, 0x300, 0, 255) == bytes.fromhex("04030904")
        serial = sha256(b"MountWeazle/native-usb-serial/v1\0" + TEST_UID).hexdigest()[:24].upper()
        for index, text in ((1, "MountWeazle PRIVATE SRAM TEST"), (2, serial)):
            expected = bytes([2 + 2 * len(text), 3]) + text.encode("utf-16le")
            for size in (2, 7, 255):
                assert self.control_read(0x80, 6, 0x300 + index, 0x409, size) == expected[:size]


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


def reject_writes(model, image, symbols, listing):
    # Only this sacrificial CPU gets a separate Thumb STR r0,[r1] test
    # instruction. Host mem_write bypasses guest permission checks.
    board = model(image, symbols, listing, False)
    board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
    board.host_reset()
    cpu = board.cpu
    board.until = None
    board.count = 0
    test = 0x10000000
    cpu.mem_map(test, 4096, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
    cpu.mem_write(test, b"\x08\x60")
    forbidden = (board.control + 72, board.control + 76, board.control + 44, board.control + 8, board.control + 12, board.control + 24,
                 board.initial - 4, board.state + symbols["fixture_bytes"],
                 board.boot_base - 4, board.boot_base, board.boot_top,
                 board.guard, board.thread, board.irq, END - 4)
    forbidden += (board.control + 208,)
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


def check_shared_reads(board):
    """Interrupt both bulk reads with CDC held, then check fresh traffic on both LUNs."""
    board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
    for attempt, lun in enumerate((1, 0, 1)):
        board.reset_bus()
        for _ in range(500):
            board.turn()
        # No pending IN packet from the previous configuration may survive.
        assert all(board.reg[ep] & 0x30 != 0x30 for ep in (3, 4, 6))
        tag = 100 + 2 * attempt
        request = bytearray(board.wrapper(0x28, tag=tag + 1, diagnostic=True))
        struct.pack_into(">I", request, 17, 2048 + 3)
        board.out(7, bytes(request))
        board.out(5, board.wrapper(0x28, lun=lun, tag=tag))
        board.out(2, b"STATUS\n")
        board.turn()
        for endpoint in (3, 4, 6):
            board.wait(endpoint)
        if attempt == 0:
            continue
        boot = bytearray()
        status = bytearray()
        for _ in range(8):
            for endpoint, block in ((4, boot), (6, status)):
                board.wait(endpoint)
                block.extend(board.ack(endpoint))
                board.turn()
        board.status_in(4, tag)
        board.status_in(6, tag + 1)
        assert board.ack(3) == b"journal pending\r\n"
        board.turn()
        assert len(boot) == 512 and boot[510:] == bytes.fromhex("55aa")
        assert struct.unpack_from("<H", boot, 19)[0] == (2880, 1440)[lun]
        # Validate the FAT12 root entry before interpreting the sector.
        root = bytearray()
        request = bytearray(board.wrapper(0x28, tag=200 + attempt, diagnostic=True))
        struct.pack_into(">I", request, 17, 2048 + 2)
        board.out(7, bytes(request))
        board.turn()
        for _ in range(8):
            board.wait(6)
            root.extend(board.ack(6))
            board.turn()
        board.status_in(6, 200 + attempt)
        assert len(root) == 512 and root[:12] == b"STATUS  TXT\x01"
        assert struct.unpack_from("<HI", root, 26) == (2, 3)
        assert status == b"irq" + bytes(509)
        board.check_storage()


def check_protected_disks(board):
    """Walk Windows-style write refusal, halt clear and padded sense on both LUNs."""
    board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
    board.reset_bus()
    for _ in range(500):
        board.turn()
    for lun, blocks in enumerate((2880, 1440)):
        board.out(5, board.wrapper(0x28, lun=lun))
        board.turn()
        boot = bytearray()
        for _ in range(8):
            board.wait(4)
            boot.extend(board.ack(4))
            board.turn()
        board.status_in()
        assert len(boot) == 512 and boot[510:] == bytes.fromhex("55aa")
        assert struct.unpack_from("<H", boot, 19)[0] == blocks

        board.out(5, board.wrapper(0x2a, lun=lun))
        for _ in range(30):
            board.turn()
            assert board.output() >> 8 != 2
            if board.reg[5] & 0x3000 == 0x1000:
                break
        assert board.reg[5] & 0x3000 == 0x1000
        board.setup(2, 1, 5)
        board.wait(4)
        assert board.ack(4) == struct.pack("<4sIIB", b"USBS", 77, 512, 1)
        board.turn()

        # Six meaningful bytes in the 12-byte envelope seen on Windows.
        sense = struct.pack("<4sIIBBB16s", b"USBC", 78, 18, 128, lun, 12, bytes([3, 0, 0, 0, 18]))
        board.out(5, sense)
        board.turn()
        board.wait(4)
        assert board.ack(4) == bytes.fromhex("700007000000000a00000000270000000000")
        board.turn()
        board.status_in(tag=78)

    board.check_storage()
    print("Protected SCSI: both boot records, halted writes and padded REQUEST SENSE passed", flush=True)


def diagnostic_short_wrapper(board):
    board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
    board.reset_bus()
    command = board.wrapper(0x12, diagnostic=True)[:-1]
    board.out(7, command)
    board.turn()
    # A missing byte must not be reconstructed from the previous PMA tail.
    assert (board.reg[6], board.reg[7]) == (0x16, 0x5007)
    slot = command + bytes([0, 30])
    expected = struct.pack("<II", 1, 3) + slot * 2
    assert board.cpu.mem_read(board.control + 80, 72) == expected
    board.reset_storage(diagnostic=True)
    padded = bytearray(board.wrapper(0x12, diagnostic=True))
    padded[14] = 12
    board.out(7, bytes(padded))
    board.turn()
    assert board.ack(6)[16:30] == b"DIAGNOSTIC RAM"
    board.turn()
    board.status_in(6)
    assert board.cpu.mem_read(board.control + 80, 72) == expected
    board.check_storage()


def diagnostic_recovery(board):
    board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
    start = board.control + 80
    assert board.cpu.mem_read(start, 128) == bytes(128)
    board.reset_bus()
    inquiry = board.wrapper(0x12, diagnostic=True)
    board.out(7, inquiry)
    board.turn()
    assert board.ack(6)[16:30] == b"DIAGNOSTIC RAM"
    board.turn()
    board.status_in(6)
    bad = board.wrapper(0x12, lun=1, tag=99, diagnostic=True)
    board.out(7, bad)
    board.turn()
    assert board.reg[6] & 0x30 == 0x10 and board.reg[7] & 0x3000 == 0x1000
    expected = struct.pack("<II", 2, 3) + inquiry + bytes([31]) + bad + bytes([31])
    assert board.cpu.mem_read(start, 72) == expected
    for address in (0x86, 7):
        assert board.control_read(0x82, 0, 0, address, 2) == bytes([1, 0])
    board.reset_storage(diagnostic=True)
    requests = [(0x21, 0xff, 3), (2, 1, 0x86), (2, 1, 7)]
    assert board.cpu.mem_read(start + 104, 24) == b"".join(
        struct.pack("<BBHHH", kind, code, 0, index, 0) for kind, code, index in requests)
    board.out(7, inquiry)
    board.turn()
    assert board.ack(6)[16:30] == b"DIAGNOSTIC RAM"
    board.turn()
    board.status_in(6)
    assert board.cpu.mem_read(start, 72) == expected
    assert board.reg[5] == 0x3005

    # The final two bytes of a full EP6 packet cross the 512-byte
    # boundary. An INQUIRY response alone never reaches those slots.
    board.out(7, board.wrapper(0x28, diagnostic=True))
    board.turn()
    block = bytearray()
    for _ in range(8):
        board.wait(6)
        block.extend(board.ack(6))
        board.turn()
    board.status_in(6)
    assert len(block) == 512 and block[-2:] == b"\x55\xaa"
    board.check_storage()
    print("Diagnostic BOT: isolated dual halt, reset, both clears and recovery passed")


def run(image, symbols, listing, *, private=False):
    validate(image, symbols)
    print(f"SRAM: {len(image)} image bytes, {window.WINDOW - len(image)} free, "
          f'{symbols["fixture_bytes"]} state bytes', flush=True)
    model = PrivateRam if private else Ram
    assert ("mw_private_bind" in symbols) == private
    if private:
        diagnostic_short_wrapper(model(image, symbols, listing, False))
        diagnostic_recovery(model(image, symbols, listing, False))
        print("Private emulator SHA-256", sha256(image).hexdigest(), flush=True)
        for fault in ("blank UID", "erased UID"):
            model(image, symbols, listing, False, fault)
        # An unsupported language, an unknown string or zero length
        # must stall EP0. The next bus reset starts a clean enumeration.
        board = model(image, symbols, listing, False)
        board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
        for index, language, length in ((1, 0, 64), (3, 0x409, 64), (2, 0x409, 0)):
            board.reset_bus()
            board.out(0, struct.pack("<BBHHH", 0x80, 6, 0x300 + index, language, length))
            board.turn()
            assert board.reg[0] & 0x3030 == 0x1010
        board.reset_bus()
        print("Private strings: descriptor, truncation, frozen serial, invalid UID and request stalls passed")
    class Protected(model):
        protected = True

    for case, first, after, later in ((None, 0x3220, 0, 0x3220), ("EP0 dropped", 0, 0, 0),
                                      ("EP0 reset", 0, 0x400, 0), ("EP0 delayed", 0, 0, 0x3220)):
        board = Protected(image, symbols, listing, False)
        board.cpu.hook_add(uc.UC_HOOK_INTR, board.exception_return)
        board.inject = case
        board.host_reset()
        assert board.endpoint_stores == (1 if case else 8)
        expected = struct.pack("<8I", 0x45503031, 0, 0x3220, first, after, later, later, after)
        assert board.cpu.mem_read(board.control + 44, 32) == expected, case
        if case is None:
            board.reset_bus()
            assert board.cpu.mem_read(board.control + 44, 32) == expected
    print("EP0 trace: immediate, dropped, reset, delayed and retained across bus reset")
    check_shared_reads(Protected(image, symbols, listing, False))
    print("Protected SCSI: fresh dual storage and CDC replies after interrupted reads", flush=True)
    check_protected_disks(Protected(image, symbols, listing, False))
    time_replay.qualify(model, image, symbols, listing)
    invalid = reject_corruption(image, symbols)
    writes = reject_writes(model, image, symbols, listing)
    print(f"SRAM: {invalid} invalid inputs and {writes} forbidden stores rejected", flush=True)
    board_replay.run(image, symbols, listing, model)
    import controller_recovery
    controller_recovery.run(model, image, symbols, listing)
