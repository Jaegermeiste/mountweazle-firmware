# SPDX-License-Identifier: MIT
"""Replay the same two-LUN fixtures on isolated Cortex-M4 Thumb code."""
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

from unicorn import Uc, UcError, UC_ARCH_ARM, UC_MODE_MCLASS, UC_MODE_THUMB, UC_PROT_EXEC, UC_PROT_READ, UC_PROT_WRITE, UC_HOOK_MEM_READ
from unicorn.arm_const import UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_R0, UC_ARM_REG_SP, UC_CPU_ARM_CORTEX_M4

HERE = Path(__file__).resolve().parent
PROBES = HERE.parents[1] / "probes"
CRATE = HERE.parents[1] / "crates" / "drive-sim"
TARGET = "thumbv7em-none-eabi"
START = 0x08000000
CODE = 128 * 1024
RETURN = START + CODE - 4
STACK = 0x20000000
SIZE = 32 * 1024
WORKSPACES = 0x20010000


def build(directory, usb=False, private=False):
    # Embedded panic paths must not change measured size between checkouts.
    remap = f"--remap-path-prefix={CRATE.parents[2]}=/mw"
    env = dict(os.environ, CARGO_TARGET_DIR=str(directory),
               CARGO_ENCODED_RUSTFLAGS="\x1f".join(["-Cpanic=abort", "-Dwarnings", remap]))
    cargo = ["cargo", "build", "--frozen", "--release", "--target", TARGET]
    if usb:
        # Build the target core once and link the scheduler to that same
        # instance. Keep the host simulator's dependency inventory unchanged.
        subprocess.run([*cargo, "--features", "at32f403a"], check=True,
                       cwd=CRATE.parent / "core", env=env)
    else:
        subprocess.run(cargo, check=True, cwd=CRATE, env=env)
    lib = directory / TARGET / "release"
    core, = lib.rglob("libmountweazle_core-*.rlib")
    common = [
        "rustc", remap, "--edition=2024", "--target", TARGET, "-Cpanic=abort", "-Copt-level=s",
        "-Dwarnings", "-L", f"dependency={core.parent}", "--extern", f"mountweazle_core={core}",
    ]
    drive = lib / "libmountweazle_drive_sim.rlib"
    if usb:
        crc, = lib.rglob("libat32_crc-*.rlib")
        common.extend(["-L", f"dependency={crc.parent}"])
        subprocess.run([*common, "--crate-type=rlib", "--crate-name=mountweazle_drive_sim",
                        "src/lib.rs", "-o", str(drive)], check=True, cwd=CRATE)
    common.extend(["--extern", f"mountweazle_drive_sim={drive}"])
    extra = []
    if usb:
        source = PROBES / "usb-pma"
        obj = directory / "copy.o"
        subprocess.run(["arm-none-eabi-gcc", "-mcpu=cortex-m4", "-mthumb", "-Os", "-ffreestanding",
                        "-ffunction-sections", "-Wall", "-Wextra", "-Werror", "-c",
                        str(source / "bulk_copy.c"), "-o", str(obj)], check=True)
        adapter = directory / "libscheduled_usb.rlib"
        subprocess.run([*common, "--crate-type=rlib", "--cfg", "split_probe", "--cfg", "split_scheduled",
                        str(source / "scheduled_usb.rs"), "-o", str(adapter)], check=True, cwd=CRATE)
        extra = ["-C", f"link-arg={obj}", "--extern", f"scheduled_usb={adapter}"]
    elf = directory / "matrix.elf"
    roots = ["-C", "link-arg=--undefined=usb_sizes"] if usb else []
    subprocess.run([*common, "-C", f"link-arg=-T{HERE / 'matrix.ld'}", *roots, *extra,
                    str(HERE / ("usb.rs" if usb else "matrix.rs")), "-o", str(elf)], check=True, cwd=CRATE)
    binary = directory / "matrix.bin"
    subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", str(elf), str(binary)], check=True)
    symbols = subprocess.check_output(["arm-none-eabi-nm", str(elf)], text=True)
    entry, = (int(row.split()[0], 16) for row in symbols.splitlines() if row.endswith(" T matrix_entry"))
    image = binary.read_bytes()
    if usb:
        table, = (int(row.split()[0], 16) for row in symbols.splitlines() if row.endswith(" usb_sizes"))
        engine, scheduled, sector, workspace = struct.unpack_from("<4I", image, table - START)
        print(f"Thumb state: engine {engine}, scheduled {scheduled}, sector {sector}, workspace {workspace} bytes")
        # The vector and reset entry exist only in the emulator link.
        from irq_replay import load_elf, verify
        from board_replay import run as run_board
        sys.path.insert(0, str(PROBES / "usb-pma"))
        sys.path.insert(0, str(PROBES / "drive-sampling"))
        sys.path.insert(0, str(HERE.parents[2] / "docs/mountweazle/engineering"))
        import sram_replay

        def link(name, *flags):
            defines = ["-DMW_TIMED_SRAM"] if flags else []
            libs = extra
            if private and flags:
                defines.append("-DMW_PRIVATE_SRAM=0x12090001u")
                gated = directory / "libprivate_usb.rlib"
                subprocess.run([*common, "--crate-type=rlib", "--cfg", "split_probe", "--cfg", "split_scheduled",
                                "--cfg", "mw_private_sram", str(source / "scheduled_usb.rs"), "-o", str(gated)],
                               check=True, cwd=CRATE)
                libs = ["-C", f"link-arg={obj}", "--extern", f"scheduled_usb={gated}"]
            objects = []
            for path in (PROBES / "drive-sampling" / "reset_clock.c", HERE / "board.c", HERE / "board.S"):
                target = directory / (path.name + ".o")
                subprocess.run(["arm-none-eabi-gcc", "-mcpu=cortex-m4", "-mthumb", "-Os",
                                "-ffreestanding", "-ffunction-sections", "-DMW_RESET_REPLAY", *defines,
                                "-Wall", "-Wextra", "-Werror", "-c", str(path), "-o", str(target)], check=True)
                objects.extend(["-C", f"link-arg={target}"])

            elf = directory / name
            subprocess.run([*common, *flags,
                            "-C", f"link-arg=-T{HERE / 'irq.ld'}", *libs, *objects,
                            str(HERE / "irq.rs"), "-o", str(elf)], check=True, cwd=CRATE)
            return elf

        run_board(*verify(link("irq.elf")))
        sram_replay.run(*load_elf(link("sram.elf", "-C", "link-arg=--defsym=mw_ram=1")), private=private)
    return image, entry


def replay(image, entry, usb=False):
    cpu = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
    cpu.ctl_set_cpu_model(UC_CPU_ARM_CORTEX_M4)
    cpu.mem_map(START, CODE, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(START, image)
    cpu.mem_map(STACK, SIZE, UC_PROT_READ | UC_PROT_WRITE)
    if usb:
        sys.path.insert(0, str(PROBES / "journal-sram"))
        import emulate_crc
        cpu.mem_map(emulate_crc.AHB & ~4095, 4096, UC_PROT_READ | UC_PROT_WRITE)
        emulate_crc.install(cpu)
        results = 0

        def consumed(*_):
            nonlocal results
            results += 1

        cpu.hook_add(UC_HOOK_MEM_READ, consumed, begin=emulate_crc.BASE, end=emulate_crc.BASE)
        cpu.mem_map(WORKSPACES, 32 * 1024, UC_PROT_READ | UC_PROT_WRITE)
    cpu.mem_write(STACK, bytes([0xa5]) * SIZE)
    cpu.reg_write(UC_ARM_REG_SP, STACK + SIZE)
    cpu.reg_write(UC_ARM_REG_LR, RETURN | 1)
    try:
        cpu.emu_start(entry | 1, RETURN, timeout=15_000_000, count=50_000_000)
    except UcError as error:
        raise RuntimeError(f"Thumb stop, R0={cpu.reg_read(UC_ARM_REG_R0)}") from error
    if cpu.reg_read(UC_ARM_REG_PC) != RETURN or cpu.reg_read(UC_ARM_REG_SP) != STACK + SIZE:
        raise RuntimeError("matrix did not return with the initial stack pointer")
    if cpu.reg_read(UC_ARM_REG_R0) != (42 << 16) | 38:
        raise RuntimeError("unexpected SCSI/UFI case counts")
    if usb:
        if not results or any(cpu.mem_read(emulate_crc.AHB, 4)):
            raise RuntimeError("CRC unused or left enabled")
        print(f"AT32 CRC results: {results}")
    untouched = next(i for i, byte in enumerate(cpu.mem_read(STACK, SIZE)) if byte != 0xa5)
    if untouched < 1024:
        raise RuntimeError("fixture stack guard breached")
    print(f"Thumb {'USB' if usb else 'matrix'}: 42 SCSI, 38 UFI, {len(image)} image bytes, {SIZE - untouched} fixture stack bytes")


if __name__ == "__main__":
    identity = os.environ.get("MW_PRIVATE_SRAM")
    if identity not in (None, "1209:0001"):
        raise SystemExit("unrecognized private replay identity")
    # Private builds are ephemeral and outside the source and release trees.
    with tempfile.TemporaryDirectory(dir="/tmp" if identity else None) as path:
        replay(*build(Path(path)))
        replay(*build(Path(path) / "scheduled", usb=True, private=bool(identity)), usb=True)
