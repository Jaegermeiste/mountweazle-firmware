# SPDX-License-Identifier: MIT
"""Profile a local M2 simulation checkout without linking or running firmware."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import tempfile

import unicorn as uc
from unicorn import arm_const as arm

from profile_trace import Symbols, paired

TARGET = "thumbv7em-none-eabi"
BASE, RAM, SIZE = 0x10000, 0x20000000, 128 * 1024
STACK_WINDOW = 4096
LIMIT = 500_000
CASES = (("geometry", 39, 78), ("geometry", 40, 0xffffffff),
         ("motion", 0, 1), ("motion", 1, 1))


def exercise(folder, build, image, listing, access):
    symbols = Symbols(listing)
    entries = {name: address for address, (_, name) in symbols.functions.items()}
    for operation, argument, expected in CASES:
        entry = entries["profile_" + operation]

        def replay(sample):
            cpu = uc.Uc(uc.UC_ARCH_ARM, uc.UC_MODE_THUMB | uc.UC_MODE_MCLASS)
            cpu.ctl_set_cpu_model(arm.UC_CPU_ARM_CORTEX_M4)
            cpu.mem_map(BASE, SIZE, uc.UC_PROT_READ | uc.UC_PROT_EXEC)
            cpu.mem_write(BASE, image)
            cpu.mem_map(RAM, SIZE, uc.UC_PROT_READ | uc.UC_PROT_WRITE)
            stop = BASE + SIZE - 4
            cpu.reg_write(arm.UC_ARM_REG_SP, RAM + SIZE)
            cpu.reg_write(arm.UC_ARM_REG_LR, stop | 1)
            cpu.reg_write(arm.UC_ARM_REG_R0, argument)
            # Stack reads changed the terminal xPSR on Unicorn 2.1.4.
            regions = () if access == "off" else (("stack", RAM + SIZE - STACK_WINDOW, STACK_WINDOW),)
            sample.execute(cpu, entry, stop, LIMIT, regions, access=access if regions else "both")
            if sample.pc != stop or cpu.reg_read(arm.UC_ARM_REG_SP) != RAM + SIZE:
                raise RuntimeError("incomplete drive workload")
            if cpu.reg_read(arm.UC_ARM_REG_R0) != expected:
                raise RuntimeError("unexpected drive result")
            sample.finish(cpu, b"", ())

        name = f"{operation}-{argument}"
        row = paired(folder, build, name, symbols, replay)
        print(build, name, row["status"], row["instructions"], "instructions")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checkout", type=Path, help="trusted M2 worktree")
    parser.add_argument("output", type=Path)
    parser.add_argument("--stack-access", choices=("off", "write", "read", "both"), default="write",
                        help="read and both are diagnostic controls and may fail parity")
    args = parser.parse_args()
    crate = args.checkout.resolve() / "mountweazle/crates/drive-sim"
    source = Path(__file__).with_suffix(".rs").resolve()
    output = args.output.resolve()
    output.mkdir(exist_ok=True, parents=True)
    if any(output.glob("*.json")):
        parser.error("choose an empty report directory to avoid mixing partial and complete runs")

    def identify(*command):
        return subprocess.check_output(command, cwd=crate, text=True).strip()

    meta = dict(revision=identify("git", "rev-parse", "HEAD"),
                dirty=bool(identify("git", "status", "--porcelain")),
                toolchain=identify("rustc", "--version"), unicorn=uc.__version__,
                workload=sha256(source.read_bytes() + source.with_suffix(".py").read_bytes()
                                + source.with_name("profile_trace.py").read_bytes()).hexdigest(),
                target=TARGET, stack_access=args.stack_access, images={}, complete=False)
    manifest = output / "manifest.json"
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        script = root / "probe.ld"
        script.write_text(f"""ENTRY(profile_motion)
SECTIONS {{
 . = {BASE};
 .text : {{ KEEP(*(.text.profile_*)) *(.text*) }}
 .rodata : {{ *(.rodata*) }}
 .data : {{ *(.data*) *(.bss*) }}
 ASSERT(SIZEOF(.data) == 0, "unexpected static state")
 /DISCARD/ : {{ *(.ARM.exidx*) *(.ARM.extab*) }}
}}""")
        for build in ("release", "debug"):
            opt = ["--release"] if build == "release" else []
            subprocess.run(["cargo", "build", "--frozen", "--target", TARGET,
                            "--target-dir", root, *opt], cwd=crate, check=True)
            libs = root / TARGET / build
            core, = libs.rglob("libmountweazle_core-*.rlib")
            elf, binary = root / "drive.elf", root / "drive.bin"
            subprocess.run(["rustc", "--edition=2024", "--target", TARGET, "-Dwarnings",
                            "-Cpanic=abort", "-Copt-level=" + ("s" if opt else "0"),
                            "-Clink-arg=-T" + str(script), "-L", f"dependency={core.parent}",
                            "--extern", f"mountweazle_drive_sim={libs / 'libmountweazle_drive_sim.rlib'}",
                            source, "-o", elf], cwd=crate, check=True)
            subprocess.run(["arm-none-eabi-objcopy", "-O", "binary", elf, binary], check=True)
            listing = subprocess.check_output(["arm-none-eabi-nm", "-nSC", elf], text=True)
            image = binary.read_bytes()
            if len(image) >= SIZE - 4:
                raise ValueError("drive image overlaps the synthetic stop address")
            meta["images"][build] = sha256(image).hexdigest()
            manifest.write_text(json.dumps(meta, indent=2) + "\n")
            exercise(output, build, image, listing, args.stack_access)
    meta["complete"] = True
    manifest.write_text(json.dumps(meta, indent=2) + "\n")


if __name__ == "__main__":
    main()
