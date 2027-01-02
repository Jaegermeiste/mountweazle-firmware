# SPDX-License-Identifier: MIT
"""Register-level IRQ20 integration on a private Unicorn instance."""
import struct
import subprocess
import sys
from pathlib import Path

import unicorn as uc
from unicorn import arm_const as arm

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "probes" / "journal-sram"))
import emulate_crc
import stack_profile as stack

if not __debug__:
    raise RuntimeError("IRQ replay requires assertions")

START = 0x08004000
RETURN = START + 128 * 1024 - 4
STACK = 0x20000000
INIT = STACK + 32768
GUARD_BASE = STACK + 0xc000
THREAD = GUARD_BASE + stack.GUARD_BYTES + stack.THREAD_BYTES
IRQ = THREAD + stack.GUARD_BYTES + stack.IRQ_BYTES
CLOCK = STACK + 0xa000
MAILBOX = CLOCK + 20
PMA = 0x40007800
PMA_SPAN = 592 * 2  # one 16-bit PMA word per 32-bit CPU slot
USBD = 0x40005c00
CNTR, ISTR = 0x40, 0x44
SOURCES = 0xc400
USB = 1 << 20
PEER = 1 << 19
WORD = struct.Struct("<I")
GUARD = WORD.pack(0xa55ac33c) * (stack.GUARD_BYTES // 4)
BANKS = {0: 64, 2: 128, 4: 192, 10: 208, 12: 272, 16: 336, 22: 400, 24: 464, 30: 528}


class Bus:
    peer = PEER
    control = CLOCK
    token = MAILBOX

    def __init__(self, image, symbols, listing, ufi):
        self.symbols = symbols
        self.ufi = ufi
        self.now = 0
        self.handler = False
        self.enabled = USB | PEER
        self.pending = PEER
        self.at_clear = None
        self.reset_on_arm = False
        self.interrupt_after_load = False
        self.interrupted = False
        self.fault = 0
        self.reg = {CNTR: SOURCES}
        self.reg.update(enumerate([0x3220, 0x621, 0x2002, 0x23, 0x24, 0x2005, 0x26, 0x2007]))
        cpu = self.cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_MCLASS | uc.UC_MODE_THUMB)
        cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
        self.map_memory(image)
        cpu.mem_map(PMA & ~4095, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        cpu.mem_map(emulate_crc.AHB & ~4095, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        emulate_crc.install(cpu)
        cpu.mmio_map(USBD & ~4095, 4096, self.read, None, self.write, None)
        cpu.mmio_map(0xe000e000, 4096, self.vector_read, None, self.vector_write, None)
        self.initialize(ufi, listing)

    def map_memory(self, image):
        cpu = self.cpu
        symbols = self.symbols
        cpu.mem_map(START, 128 * 1024, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
        cpu.mem_write(START, image)
        cpu.mem_map(STACK, 36864, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        cpu.mem_map(CLOCK, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        cpu.mem_map(STACK + 65536, 32768, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        cpu.mem_map(GUARD_BASE, 8192, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        assert symbols["_thread_stacktop"] == THREAD and symbols["_irq_stacktop"] == IRQ
        assert symbols["_thread_guard"] == GUARD_BASE and symbols["_irq_guard"] == THREAD

    def initialize(self, ufi, listing):
        cpu = self.cpu
        cpu.mem_write(GUARD_BASE, GUARD)
        cpu.mem_write(THREAD, GUARD)
        for index, address in BANKS.items():
            self.word(index, address)
            if index % 4 == 2:
                self.word(index + 1, 0x8400)
        self.fixture = self.call("matrix_entry", int(ufi))
        self.profile = stack.Profile(THREAD, listing)
        self.peak = [0, 0]
        self.steps = [0, 0]
        assert self.symbols["_scheduled_irq_token"] == MAILBOX
        cpu.hook_add(uc.UC_HOOK_MEM_READ, self.mailbox_read, begin=MAILBOX, end=MAILBOX + 3)
        cpu.hook_add(uc.UC_HOOK_CODE, self.observe)
        self.args = self.fixture, WORD.unpack(cpu.mem_read(CLOCK + 8, 4))[0], PMA, USBD

    def mailbox_read(self, cpu, access, address, size, value, _):
        assert address == self.token and size == 4 and not self.handler
        if self.interrupt_after_load:
            self.interrupt_after_load = False
            self.interrupted = True

    def observe(self, cpu, _address, _size, _):
        if self.interrupted:
            cpu.emu_stop()
            return
        top = IRQ if self.handler else THREAD
        used = top - cpu.reg_read(arm.UC_ARM_REG_SP)
        assert used >= 0
        self.peak[self.handler] = max(self.peak[self.handler], used)
        if not self.handler:
            self.profile.sample(top - used, _address)
        self.count += 1

    def call(self, name, *args):
        cpu = self.cpu
        self.handler = name == "mw_split_irq"
        self.count = 0
        top = INIT if name == "matrix_entry" else (IRQ if self.handler else THREAD)
        for index, value in enumerate(args[:4]):
            cpu.reg_write(arm.UC_ARM_REG_R0 + index, value)
        assert len(args) <= 4
        cpu.reg_write(arm.UC_ARM_REG_SP, top)
        cpu.reg_write(arm.UC_ARM_REG_LR, RETURN | 1)
        mask = cpu.reg_read(arm.UC_ARM_REG_PRIMASK)
        if name != "matrix_entry" and not self.handler:
            self.profile.begin()
        cpu.emu_start(self.symbols[name] | 1, RETURN, count=3_000_000)
        if self.interrupted:
            # Run the actual top half between the empty load and park.
            # Keep memory and peripheral changes, restore thread registers.
            self.interrupted = False
            assert name == "mw_split_poll" and mask == cpu.reg_read(arm.UC_ARM_REG_PRIMASK) == 0
            context, count = cpu.context_save(), self.count
            self.pending |= USB
            assert self.call("mw_split_irq", USBD) == SOURCES
            cpu.context_restore(context)
            self.count = count
            cpu.emu_start(cpu.reg_read(arm.UC_ARM_REG_PC) | 1, RETURN, count=100_000)
        assert cpu.reg_read(arm.UC_ARM_REG_PC) == RETURN and cpu.reg_read(arm.UC_ARM_REG_SP) == top
        assert cpu.reg_read(arm.UC_ARM_REG_PRIMASK) == mask
        assert all(cpu.mem_read(base, 64) == GUARD for base in (GUARD_BASE, THREAD))
        if self.count and not self.handler:
            self.profile.finish(name)
        if self.count:
            self.steps[self.handler] = max(self.steps[self.handler], self.count)
        self.handler = False
        return cpu.reg_read(arm.UC_ARM_REG_R0)

    def vector_read(self, cpu, offset, size, _):
        assert offset == 0x200 and size == 4 and not self.handler
        return self.pending

    def vector_write(self, cpu, offset, size, value, _):
        assert size == 4 and value == USB
        assert self.handler or cpu.reg_read(arm.UC_ARM_REG_PRIMASK) == 1
        if offset == 0x180:
            assert self.enabled == USB | self.peer
            self.enabled &= ~USB
        elif offset == 0x100:
            assert self.enabled == self.peer and self.reg[CNTR] == SOURCES
            self.enabled |= USB
        elif offset == 0x280:
            assert self.enabled == self.peer and not self.status()
            if self.at_clear:
                self.at_clear()
                self.at_clear = None
            self.pending &= ~USB
        else:
            assert offset == 0x200 and self.status()
            self.pending |= USB

    def status(self):
        for index in range(8):
            if self.reg[index] & 0x8080:
                return self.fault | 0x8000 | index | (16 if self.reg[index] & 0x8000 else 0)
        return self.fault

    def read(self, cpu, offset, size, _):
        offset -= USBD & 4095
        assert size == 4 and (not self.handler or offset in (CNTR, ISTR))
        if offset == ISTR:
            return self.status()
        return self.reg[offset if offset >= CNTR else offset // 4]

    def write(self, cpu, offset, size, value, _):
        offset -= USBD & 4095
        assert size == 4
        if offset == CNTR:
            assert value in (0, SOURCES) and self.enabled == self.peer
            self.reg[CNTR] = value
            return
        assert not self.handler and self.reg[CNTR] == 0
        if offset == 0x4c:
            self.reg[offset] = value
            return
        index = offset // 4
        assert value & 15 == index and not self.fault
        old = self.reg[index]
        # Endpoint CTR is clear-on-zero. STAT and DTOG toggle on ones.
        self.reg[index] = (old & value & 0x8080) | ((old ^ value) & 0x7070) | (value & 0x070f)
        if index in (2, 5, 7) and self.reg[index] & 0x3000 == 0x3000:
            assert self.word(index * 4 + 3) == 0x8400
            if index == 5 and self.reset_on_arm:
                self.reset_on_arm = False
                self.fault = 0x400

    def word(self, index, value=None):
        address = PMA + index * 4
        if value is None:
            return WORD.unpack(self.cpu.mem_read(address, 4))[0]
        self.cpu.mem_write(address, WORD.pack(value))

    def out(self, endpoint, data):
        assert self.reg[endpoint] & 0x3000 == 0x3000 and len(data) <= 64
        index = endpoint * 4 + 2
        for pos in range(0, len(data), 2):
            self.word((BANKS[index] + pos) // 2, int.from_bytes(data[pos:pos + 2], "little"))
        self.word(index + 1, 0x8400 | len(data))
        self.reg[endpoint] ^= 0xd000
        if not endpoint and data:  # Empty EP0 OUT is the status stage.
            self.reg[0] |= 0x800

    def ack(self, endpoint):
        assert self.reg[endpoint] & 0x30 == 0x30
        index = endpoint * 4
        count = self.word(index + 1)
        assert count <= 64
        base = BANKS[index] // 2
        self.reg[endpoint] ^= 0xd0
        return b"".join(WORD.pack(self.word(base + pos))[:2] for pos in range((count + 1) // 2))[:count]

    def turn(self, expected=None):
        self.now += 5
        self.cpu.mem_write(CLOCK, WORD.pack(self.now))
        if self.status():
            assert self.enabled & USB
            self.pending |= USB
            token = self.call("mw_split_irq", USBD)
            assert token == SOURCES and not self.reg[CNTR] and self.enabled == self.peer
            assert self.cpu.mem_read(MAILBOX, 4) == WORD.pack(SOURCES)
        result = self.call("mw_split_poll", *self.args)
        assert self.cpu.mem_read(MAILBOX, 4) == WORD.pack(0)
        if expected is None:
            expected = 2 if self.status() else 1
        assert result == expected, (result, expected, self.now, self.reg)
        if result:
            assert self.enabled == USB | self.peer and self.reg[CNTR] == SOURCES
            assert self.pending == (USB | self.peer if result == 2 else self.peer)
        else:
            assert self.enabled == self.peer and not self.reg[CNTR]

    def ready(self):
        assert self.call("mw_split_irq", USBD) == 0 and self.enabled == USB | PEER
        self.turn()
        assert all(self.reg[i] & 0x3000 == 0x3000 for i in (2, 5, 7))
        for _ in range(500):
            self.turn()

    def wrapper(self, opcode, count=1, lun=0, tag=77, diagnostic=False):
        inquiry = opcode == 0x12
        width = 12 if self.ufi and not diagnostic else (6 if inquiry else 10)
        cdb = bytearray(16)
        cdb[0] = opcode
        cdb[4 if inquiry else 8] = 36 if inquiry else count
        return struct.pack("<4sIIBBB", b"USBC", tag, 36 if inquiry else 512 * count,
                           0 if opcode == 0x2a else 128, lun, width) + cdb

    def wait(self, endpoint):
        mask = 0x3000 if endpoint in (2, 5, 7) else 0x30
        for _ in range(600):
            if self.reg[endpoint] & mask == mask:
                return
            self.turn()
        raise AssertionError((endpoint, self.reg))

    def setup(self, kind, code, index, value=0):
        self.out(0, struct.pack("<BBHHH", kind, code, value, index, 0))
        self.turn()
        assert self.ack(0) == b""
        self.turn()

    def reset_storage(self, diagnostic=False):
        self.setup(0x21, 0xff, 3 if diagnostic else 2)
        rx = 7 if diagnostic else 5
        self.setup(2, 1, 0x80 | (rx - 1))
        assert self.reg[rx] & 0x3000 != 0x3000
        self.setup(2, 1, rx)
        assert self.reg[rx] == 0x3000 | rx

    def reset_bus(self):
        # The platform owns reset acknowledgement and restores stopped
        # endpoints and PMA capacity before invoking the drain entry.
        self.fault = 0
        self.reg[0x4c] = 128
        self.reg.update(enumerate([0x3220, 0x621, 0x2002, 0x23, 0x24, 0x2005, 0x26, 0x2007]))
        for index in (3, 11, 23, 31):
            self.word(index, 0x8400)
        assert self.call("mw_split_bus_reset", *self.args) == 1
        self.enabled |= USB
        self.reg[CNTR] = SOURCES
        self.setup(0, 5, 0, value=9)
        assert self.reg[0x4c] == 137
        self.setup(0, 9, 0, value=1)
        assert len(self.ack(1)) == 10
        self.turn()
        assert self.reg[5] == 0x3005

    def lease(self):
        self.out(5, self.wrapper(0x2a))
        self.turn()
        for _ in range(8):
            self.out(5, b"x" * 64)
            self.turn()
        for _ in range(600):
            self.turn()
            if self.output() >> 8 == 2:
                return
        raise AssertionError("write lease never issued")

    def output(self):
        return WORD.unpack(self.cpu.mem_read(self.control + 4, 4))[0]

    def unchanged(self):
        self.out(5, self.wrapper(0x28))
        self.turn()
        for index in range(8):
            self.wait(4)
            assert self.ack(4) == bytes([index]) * 64
            self.turn()
        self.status_in()

    def status_in(self, endpoint=4, tag=77):
        self.wait(endpoint)
        assert self.ack(endpoint) == struct.pack("<4sIIB", b"USBS", tag, 0, 0)
        self.turn()


def exercise(bus):
    bus.ready()
    # Delayed memory monitoring uses whole seconds. It must not rewind the
    # millisecond clock or admit a duplicate scan in the same second.
    assert bus.call("mw_split_tick", *bus.args[:2], bus.now // 1000) == 1
    assert bus.call("mw_split_tick", *bus.args[:2], bus.now // 1000) == 0
    transfers(bus)

    # Inject a completed inquiry between ISTR sampling and ICPR. A lost
    # NVIC edge must not strand the packet. The held ticket also survives
    # an unrelated diagnostic reset.
    bus.at_clear = lambda: bus.out(5, bus.wrapper(0x12, lun=1))
    bus.out(2, b"STATUS\n")
    bus.turn(2)
    bus.turn()
    bus.reset_storage(diagnostic=True)
    assert bus.ack(3) == b"journal idle\r\n"
    assert len(bus.ack(4)) == 36
    bus.turn()
    bus.turn()
    bus.status_in()

    bus.out(5, bus.wrapper(0x12))
    bus.interrupt_after_load = True
    assert bus.call("mw_split_poll", *bus.args) == 2
    assert bus.cpu.mem_read(MAILBOX, 4) == WORD.pack(SOURCES)
    assert bus.call("mw_split_poll", *bus.args) == 1
    assert len(bus.ack(4)) == 36
    bus.turn()
    bus.status_in()

    # Idle work cannot steal the top half's token, even under an outer mask.
    bus.out(5, bus.wrapper(0x12))
    token = bus.call("mw_split_irq", USBD)
    assert token == SOURCES
    bus.cpu.reg_write(arm.UC_ARM_REG_PRIMASK, 1)
    assert bus.call("mw_split_idle", *bus.args) == 2 and bus.status() == 0x8015
    bus.cpu.reg_write(arm.UC_ARM_REG_PRIMASK, 0)
    assert bus.cpu.mem_read(MAILBOX, 4) == WORD.pack(SOURCES)
    assert bus.call("mw_split_irq", USBD) == 0  # masked re-entry cannot erase the token
    assert bus.call("mw_split_poll", *bus.args) == 1
    assert len(bus.ack(4)) == 36
    bus.turn()
    bus.status_in()

    # An unrelated EP0 request must still notice loss of write permission.
    bus.lease()
    bus.cpu.mem_write(CLOCK + 12, WORD.pack(1))
    bus.reset_storage(diagnostic=True)
    assert bus.output() >> 8 == 0
    bus.cpu.mem_write(CLOCK + 12, WORD.pack(0))
    bus.reset_storage()
    bus.unchanged()

    bus.lease()
    bus.reset_storage()
    assert bus.output() == 0
    bus.unchanged()
    bus.lease()
    bus.fault = 0x400
    bus.turn(0)
    assert bus.output() == 0
    bus.reset_bus()
    bus.unchanged()

    # RESET during the final rearm write must latch stop and drain.
    bus.out(5, bus.wrapper(0x2a))
    bus.reset_on_arm = True
    bus.turn(0)
    assert not bus.reset_on_arm and bus.output() == 0
    assert bus.call("mw_split_poll", *bus.args) == 0
    bus.reset_bus()
    bus.unchanged()

    # Corrupted ownership information cannot authorize PMA access.
    bus.out(5, bus.wrapper(0x12))
    assert bus.call("mw_split_irq", USBD) == SOURCES
    before = bus.cpu.mem_read(PMA, PMA_SPAN)
    bus.cpu.mem_write(MAILBOX, WORD.pack(SOURCES ^ 0x400))
    assert bus.call("mw_split_poll", *bus.args) == 0
    assert bus.enabled == PEER and not bus.reg[CNTR]
    assert bus.output() == 0 and bus.cpu.mem_read(PMA, PMA_SPAN) == before
    bus.reset_bus()

    # A live peer at the point of deferred staging must stop the owner
    # without modifying either the PMA payload or the descriptor.
    bus.out(5, bus.wrapper(0x28))
    bus.turn()
    before = bus.cpu.mem_read(PMA, PMA_SPAN)
    bus.reg[5] |= 0x1000
    bus.turn(0)
    assert bus.output() == 0 and bus.cpu.mem_read(PMA, PMA_SPAN) == before


def load_elf(elf):
    binary = elf.with_suffix(".bin")
    subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", str(elf), str(binary)], check=True)
    symbols = {row[2]: int(row[0], 16) for line in subprocess.check_output(
        ["arm-none-eabi-nm", str(elf)], text=True).splitlines() if len(row := line.split()) == 3}
    listing = subprocess.check_output(["arm-none-eabi-nm", "-C", str(elf)], text=True)
    return binary.read_bytes(), symbols, listing


def verify(elf):
    image, symbols, listing = load_elf(elf)
    for ufi in (False, True):
        bus = Bus(image, symbols, listing, ufi)
        exercise(bus)
        budget = stack.interrupt_budget(bus.peak[0], [bus.peak[1]] * 2)
        assert "error" not in (budget["thread_level"], budget["irq_level"]), budget
        assert bus.peak[1] <= 64 and bus.steps[1] <= 64 and bus.steps[0] < 100_000
        print("IRQ20", "UFI" if ufi else "SCSI", "peak bytes", bus.peak,
              "max instructions", bus.steps, "modeled", budget, flush=True)
    print(f"IRQ20: SCSI and UFI, {len(image)} bytes")
    return image, symbols, listing


def transfers(bus, expected_status=b"journal idle\r\n"):
    bus.out(5, bus.wrapper(0x2a, 2))
    bus.turn()
    for index in range(16):
        bus.wait(5)
        bus.out(5, bytes([index]) * 64)
        bus.turn()
        if index == 7:
            bus.out(7, bus.wrapper(0x12, tag=88, diagnostic=True))
            bus.out(2, b"STATUS\n")
            bus.turn()
            bus.turn()
            assert bus.ack(3) == expected_status
            assert bus.ack(6)[16:30] == b"DIAGNOSTIC RAM"
            bus.turn()
            bus.turn()
            bus.status_in(6, 88)
    bus.status_in()
    bus.out(5, bus.wrapper(0x28, 2))
    bus.turn()
    for index in range(16):
        bus.wait(4)
        assert bus.ack(4) == bytes([index]) * 64
        bus.turn()
    bus.status_in()


    # Two independent disks must not alias at the same logical address.
    for opcode in (0x2a, 0x28):
        bus.out(5, bus.wrapper(opcode, lun=1))
        bus.turn()
        for index in range(8):
            packet = bytes([0xff - index]) * 64
            if opcode == 0x2a:
                bus.wait(5)
                bus.out(5, packet)
            else:
                bus.wait(4)
                assert bus.ack(4) == packet
            bus.turn()
        bus.status_in()
    bus.unchanged()
