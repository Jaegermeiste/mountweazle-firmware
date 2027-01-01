# SPDX-License-Identifier: MIT
"""Isolated Thumb replay of the stock GPIO helper, without the rest of boot."""
import subprocess

import acquisition as ac
import unicorn as uc
from maintenance_transfer import require
from unicorn import arm_const as arm

TEXT, RETURN, STACK = 0x08004000, 0x08004FFE, 0x20001000
A, B = 0x40010800, 0x40010C00

# V4.1 _user_pins_v4, followed by floppy_init's DIR, STEP, WG, HEAD, WD.
# The mapping and call order are assumptions. Only the helper runs here.
PINS = ((A, 6), (A, 5), (A, 7), (A, 3), (B, 9), (A, 4), (A, 1),
        (B, 8), (B, 6), (B, 7), (B, 5), (A, 2))


def build(folder):
    elf, binary = folder / "gpio.elf", folder / "gpio.bin"
    subprocess.run([
        "arm-none-eabi-gcc", "-Os", "-mcpu=cortex-m4", "-mthumb", "-std=gnu99",
        "-nostdlib", "-ffunction-sections", "-fdata-sections", "-DAT32F4=4",
        "-DMCU=4", "-DNDEBUG", "-iquote", "inc", "-include", "decls.h",
        "-Wall", "-Werror", "-Wno-format",
        f"-Wl,--gc-sections,-e,gpio_configure_pin,-Ttext={TEXT:#x}",
        "src/mcu/at32f4/stm32.c", "-o", elf,
    ], cwd=ac.HERE.parents[2], check=True)
    symbols = subprocess.check_output(["arm-none-eabi-nm", elf], text=True)
    require(f"{TEXT:08x} T gpio_configure_pin" in symbols.splitlines(), "GPIO entry")
    subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", "-j", ".text", elf, binary],
                   check=True)
    return binary.read_bytes()


def initialize(code, mode_a, mode_b):
    """Start from reset latches. Require exactly preload then mode per pin."""
    require(0 < len(code) < RETURN - TEXT, "GPIO text extent")
    cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
    cpu.mem_map(TEXT, 4096, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
    cpu.mem_write(TEXT, code)
    for base in (STACK - 4096, A & ~4095):
        cpu.mem_map(base, 4096, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
    modes = {A: mode_a, A + 4: 0x88844444, B: 0x44484444, B + 4: mode_b}
    for address, value in modes.items():
        cpu.mem_write(address, ac.WORD.pack(value))
    cpu.reg_write(arm.UC_ARM_REG_SP, STACK)
    writes = []

    def observe(cpu, access, address, size, value, context):
        if not STACK - 256 <= address <= STACK - size:
            writes.append((address, size, value))

    cpu.hook_add(uc.UC_HOOK_MEM_WRITE, observe)
    levels = {A: 0, B: 0}
    for port, pin in PINS:
        address = port + 4 * (pin // 8)
        shift = 4 * (pin % 8)
        require((modes[address] >> shift) & 15 == 4, "inherited output")
        modes[address] ^= (4 ^ 2) << shift
        writes.clear()
        cpu.reg_write(arm.UC_ARM_REG_R0, port)
        cpu.reg_write(arm.UC_ARM_REG_R1, pin)
        cpu.reg_write(arm.UC_ARM_REG_R2, 0x12)  # GPO_pushpull(_2MHz, O_FALSE)
        cpu.reg_write(arm.UC_ARM_REG_LR, RETURN | 1)
        cpu.emu_start(TEXT | 1, RETURN, count=128)
        require(cpu.reg_read(arm.UC_ARM_REG_PC) == RETURN
                and cpu.reg_read(arm.UC_ARM_REG_SP) == STACK, "GPIO helper return")
        require(writes == [(port + 16, 4, 1 << pin), (address, 4, modes[address])],
                "unsafe GPIO startup")
        levels[port] |= 1 << pin
    return levels[A], levels[B]
