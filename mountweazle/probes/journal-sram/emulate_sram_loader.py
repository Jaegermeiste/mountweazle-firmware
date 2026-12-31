# SPDX-License-Identifier: MIT
"""Guarded maintenance transfer for a fresh Unicorn CPU only. No probe transport."""
from dataclasses import dataclass
from hashlib import sha256
import struct

import unicorn as uc
from unicorn import arm_const as arm

from emulate_busy import STATUS
from emulate_store import PAGE
from size_layout import run
from stack_profile import THREAD_BYTES

FLASH = 0x08000000
FLASH_END = FLASH + 256 * 1024
RAM = 0x20000000
END = RAM + 224 * 1024
VECTORS = struct.Struct("<128I")
BASE = RAM + VECTORS.size
DATA = 0x20006000
TASK = 0x20009000
REQUEST_BYTES = 20 + PAGE
PERMIT_BYTES = 48 + PAGE
SHADOW = TASK + 3 * PAGE
STORE_BYTES = 55 * PAGE
GUARD = SHADOW + STORE_BYTES
MAP_PAGE = 4096
BOTTOM = GUARD + MAP_PAGE
TOP = BOTTOM + THREAD_BYTES
BUFFERS = 0x20030000
POISON = b"\xa5"
CONTROLLER = STATUS & -MAP_PAGE
RW = uc.UC_PROT_READ | uc.UC_PROT_WRITE


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


@dataclass(frozen=True)
class Image:
    # Trust the isolated build, never a digest supplied by the transfer.
    digest: bytes
    size: int
    reset: int
    trap: int
    permit: int
    code_end: int
    static_end: int
    buffer_end: int

    @classmethod
    def from_link(cls, app, linked, board, *, stem="maintenance"):
        elf = app / f"{stem}.elf"
        headers = run("arm-none-eabi-readelf", "-lW", elf)
        loads = [row.split() for row in headers.splitlines() if row.strip().startswith("LOAD ")]
        require(len(loads) == 2, "unexpected segment count")
        for row, start, limit, flags in zip(loads, (BASE, DATA), (DATA, TASK), ("RE", "RW")):
            virtual, physical, stored, memory = (int(field, 16) for field in row[2:6])
            require(virtual == physical == start and 0 < stored <= memory <= limit - start
                    and "".join(row[6:-1]) == flags, "unsafe segment")
        require(linked["_journal_start"] == linked["journal_vectors"] == BASE
                and linked["_code_start"] == BASE + VECTORS.size
                and linked["_sdat"] == DATA < linked["_edat"] <= linked["_sbss"]
                and linked["_sbss"] < linked["mw_log_storage"] < linked["_ebss"] <= TASK
                and linked["_thread_stackbottom"] == BOTTOM and linked["_thread_stacktop"] == TOP
                and linked["mw_split_buffers"] == BUFFERS < linked["mw_split_buffer_end"] <= END - MAP_PAGE
                and linked["_ebss"] - linked["mw_log_storage"] == board["_ebss"] - board["mw_log_storage"]
                and linked["mw_split_buffer_end"] == board["mw_split_buffer_end"], "layout mismatch")
        run("arm-none-eabi-objcopy", "-O", "binary", elf, f"{stem}.bin", cwd=app)
        raw = (app / f"{stem}.bin").read_bytes()
        image = cls(sha256(raw).digest(), linked["_edat"] - BASE, linked["maintenance_reset"],
                    linked["unexpected_exception"], linked["mw_board_permit"], linked["_code_end"],
                    linked["_ebss"], linked["mw_split_buffer_end"])
        image.validate(raw)
        return image, raw

    def validate(self, raw):
        require(len(raw) == self.size and VECTORS.size < self.size <= TASK - BASE
                and self.size % 4 == 0, "image size")
        stack, entry, *handlers = VECTORS.unpack_from(raw)
        require(stack == TOP and entry == self.reset + 1 and self.reset != self.trap
                and all(handler == self.trap + 1 for handler in handlers)
                and all(pc & 1 and BASE + VECTORS.size < pc <= self.code_end
                        for pc in (entry, *handlers)), "vectors")
        offset = self.permit - BASE
        require(self.code_end <= self.permit <= DATA - PERMIT_BYTES
                and raw[offset:offset + PERMIT_BYTES] == bytes(PERMIT_BYTES), "default grant")
        require(sha256(raw).digest() == self.digest, "changed payload")

    def plan(self, raw, request, offer, store, *, inert=False):
        self.validate(raw)
        require(len(request) == REQUEST_BYTES and len(offer) == PERMIT_BYTES
                and len(store) == STORE_BYTES, "fixture extent")
        if inert:
            # Match the physical transfer including the consumed request and
            # padding. The normal model deliberately poisons these gaps.
            require(not any(request) and not any(offer) and store == b"\xff" * STORE_BYTES,
                    "nonempty inert placement")
            return ((BASE, raw), (TASK, bytes(SHADOW - TASK)), (SHADOW, store))
        # The independent fictional grant is the only permitted substitution.
        offset = self.permit - BASE
        sealed = raw[:offset] + offer + raw[offset + PERMIT_BYTES:]
        return ((BASE, sealed), (TASK, request), (SHADOW, store))

    def load(self, cpu, raw, request, offer, store, slot, *, inert=False, snapshot=None):
        # The full bank-address model and a live stock session are both
        # ineligible. A failed transfer requires a fresh machine.
        regions = list(cpu.mem_regions())
        require((RAM, END - 1, RW) in regions and (CONTROLLER, CONTROLLER + MAP_PAGE - 1, RW) in regions
                and all(end < FLASH or start >= FLASH_END for start, end, _ in regions), "memory map")
        require(all(cpu.reg_read(reg) == 0 for reg in
                    (arm.UC_ARM_REG_PC, arm.UC_ARM_REG_SP, arm.UC_ARM_REG_CONTROL, arm.UC_ARM_REG_IPSR))
                and cpu.mem_read(RAM, END - RAM) == POISON * (END - RAM), "stale CPU or RAM")
        require(0 <= slot < STORE_BYTES // PAGE, "invalid slot")
        plan = self.plan(raw, request, offer, store, inert=inert)
        # The caller owns a newly created, stopped, poisoned emulator. Validate
        # all spans before touching memory, then verify every byte including gaps.
        expected = bytearray(POISON * (END - RAM))
        for address, data in plan:
            expected[address - RAM:address - RAM + len(data)] = data
        for address, data in plan:
            cpu.mem_write(address, data)
        self.readback(cpu, expected)
        cpu.mem_protect(RAM, DATA - RAM, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
        cpu.mem_protect(CONTROLLER, MAP_PAGE, uc.UC_PROT_READ)
        for start, end in ((GUARD, BOTTOM), (TOP, BUFFERS), (END - MAP_PAGE, END)):
            cpu.mem_protect(start, end - start, uc.UC_PROT_NONE)
        self.monitor(cpu, slot, snapshot)
        cpu.reg_write(arm.UC_ARM_REG_PRIMASK, 1)
        cpu.reg_write(arm.UC_ARM_REG_SP, TOP)
        cpu.reg_write(arm.UC_ARM_REG_PC, self.reset | 1)
        self.check_entry(cpu)
        return self.reset | 1

    @staticmethod
    def readback(cpu, expected):
        require(cpu.mem_read(RAM, END - RAM) == expected, "SRAM readback")

    def check_entry(self, cpu):
        require(cpu.reg_read(arm.UC_ARM_REG_PC) == self.reset
                and cpu.reg_read(arm.UC_ARM_REG_SP) == TOP
                and cpu.reg_read(arm.UC_ARM_REG_PRIMASK) == 1, "entry readback")

    def monitor(self, cpu, slot, snapshot=None):
        page = SHADOW + slot * PAGE
        writable = ((DATA, self.static_end), (TASK, TASK + 4),
                    (TASK + REQUEST_BYTES, TASK + 2 * REQUEST_BYTES),
                    (page, page + PAGE), (BOTTOM, TOP), (BUFFERS, self.buffer_end))

        def protect(machine, access, address, width, value, context):
            if snapshot is not None and SHADOW <= address < GUARD and snapshot.remaining:
                snapshot.accept(address, width, value)
                return
            require(any(start <= address and address + width <= end for start, end in writable),
                    f"write outside maintenance regions at {address:#x}")

        def execute(machine, address, size, context):
            require(BASE + VECTORS.size <= address and address + size <= self.code_end, "execution outside code")

        cpu.hook_add(uc.UC_HOOK_MEM_WRITE, protect, begin=RAM, end=END - 1)
        cpu.hook_add(uc.UC_HOOK_BLOCK, execute)


def qualify(loader, raw):
    """Corrupt one boundary at a time before allowing a real replay."""
    rejected = 0

    def refuse(check, *args, **kwargs):
        nonlocal rejected
        try:
            check(*args, **kwargs)
        except ValueError:
            rejected += 1
        else:
            raise AssertionError(f"accepted malformed input in {check.__name__}")

    for offset in (0, 4, 8, VECTORS.size - 4, VECTORS.size, loader.permit - BASE, len(raw) - 1):
        changed = bytearray(raw)
        changed[offset] ^= 1
        refuse(loader.validate, bytes(changed))
    for invalid in (b"", raw[:-4], raw[:-1], raw + bytes(4)):
        refuse(loader.validate, invalid)

    inert = [bytes(REQUEST_BYTES), bytes(PERMIT_BYTES), b"\xff" * STORE_BYTES]
    for index, region in enumerate(inert):
        changed = inert.copy()
        changed[index] = region[:-1] + bytes([region[-1] ^ 1])
        refuse(loader.plan, raw, *changed, inert=True)

    fixtures = [bytes(REQUEST_BYTES), bytes(PERMIT_BYTES), bytes(STORE_BYTES)]
    for index, region in enumerate(fixtures):
        for invalid in (region[:-1], region + b"\0"):
            inputs = fixtures.copy()
            inputs[index] = invalid
            refuse(loader.plan, raw, *inputs)

    cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
    cpu.mem_map(CONTROLLER, MAP_PAGE, RW)
    cpu.mem_map(RAM, 96 * 1024, RW)
    refuse(loader.load, cpu, raw, *fixtures, 0)
    cpu.mem_unmap(RAM, 96 * 1024)
    cpu.mem_map(RAM, END - RAM, RW)
    refuse(loader.load, cpu, raw, *fixtures, 0)
    cpu.mem_write(RAM, POISON * (END - RAM))
    cpu.mem_map(FLASH, MAP_PAGE)
    refuse(loader.load, cpu, raw, *fixtures, 0)
    cpu.mem_unmap(FLASH, MAP_PAGE)
    cpu.reg_write(arm.UC_ARM_REG_SP, TOP)
    refuse(loader.load, cpu, raw, *fixtures, 0)
    cpu.reg_write(arm.UC_ARM_REG_SP, 0)
    refuse(loader.load, cpu, raw, *fixtures, -1)
    refuse(loader.load, cpu, raw, *fixtures, STORE_BYTES // PAGE)
    require(cpu.mem_read(RAM, END - RAM) == POISON * (END - RAM), "preflight modified SRAM")
    for address, data in loader.plan(raw, *fixtures):
        cpu.mem_write(address, data)
    expected = bytes(cpu.mem_read(RAM, END - RAM))
    for address in (RAM, BASE, loader.permit, DATA, TASK, SHADOW, GUARD - 1, GUARD, TOP - 1, BUFFERS, END - 1):
        original = expected[address - RAM]
        cpu.mem_write(address, bytes([original ^ 1]))
        refuse(loader.readback, cpu, expected)
        cpu.mem_write(address, bytes([original]))
    loader.readback(cpu, expected)

    registers = ((arm.UC_ARM_REG_PC, loader.reset | 1), (arm.UC_ARM_REG_SP, TOP), (arm.UC_ARM_REG_PRIMASK, 1))
    for register, value in registers:
        cpu.reg_write(register, value)
    for register, value in registers:
        cpu.reg_write(register, 0)
        refuse(loader.check_entry, cpu)
        cpu.reg_write(register, value)
    loader.check_entry(cpu)
    cpu.mem_protect(RAM, DATA - RAM, uc.UC_PROT_ALL)

    # A complete transfer seals the executable pages and cannot be replayed
    # on the same machine, even with an otherwise valid input.
    fresh = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
    fresh.mem_map(RAM, END - RAM, RW)
    fresh.mem_map(CONTROLLER, MAP_PAGE, RW)
    fresh.mem_write(RAM, POISON * (END - RAM))
    loader.load(fresh, raw, *fixtures, 0)
    regions = list(fresh.mem_regions())
    for address, access in ((BASE, uc.UC_PROT_READ | uc.UC_PROT_EXEC), (DATA, RW),
                            (SHADOW, RW), (GUARD, uc.UC_PROT_NONE), (BOTTOM, RW),
                            (TOP, uc.UC_PROT_NONE), (CONTROLLER, uc.UC_PROT_READ)):
        require(any(start <= address <= end and flags == access for start, end, flags in regions),
                "wrong launch permissions")
    refuse(loader.load, fresh, raw, *fixtures, 0)

    # Run a single Thumb STR on a disposable CPU, independent of the sealed
    # replay. Exercise the sub-page monitor even without page protection.
    loader.monitor(cpu, 0)
    instruction = BASE + VECTORS.size
    cpu.mem_write(instruction, b"\x08\x60")  # str r0, [r1]
    cpu.reg_write(arm.UC_ARM_REG_R0, 0x12345678)

    def store_word(address):
        cpu.reg_write(arm.UC_ARM_REG_R1, address)
        cpu.emu_start(instruction | 1, instruction + 2, count=1)

    store_word(SHADOW)
    assert cpu.mem_read(SHADOW, 4) == b"\x78\x56\x34\x12"
    for address in (BASE, loader.static_end, TASK + 4, SHADOW - 4, SHADOW + PAGE - 2,
                    SHADOW + PAGE, BOTTOM - 4, TOP, loader.buffer_end):
        refuse(store_word, address)
    refuse(cpu.emu_start, loader.code_end | 1, loader.code_end + 2, 0, 1)
    print(f"Guarded maintenance loader: {rejected} rejected inputs and boundary violations, "
          f"SHA256 {loader.digest.hex()}")
