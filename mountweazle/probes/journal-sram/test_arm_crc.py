# SPDX-License-Identifier: MIT
"""Run the real ARM record checksum against an independent host oracle."""
from pathlib import Path
import tempfile
import unittest
import zlib

import unicorn as uc
from unicorn import arm_const as arm

from emulate_crc import AHB, BASE, ENABLE, WORD, install
from probe_window import REPO, crc_core, run, symbols

FLASH = 0x08000000
RAM = 0x20000000
STOP = FLASH + 0xfffe

ENTRY = r"""
#![no_std]
#![no_main]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! { loop {} }
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check(ptr: *const u8, len: usize) -> u32 {
    // SAFETY: test runner provides a readable, initialized RAM range.
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
    mountweazle_core::record::checksum(bytes)
}
#[unsafe(no_mangle)]
pub extern "C" fn capture() -> u32 {
    use mountweazle_core::retained::{Retained, REPORT_BYTES};
    let message = b"CRITICAL Rust panic test\r\nfixture\r\n";
    let slot = Retained::empty();
    let mut recovered = [0; REPORT_BYTES];
    u32::from(slot.capture(message) && matches!(slot.recover(&mut recovered),
        Ok(Some(report)) if report.text() == message))
}
"""


class ArmCrc(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        crate = REPO / "mountweazle/crates/core"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            deps = crc_core(root, crate) / "thumbv7em-none-eabi/release"
            elf = root / "test.elf"
            (root / "entry.rs").write_text(ENTRY)
            script = root / "test.ld"
            script.write_text("SECTIONS { .text 0x08000000 : { *(.text*) *(.rodata*) } }")
            run("rustc", "--edition=2024", "--target=thumbv7em-none-eabi", "-Cpanic=abort",
                "-Copt-level=s", "-Clto=fat", "-Clink-arg=--entry=check", "-Clink-arg=-ucapture", f"-Clink-arg=-T{script}",
                f"-Ldependency={deps}", "--extern", f"mountweazle_core={deps}/libmountweazle_core.rlib",
                root / "entry.rs", "-o", elf, cwd=crate)
            cls.entry = symbols(elf)["check"]
            cls.capture = symbols(elf)["capture"]
            run("arm-none-eabi-objcopy", "-O", "binary", "-j", ".text", "-j", ".rodata", elf, root / "image")
            cls.image = (root / "image").read_bytes()

    def setUp(self):
        cpu = self.cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
        cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
        cpu.mem_map(FLASH, 65536, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
        cpu.mem_write(FLASH, self.image)
        cpu.mem_map(RAM, 16384)
        cpu.mem_map(AHB & ~4095, 4096)
        install(cpu)
        self.widths = []
        self.results = 0

        def count(machine, kind, address, size, value, context):
            if kind == uc.UC_MEM_READ:
                self.results += 1
            else:
                self.widths.append(size)

        cpu.hook_add(uc.UC_HOOK_MEM_WRITE | uc.UC_HOOK_MEM_READ, count, begin=BASE, end=BASE + 3)

    def check(self, data, offset=0, *, busy=False, exception=0, denied=False, final_clocks=None):
        cpu = self.cpu
        clocks = 0x105 | (ENABLE if busy else 0)
        cpu.mem_write(AHB, WORD.pack(clocks))
        cpu.mem_write(RAM + offset, data)
        cpu.reg_write(arm.UC_ARM_REG_IPSR, exception)
        cpu.reg_write(arm.UC_ARM_REG_SP, RAM + 16384)
        cpu.reg_write(arm.UC_ARM_REG_LR, STOP | 1)
        cpu.reg_write(arm.UC_ARM_REG_R0, RAM + offset)
        cpu.reg_write(arm.UC_ARM_REG_R1, len(data))
        self.widths = []
        self.results = 0
        cpu.emu_start(self.entry | 1, STOP, count=500000)
        self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_PC), STOP)
        self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_R0), zlib.crc32(data))
        self.assertEqual(cpu.mem_read(AHB, 4), WORD.pack(clocks if final_clocks is None else final_clocks))
        fallback = busy or exception or denied
        self.assertEqual(self.results, int(not fallback))
        expected = [] if fallback else [4] * (len(data) // 4) + [1] * (len(data) % 4)
        self.assertEqual(self.widths, expected)

    def test_crash_capture_never_acquires_crc(self):
        cpu = self.cpu
        for clocks in (0x105, 0x105 | ENABLE):
            cpu.mem_write(AHB, WORD.pack(clocks))
            cpu.reg_write(arm.UC_ARM_REG_SP, RAM + 16384)
            cpu.reg_write(arm.UC_ARM_REG_LR, STOP | 1)
            cpu.emu_start(self.capture | 1, STOP, count=500000)
            self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_PC), STOP)
            self.assertEqual(cpu.reg_read(arm.UC_ARM_REG_R0), 1)
            self.assertEqual(cpu.mem_read(AHB, 4), WORD.pack(clocks))
            self.assertEqual(self.widths, [])
            self.assertEqual(self.results, 0)

    def test_clock_enable_did_not_latch(self):
        def deny(cpu, *_):
            cpu.mem_write(AHB, WORD.pack(0x105))

        self.cpu.hook_add(uc.UC_HOOK_MEM_READ, deny, begin=AHB, end=AHB + 3)
        self.check(b"123456789", denied=True)

    def test_alignment_and_tail(self):
        self.check(b"123456789")
        for offset in range(4):
            for length in (*range(69), 511, 512, 2042, 2048, 4104):
                self.check((bytes(range(256)) * 17)[:length], offset)

    def test_nonuniform_data_and_reuse(self):
        from random import Random
        generator = Random(0x403a)
        for length in range(2040, 2049):
            self.check(generator.randbytes(length), length % 4)
        self.check(bytes(2042))
        self.check(b"\xff" * 2042)

    def test_concurrent_clock_change(self):
        def intervene(cpu, *_):
            cpu.mem_write(AHB, WORD.pack(ENABLE | 0x204))

        self.cpu.hook_add(uc.UC_HOOK_MEM_READ, intervene, begin=BASE, end=BASE + 3)
        self.check(bytes(512), final_clocks=0x204)

    def test_software_fallback(self):
        for length in (1, 2, 3, 4, 63, 65, 2042):
            data = bytes((i * 23 + 1) % 256 for i in range(length))
            self.check(data, busy=True)
            self.check(data, exception=3)
        self.check(b"\xff" * 2042, exception=3)


if __name__ == "__main__":
    unittest.main()
