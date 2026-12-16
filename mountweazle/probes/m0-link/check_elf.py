"""Prepare and verify the M0-only link against the AT32F4 application layout."""

import re
import struct
import subprocess
import sys
from pathlib import Path


def prepare(stock, mixed):
    # Upstream places .data in flash immediately after .text. ARM EHABI
    # entries emitted by LLVM need their own preceding load addresses.
    layout = stock.read_text()
    anchor = ".data : AT (_etext)"
    if layout.count(anchor) != 1:
        raise ValueError("Stock linker layout changed; review the probe")
    sections = """.ARM.extab : { *(.ARM.extab*) } >FLASH
  .ARM.exidx : { *(.ARM.exidx*) } >FLASH
  .data : AT (ADDR(.ARM.exidx) + SIZEOF(.ARM.exidx))"""
    mixed.write_text(layout.replace(anchor, sections))


def tool(name, *args):
    return subprocess.check_output(["arm-none-eabi-" + name, *args], text=True)


def symbols(elf):
    return {name: int(address, 16) for address, name in re.findall(
        r"^([0-9a-f]+) \w (\S+)$", tool("nm", "--defined-only", elf), re.M)}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check(stock, mixed):
    before, after = symbols(stock), symbols(mixed)
    for name in ("vector_table", "_reset_flag", "_sdat", "_edat", "_sbss", "_ebss",
                 "_irq_stackbottom", "_irq_stacktop", "_thread_stackbottom", "_thread_stacktop"):
        require(before[name] == after[name], f"Static RAM or vector layout changed: {name}")
    require(after["vector_table"] == 0x08004000, "Application vector address changed")
    vectors = tool("objdump", "-s", "-j", ".text", "--start-address=0x08004000",
                   "--stop-address=0x08004008", mixed)
    words = re.search(r"^\s*8004000\s+([0-9a-f]{8} [0-9a-f]{8})", vectors, re.M)
    require(words and struct.unpack("<II", bytes.fromhex(words[1])) ==
            (after["_thread_stacktop"], after["EXC_reset"] | 1), "Invalid initial SP/reset vector")
    flash_end = after["_ldat"] + after["_edat"] - after["_sdat"]
    require(flash_end <= 0x08010000, "Application exceeds 48 KiB")
    require(not tool("nm", "--undefined-only", mixed).strip(), "Unresolved symbol")
    headers = tool("readelf", "-A", "-lW", mixed)
    require("Tag_CPU_arch: v7E-M" in headers and "Tag_THUMB_ISA_use: Thumb-2" in headers,
            "Unexpected ARM target attributes")
    loads = re.findall(r"^\s*LOAD\s+\S+\s+\S+\s+(0x\w+)\s+(0x\w+)", headers, re.M)
    written = sorted((int(start, 16), int(start, 16) + int(size, 16))
                     for start, size in loads if int(size, 16))
    require(len(written) == 2 and written[0][0] == after["vector_table"]
            and written[0][1] == written[1][0] == after["_ldat"]
            and written[1][1] == flash_end, "Unexpected or overlapping flash LOAD segments")
    require("Tag_ABI_VFP_args: VFP registers" not in headers, "Hard-float calling convention")
    require(re.search(r"GNU_STACK\s+[^\n]*\sRW\s", headers), "Unexpected stack permissions")
    unwind = tool("readelf", "--unwind", mixed)
    require("cantunwind" in unwind and "Compact model" not in unwind, "Review ARM unwind entries")
    # main and EXC_reset are aliases in upstream. Inspect actual call sites,
    # rather than assuming a symbol kept by the linker can run.
    disassembly = tool("objdump", "-d", mixed)
    def calls(caller, callee):
        body = re.search(rf"^{after[caller]:08x} <[^>]+>:\n((?:[^\n]+\n)+)", disassembly, re.M)
        return body and re.search(rf"\b(?:bl|b(?:\.w|\.n)?)\s+0*{after[callee]:x}\s+<", body[1])
    require(calls("EXC_reset", "__wrap_stm32_init"), "Startup bypasses the C fixture")
    require(calls("__wrap_stm32_init", "mw_m0_crc8_byte"), "Rust routine is unreachable")
    require(calls("__wrap_stm32_init", "stm32_init"), "Original initialization is unreachable")
    stock_end = before["_ldat"] + before["_edat"] - before["_sdat"]
    require(flash_end - stock_end <= 60, "M0 fixture exceeded its measured flash delta")
    print(f"Flash load {flash_end - after['vector_table']} bytes "
          f"(stock delta {flash_end - stock_end:+d}), SRAM layout identical")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--prepare"]:
        prepare(*map(Path, sys.argv[2:]))
    else:
        check(*map(Path, sys.argv[1:]))
