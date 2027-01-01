# SPDX-License-Identifier: MIT
"""Replay the same two-LUN fixtures on isolated Cortex-M4 Thumb code."""
import os
from pathlib import Path
import subprocess
import tempfile

from unicorn import Uc, UC_ARCH_ARM, UC_MODE_MCLASS, UC_MODE_THUMB, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE
from unicorn.arm_const import UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_R0, UC_ARM_REG_SP, UC_CPU_ARM_CORTEX_M4

HERE = Path(__file__).resolve().parent
CRATE = HERE.parents[1] / "crates" / "drive-sim"
TARGET = "thumbv7em-none-eabi"
START = 0x08000000
CODE = 128 * 1024
RETURN = START + CODE - 4
STACK = 0x20000000
SIZE = 32 * 1024


def build(directory):
    # Embedded panic paths must not change measured size between checkouts.
    remap = f"--remap-path-prefix={CRATE.parents[2]}=/mw"
    env = dict(os.environ, CARGO_TARGET_DIR=str(directory),
               CARGO_ENCODED_RUSTFLAGS="\x1f".join(["-Cpanic=abort", "-Dwarnings", remap]))
    subprocess.run(["cargo", "build", "--frozen", "--release", "--target", TARGET],
                   check=True, cwd=CRATE, env=env)
    lib = directory / TARGET / "release"
    core, = lib.rglob("libmountweazle_core-*.rlib")
    elf = directory / "matrix.elf"
    subprocess.run([
        "rustc", remap, "--edition=2024", "--target", TARGET, "-Cpanic=abort", "-Copt-level=s",
        "-Dwarnings", "-L", f"dependency={core.parent}",
        "--extern", f"mountweazle_core={core}",
        "--extern", f"mountweazle_drive_sim={lib / 'libmountweazle_drive_sim.rlib'}",
        "-C", f"link-arg=-T{HERE / 'matrix.ld'}", str(HERE / "matrix.rs"), "-o", str(elf)
    ], check=True, cwd=CRATE)
    binary = directory / "matrix.bin"
    subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", str(elf), str(binary)], check=True)
    symbols = subprocess.check_output(["arm-none-eabi-nm", str(elf)], text=True)
    entry, = (int(row.split()[0], 16) for row in symbols.splitlines() if row.endswith(" T matrix_entry"))
    return binary.read_bytes(), entry


def replay(image, entry):
    cpu = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
    cpu.ctl_set_cpu_model(UC_CPU_ARM_CORTEX_M4)
    cpu.mem_map(START, CODE, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(START, image)
    cpu.mem_map(STACK, SIZE, UC_PROT_READ | UC_PROT_WRITE)
    cpu.mem_write(STACK, bytes([0xa5]) * SIZE)
    cpu.reg_write(UC_ARM_REG_SP, STACK + SIZE)
    cpu.reg_write(UC_ARM_REG_LR, RETURN | 1)
    cpu.emu_start(entry | 1, RETURN, timeout=15_000_000, count=50_000_000)
    if cpu.reg_read(UC_ARM_REG_PC) != RETURN or cpu.reg_read(UC_ARM_REG_SP) != STACK + SIZE:
        raise RuntimeError("matrix did not return with the initial stack pointer")
    if cpu.reg_read(UC_ARM_REG_R0) != (42 << 16) | 38:
        raise RuntimeError("unexpected SCSI/UFI case counts")
    untouched = next(i for i, byte in enumerate(cpu.mem_read(STACK, SIZE)) if byte != 0xa5)
    if untouched < 1024:
        raise RuntimeError("fixture stack guard breached")
    print(f"Thumb matrix: 42 SCSI, 38 UFI, {len(image)} image bytes, {SIZE - untouched} fixture stack bytes")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as path:
        replay(*build(Path(path)))
