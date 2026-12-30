# SPDX-License-Identifier: MIT
"""Run isolated SRAM controls. Synthetic cycle stamps never measure hardware."""
from pathlib import Path
import struct
import tempfile
import unittest
import zlib

import unicorn as uc
from unicorn import arm_const as arm

from cycle_report import summary
from emulate_crc import AHB, ENABLE, WORD, install
from probe_window import HERE, REPO, crc_core, run, symbols

BASE, STOP = 0x2000e000, 0x20024000
DATA, REPORT = 0x20025000, 0x20025900
CTRL, COUNT, DEBUG = 0xe0001000, 0xe0001004, 0xe000edfc
MPU, SELECT, ATTR = 0xe000ed90, 0xe000ed98, 0xe000eda0
CLOCK, FLAGS, VTOR = 0x40021000, 0x40021008, 0xe000ed08
INPUT = bytes((i * 37 + 11) % 256 for i in range(2051))


def build(root):
    crate = REPO / "mountweazle/crates/core"
    libs = crc_core(root, crate) / "thumbv7em-none-eabi/release"
    archive = root / "cycles.a"
    run("rustc", "--edition=2024", "--target=thumbv7em-none-eabi", "--crate-type=staticlib",
        "-Cpanic=abort", "-Clto=fat", "-Copt-level=s", "-Dwarnings", f"-Ldependency={libs}",
        "--extern", f"mountweazle_core={libs}/libmountweazle_core.rlib",
        HERE / "cycle_probe.rs", "-o", archive, cwd=crate)
    script = root / "cpu.ld"
    script.write_text("""SECTIONS {
        .text 0x2000e000 : { KEEP(*(.vectors)) *(.text*) *(.rodata*) }
        .state : { *(.data*) *(.bss*) }
        ASSERT(SIZEOF(.state) == 0, "unexpected startup dependency")
        /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) }
    }""")
    elf = root / "cpu.elf"
    run("arm-none-eabi-gcc", "-std=gnu11", "-mcpu=cortex-m4", "-mthumb", "-mfloat-abi=soft",
        "-Os", "-Wall", "-Wextra", "-Werror", "-ffreestanding", "-nostdlib", "-ffunction-sections",
        "-Wl,--gc-sections,-z,noexecstack,-u,measure_crc,-u,protect_stacks,-u,arm_detector,-u,fault_start", "-T", script,
        HERE / "fault_probe.c", archive, "-o", elf)
    run("arm-none-eabi-objcopy", "-O", "binary", elf, root / "cpu.bin")
    image = (root / "cpu.bin").read_bytes()
    code = symbols(elf)
    stack, entry, *handlers = struct.unpack_from("<128I", image)
    if (len(image) > STOP - BASE or stack != 0x20028000 or entry != (code["timing_start"] | 1)
            or set(handlers) != {code["exception_entry"] | 1}
            or any(not BASE + 512 <= address < BASE + len(image) for address in (entry, *handlers))):
        raise ValueError("unexpected CPU control layout")
    return image, code


class Controls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as folder:
            cls.image, cls.code = build(Path(folder))
        print("Private ARM controls:", len(cls.image), "bytes")

    def put(self, address, value):
        self.cpu.mem_write(address, WORD.pack(value))

    def get(self, address):
        return WORD.unpack(self.cpu.mem_read(address, 4))[0]

    def setUp(self):
        cpu = self.cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
        cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
        for address in (0x40021000, 0xe0001000, 0xe000e000):
            cpu.mem_map(address, 4096)
        cpu.mem_map(BASE, STOP - BASE, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
        cpu.mem_map(STOP, 16384, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
        cpu.mem_write(BASE, self.image)
        cpu.mem_write(DATA, INPUT)
        self.put(VTOR, BASE)
        install(cpu)

    def call(self, name, *args):
        cpu = self.cpu
        cpu.reg_write(arm.UC_ARM_REG_SP, 0x20028000)
        cpu.reg_write(arm.UC_ARM_REG_LR, STOP | 1)
        for index, value in enumerate(args):
            cpu.reg_write(arm.UC_ARM_REG_R0 + index, value)
        cpu.emu_start(self.code[name] | 1, STOP, count=500000)
        self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_PC), STOP)
        return cpu.reg_read(arm.UC_ARM_REG_R0)

    def test_batch(self):
        # Stamps are deliberately synthetic. Only sequence and parity are tested.
        stamps = iter([10, 14, 30, 60, 80, 120] * 96)

        def read(*_):
            if self.get(CTRL) & 1:
                self.put(COUNT, next(stamps))

        def finish(cpu, kind, address, size, value, _):
            if value:
                self.assertEqual(value, 0x43524300)
                cpu.emu_stop()

        self.cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=COUNT, end=COUNT + 3)
        self.cpu.hook_add(uc.UC_HOOK_MEM_WRITE, finish, begin=REPORT, end=REPORT + 3)
        self.cpu.reg_write(arm.UC_ARM_REG_SP, self.get(BASE))
        self.cpu.mem_write(DATA, bytes(len(INPUT)))
        self.cpu.emu_start(self.get(BASE + 4), STOP, count=5000000)
        header = self.cpu.mem_read(REPORT, 8)
        samples = self.cpu.mem_read(0x20026000, 1920)
        rows = summary(header, samples)
        self.assertEqual(len(rows), 16)
        self.assertEqual(rows[0]["net_median_cycles"], {"software": 31, "hardware": 31})
        for field in (0, 4, 8, 12, 16):
            corrupt = samples.copy()
            corrupt[field:field + 4] = WORD.pack(1 << 25 if field == 0 else 0)
            with self.assertRaises(ValueError):
                summary(header, corrupt)
        for head, body in ((header, samples[:-1]), (bytes(8), samples), (header, samples + b"x")):
            with self.assertRaises(ValueError):
                summary(head, body)
        self.assertEqual(self.get(REPORT + 4), 96)
        self.assertEqual(self.cpu.mem_read(DATA, len(INPUT)), INPUT)
        for index in range(96):
            length = (64, 65, 66, 67, 128, 512, 2042, 2048)[index // 4 % 8]
            offset = index // 2 % 2
            self.assertEqual(self.get(0x20026000 + 20 * index + 16), zlib.crc32(INPUT[offset:offset + length]))

    def test_timing(self):
        self.put(DEBUG, 0x400)
        self.put(COUNT, 123)
        self.put(CTRL, 0x40000000)
        stamps = []

        def read(*_):
            if self.get(CTRL) & 1:
                self.put(COUNT, stamps.pop(0))

        self.cpu.hook_add(uc.UC_HOOK_MEM_READ, read, begin=COUNT, end=COUNT + 3)
        for length in (0, 1, 2, 3, 4, 63, 64, 65, 66, 67, 128, 512, 2042, 2048):
            for offset in range(4):
                for reverse in range(2):
                    stamps[:] = [10, 14, 0xfffffff0, 16, 20, 100]
                    self.assertEqual(self.call("measure_crc", length, offset, reverse, REPORT), 0)
                    _, overhead, sw, hw, crc = struct.unpack("<5I", self.cpu.mem_read(REPORT, 20))
                    self.assertEqual((overhead, sw, hw), (4, 80, 32) if reverse else (4, 32, 80))
                    self.assertEqual(crc, zlib.crc32(INPUT[offset:offset + length]))
                    self.assertEqual((self.get(DEBUG), self.get(CTRL), self.get(COUNT)), (0x400, 0x40000000, 123))
                    self.assertFalse(stamps)

    def test_unavailable(self):
        self.assertEqual(self.call("measure_crc", 2049, 0, 0, REPORT), 1)
        self.put(CTRL, 1 << 25)
        self.assertEqual(self.call("measure_crc", 512, 0, 0, REPORT), 2)
        self.put(CTRL, 1)
        self.put(COUNT, 123)
        self.assertEqual(self.call("measure_crc", 512, 0, 0, REPORT), 3)
        self.assertEqual((self.get(CTRL), self.get(COUNT), self.get(DEBUG)), (1, 123, 0))

    def test_running_counter_is_not_reconfigured(self):
        self.put(CTRL, 0x40000001)
        self.put(DEBUG, 1 << 24)
        writes = []
        stamps = iter([2, 3, 4, 5, 20, 21, 40])
        self.cpu.hook_add(uc.UC_HOOK_MEM_READ, lambda *_: self.put(COUNT, next(stamps)),
                          begin=COUNT, end=COUNT + 3)
        self.cpu.hook_add(uc.UC_HOOK_MEM_WRITE, lambda *args: writes.append(args[2]),
                          begin=CTRL, end=COUNT + 3)
        self.assertEqual(self.call("measure_crc", 64, 3, 1, REPORT), 0)
        self.assertEqual(writes, [])
        self.assertEqual(self.get(DEBUG), 1 << 24)

    def test_busy_crc(self):
        self.put(AHB, ENABLE)
        ticks = iter(range(10, 100, 10))
        self.cpu.hook_add(uc.UC_HOOK_MEM_READ, lambda *_: self.put(COUNT, next(ticks)),
                          begin=COUNT, end=COUNT + 3)
        self.assertEqual(self.call("measure_crc", 512, 0, 1, REPORT), 4)
        self.assertEqual((self.get(AHB), self.get(CTRL), self.get(DEBUG)), (ENABLE, 0, 0))

    def test_regions(self):
        self.install_banks()
        self.put(CLOCK, 0x30001)
        self.cpu.reg_write(arm.UC_ARM_REG_SP, self.get(BASE))
        self.cpu.emu_start(self.code["fault_start"] | 1, STOP, count=2000)
        self.assertEqual(self.get(REPORT), 0x100)
        self.assertEqual(self.cpu.reg_read(arm.UC_ARM_REG_PSP), 0x200273c0)
        self.assertEqual(self.cpu.reg_read(arm.UC_ARM_REG_CONTROL) & 2, 2)
        self.assertEqual(self.get(CLOCK), 0xb0001)

    def install_banks(self):
        banks = [[i, 0] for i in range(8)]

        def bank(cpu, kind, address, size, value, _):
            index = self.get(SELECT)
            field = int(address == ATTR)
            if kind == uc.UC_MEM_READ:
                self.put(address, banks[index][field])
            else:
                banks[index][field] = value

        self.cpu.hook_add(uc.UC_HOOK_MEM_READ | uc.UC_HOOK_MEM_WRITE, bank, begin=SELECT + 4, end=ATTR + 3)
        self.put(SELECT, 3)
        self.put(MPU, 8 << 8)
        return banks

    def test_region_ownership(self):
        banks = self.install_banks()
        banks[6][1] = 1
        self.assertEqual(self.call("protect_stacks"), 0)
        self.assertEqual(self.get(SELECT), 3)
        banks[6][1] = 0
        self.assertEqual(self.call("protect_stacks"), 1)
        self.assertEqual(banks[:2], [[0x200267c0, 0x1008000b], [0x200277c0, 0x1008000b]])
        self.assertEqual(self.get(SELECT), 3)
        self.assertEqual(self.get(MPU + 4), 5)
        self.assertTrue(self.get(0xe000ed24) & 0x10000)
        self.assertEqual(self.call("protect_stacks"), 0)

    def test_guard_boundaries(self):
        # Model only the installed no-access regions. Execute an actual
        # Thumb byte load, then dispatch the fault separately as Unicorn
        # cannot enforce 64-byte MPU permissions or stack an M-profile frame.
        banks = self.install_banks()
        self.assertEqual(self.call("protect_stacks"), 1)
        self.cpu.mem_write(BASE + 0x2000, bytes.fromhex("00787047"))  # ldrb r0,[r0]; bx lr
        denied = []

        def check(cpu, kind, address, size, value, _):
            for start, attr in banks:
                if attr & 1 and start <= address < start + (2 << ((attr >> 1) & 31)):
                    self.assertEqual(attr >> 24 & 7, 0)
                    denied.append(address)
                    cpu.emu_stop()

        self.cpu.hook_add(uc.UC_HOOK_MEM_READ, check, begin=0x20026000, end=0x20027fff)
        for guard in (0x200267c0, 0x200277c0):
            for delta in (-1, 0, 63, 64):
                denied.clear()
                self.cpu.reg_write(arm.UC_ARM_REG_R0, guard + delta)
                self.cpu.reg_write(arm.UC_ARM_REG_LR, STOP | 1)
                self.cpu.emu_start(BASE + 0x2001, STOP, count=4)
                self.assertEqual(denied, [guard + delta] if 0 <= delta < 64 else [])

    def test_refuse(self):
        for regions in (0, 1, 9):
            self.put(MPU, regions << 8)
            self.assertEqual(self.call("protect_stacks"), 0)
        self.assertEqual(self.call("arm_detector"), 0)
        self.put(CLOCK, 0x30001)
        self.put(FLAGS, 128)
        self.assertEqual(self.call("arm_detector"), 0)
        self.put(FLAGS, 0)
        self.put(VTOR, 0)
        self.assertEqual(self.call("arm_detector"), 0)
        self.put(VTOR, BASE)
        self.assertEqual(self.call("arm_detector"), 1)
        self.assertEqual(self.get(CLOCK), 0xb0001)
        self.assertEqual(self.call("arm_detector"), 0)

    def test_fault_vectors(self):
        # Explicit exception injection. Unicorn does not model MPU matching or stacking.
        events = []

        def write(cpu, kind, address, size, value, _):
            events.append((address, value))
            if address == 0xe000ed0c:
                cpu.emu_stop()

        self.cpu.hook_add(uc.UC_HOOK_MEM_WRITE, write)
        for vector, status in ((2, 0), (3, 0x10), (4, 0x82), (4, 0x10)):
            events.clear()
            self.put(0xe000ed28, status)
            self.put(0xe000ed34, 0x200267c0 if status & 128 else 0)
            self.put(FLAGS, 0x480 if vector == 2 else 0)
            self.cpu.reg_write(arm.UC_ARM_REG_IPSR, vector)
            self.cpu.reg_write(arm.UC_ARM_REG_MSP, 0)
            self.cpu.emu_start(self.get(BASE + vector * 4), STOP, count=200)
            self.assertEqual(events[-1], (0xe000ed0c, 0x05fa0004))
            self.assertEqual(self.get(REPORT), vector)
            self.assertEqual(self.get(REPORT + 4), status)
            if status & 128:
                self.assertEqual(self.get(REPORT + 16), 0x200267c0)
            self.assertTrue(0x200273c0 <= self.cpu.reg_read(arm.UC_ARM_REG_MSP) <= 0x200277c0)
            self.assertEqual([value for addr, value in events if addr == FLAGS],
                             [0x800400] if vector == 2 else [])


if __name__ == "__main__":
    unittest.main()
