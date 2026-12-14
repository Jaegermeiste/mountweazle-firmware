# SPDX-License-Identifier: MIT
"""Relink a disposable stock build to measure SRAM placement. No device access."""
from pathlib import Path
import re
import subprocess
import tempfile


def run(*args, cwd=None):
    return subprocess.check_output(args, cwd=cwd, text=True)


def sizing_script(stock):
    start = stock.index("  .flags :")
    end = stock.index("  .data :", start)
    flags = stock[start:end].replace(".flags :", ".flags (NOLOAD) :")
    script = stock[:start] + stock[end:]
    for original, replacement in [
        ("  .text :", flags + "  .text ALIGN(512) :"),
        ("} >FLASH", "} >RAM"),
        (" : AT (_etext)", " :"),
    ]:
        if script.count(original) != 1:
            raise ValueError(f"unexpected linker layout at {original}")
        script = script.replace(original, replacement)
    return script


def measure(root, level):
    run("make", "-s", "-j4", f"{level}-at32f4", cwd=root)
    app = root / "out" / "at32f4" / level / "greaseweazle"
    (app / "sizing.ld").write_text(sizing_script((app / "target.ld").read_text()))
    run("make", "-s", "-f", root / "Rules.mk", "sizing.elf", f"ROOT={root}",
        "mcu=at32f4", "at32f4=y", f"{level}=y", "greaseweazle=y", "FW_MAJOR=1",
        "FW_MINOR=8", "LDFLAGS-y=-Wl,--fatal-warnings,-z,noexecstack,-z,max-page-size=4096",
        cwd=app)
    symbols = {}
    for elf in ["target.elf", "sizing.elf"]:
        listing = run("arm-none-eabi-nm", "-n", app / elf)
        symbols[elf] = {name: int(address, 16) for address, name in
                        re.findall(r"^([0-9a-fA-F]+) \w (\w+)$", listing, re.M)}
    for name in ["vector_table", "IRQ_19", "usb_process", "fpec_page_erase"]:
        old, new = (table[name] for table in symbols.values())
        if not (0x08004000 <= old < 0x08010000 and 0x20000000 <= new < 0x20008000):
            raise ValueError(f"{name}: unexpected target or experimental placement")
        print(f"{level} {name}: {old:#010x} -> {new:#010x}")
    print(f"{level} headroom to end of 32 KiB linker window before dynamic buffers: "
          f"{0x20008000 - symbols['sizing.elf']['u_buf']} bytes")


if __name__ == "__main__":
    repo = Path(__file__).resolve().parents[3]
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        archive = root / "stock.tar"
        run("git", "archive", "-o", archive, "e6396e9ca5fa8b58b8bfbb76805443cc215c339c",
            "--", "Makefile", "Rules.mk", "scripts", "inc", "src", cwd=repo)
        run("tar", "-xf", archive, cwd=root)
        for level in ["prod", "debug"]:
            measure(root, level)
