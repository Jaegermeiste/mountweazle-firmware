# SPDX-License-Identifier: MIT
"""Build two disposable stock ELFs with a flash-loaded IRQ19 journal window."""
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile

from size_layout import run

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
STREAM_BYTES = 128 * 1024
UPPER_BASE = 0x20000000 + 32 * 1024 + STREAM_BYTES
SRAM_END = 0x20000000 + 224 * 1024
STOCK = "e6396e9ca5fa8b58b8bfbb76805443cc215c339c"


def replace_once(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"unexpected pinned layout at {old!r}")
    return text.replace(old, new)


def window_script(stock):
    # Claim the specific input sections before the stock .text* wildcard.
    # Forward address expressions put the load image after stock .text.
    block = """
  .flags ORIGIN(RAM) (NOLOAD) : { _reset_flag = .; . += 4; } >RAM
  .window ALIGN(512) : AT (_eunwind) {
    _journal_start = .;
    KEEP(*(.journal_vectors))
    KEEP(*(.journal_window))
    *(.journal_constants)
    KEEP(*ep0_probe.o(.text.mw_ep0_*))
    *ep0_probe.o(.text* .rodata*)
    *(.text.IRQ_USB_HP .text.IRQ_19 .text.handle_dblbuf_rx_transfer*
      .text.handle_dblbuf_tx_transfer* .text.stuff_dblbuf_tx_packet*
      .text.clear_ctr*)
    . = ALIGN(4);
    _journal_end = .;
  } >RAM
  _journal_load = LOADADDR(.window);
"""
    flags = re.compile(r"  \.flags : \{[^}]+\} >RAM")
    if len(flags.findall(stock)) != 1:
        raise ValueError("missing stock reset flag reservation")
    script = flags.sub("", stock)
    script = replace_once(script, "  .text :", block + "  .text ORIGIN(FLASH) :")
    script = replace_once(script, ".data : AT (_etext)",
                          ".ARM.exidx : { *(.ARM.exidx*) _eunwind = .; } >FLASH\n"
                          "  .data : AT (LOADADDR(.window) + SIZEOF(.window))")
    return script + """
NOCROSSREFS_TO(.text .window)
ASSERT(LOADADDR(.data) + SIZEOF(.data) <= ORIGIN(FLASH) + LENGTH(FLASH),
       "flash load image outside application")
"""


def symbols(elf):
    return {name: int(addr, 16) for addr, name in re.findall(
        r"^(\w+) \w (\w+)$", run("arm-none-eabi-nm", "-n", elf), re.M)}


def compile_control(root, app, host):
    crate = REPO / "mountweazle/crates/core"
    target = [] if host else ["--target", "thumbv7em-none-eabi"]
    cargo_out = root / "cargo"
    run("cargo", "build", "--frozen", "--release", "--target-dir", cargo_out,
        *target, cwd=crate)
    lib = cargo_out if host else cargo_out / target[1]
    args = ["rustc", "--edition=2024", "--extern",
            f"mountweazle_core={lib}/release/libmountweazle_core.rlib",
            HERE / "ep0.rs"]
    if host:
        test = root / "ep0-tests"
        run(*args, "--test", "-o", test, cwd=crate)
        print(run(test))
    run(*args, *target, "--crate-type=lib", "--emit=obj", "-Copt-level=s",
            "-Cpanic=abort", "-Coverflow-checks=no", "-o", app / "ep0_probe.o", cwd=crate)
    if host:
        harness = root / "adapter-test"
        run("cc", "-std=c99", "-Wall", "-Wextra", "-Werror", HERE / "adapter.c",
            HERE / "adapter_test.c", HERE / "pma_ep0.c", app / "ep0_probe.o", "-o", harness)
        run(harness)
        print("mixed C/Rust synthetic reset and late-idle test passed")


def measure_services(root, app, make, profile):
    # Retain operational paths without inventing an MCU flash backend or
    # enabling a new personality. Reserve simultaneous state in the same ELF.
    crate = REPO / "mountweazle/crates/core"
    lib = root / "cargo/thumbv7em-none-eabi/release/libmountweazle_core.rlib"
    footprint = HERE.parent / "diagnostic-volume/footprint.rs"
    archive = app / "footprint.a"
    run("rustc", "--edition=2024", "--target", "thumbv7em-none-eabi",
        "--crate-type=staticlib", "-Copt-level=s", "-Cpanic=abort", footprint,
        "--extern", f"mountweazle_core={lib}", "-o", archive, cwd=crate)
    roots = ("journal", "diagnostics", "mount", "settings", "transport", "layout", "submission", "arena", "completion")
    flags = ",".join("-u,mw_measure_" + name for name in roots)
    extra = make.copy()
    extra[extra.index("window.elf")] = "services.elf"
    extra[-1] += f" -Wl,{flags},-u,mw_ep0_storage,-u,mw_upper_probe,-u,mw_upper_begin,-u,mw_upper_event {archive}"
    script = (app / "window.ld").read_text()
    script = replace_once(script, "MEMORY\n{", f"MEMORY\n{{\n  UPPER (rw) : ORIGIN = {UPPER_BASE:#x}, LENGTH = {SRAM_END - UPPER_BASE}")
    script = replace_once(script, "  /DISCARD/", """
  .upper (NOLOAD) : {
    mw_upper_start = .;
    . += LENGTH(UPPER);
    mw_upper_end = .;
  } >UPPER
  /DISCARD/""")
    # Sizes are exported from the exact target Rust compilation.
    sizes = run("arm-none-eabi-nm", "-S", "--defined-only", archive)
    reservations = [int(size,16) for size in re.findall(
        r"^\w+ (\w+) R mw_size_(?:pools|fat|storage|volume|port|bot|layout|async)$", sizes, re.M)]
    if len(reservations) != 8:
        raise ValueError("missing target storage sizes")
    upper = int(re.search(r"^\w+ (\w+) R mw_size_upper$", sizes, re.M)[1], 16)
    if upper != 8192:
        raise ValueError("unexpected upper storage size")
    accounted = sum(reservations)  # bank and journal page live in upper SRAM
    (app / "services.ld").write_text(replace_once(script, "    _ebss = .;",
        f"    . = ALIGN(8); . += {accounted}; . = ALIGN(8); _ebss = .;"))
    extra[-1] += " -Wl,-Map=services.map"
    first = subprocess.run(extra, cwd=app, text=True, capture_output=True)
    if first.returncode:
        if "flash load image outside application" not in first.stderr:
            raise RuntimeError(first.stderr)
        listing = (app / "services.map").read_text()
        def address(symbol):
            return int(re.search(r"^\s*(0x[0-9a-f]+)\s+" + symbol + " =", listing, re.M)[1], 16)
        flash = address("_ldat") + address("_edat") - address("_sdat") - 0x08004000
        print(f"{profile} ordinary release dependency: guarded link rejected {flash} / 49152 B")
    # Optimize the transitive library too. Preserve all operational roots,
    # the stock code, the physical update guard and the SRAM reservation.
    opt = root / "sized-core"
    run("env", "CARGO_PROFILE_RELEASE_OPT_LEVEL=z", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1",
        "RUSTFLAGS=-Cembed-bitcode=yes -Cpanic=abort", "cargo", "build", "--frozen",
        "--target", "thumbv7em-none-eabi", "--release", "--target-dir", opt, cwd=crate)
    run("rustc", "--edition=2024", "--target", "thumbv7em-none-eabi", "--crate-type=staticlib",
        "-Copt-level=z", "-Clto=fat", "-Ccodegen-units=1", "-Cpanic=abort", footprint,
        "--extern", f"mountweazle_core={opt}/thumbv7em-none-eabi/release/libmountweazle_core.rlib",
        "-o", archive, cwd=crate)
    # Force Make to relink after replacing its external archive.
    (app / "services.ld").touch()
    tuned = subprocess.run(extra, cwd=app, text=True, capture_output=True)
    if tuned.returncode:
        raise RuntimeError(tuned.stderr + (app / "services.map").read_text()[-200:])
    measured = symbols(app / "services.elf")
    assert all("mw_measure_" + name in measured for name in roots)
    assert 0x20000000 <= measured["mw_ep0_storage"] < measured["_ebss"]
    assert measured["mw_upper_start"] == UPPER_BASE
    assert measured["mw_upper_end"] == SRAM_END
    assert "mw_upper_probe" in measured and "mw_upper_init" in measured
    assert "mw_upper_begin" in measured and "mw_upper_event" in measured
    assert measured["u_buf"] == measured["_ebss"]
    assert measured["u_buf"] + STREAM_BYTES <= UPPER_BASE
    end = measured["_ldat"] + measured["_edat"] - measured["_sdat"]
    print(f"{profile} retained services: flash {end-0x08004000} / 49152; "
          f"SRAM {measured['u_buf']-0x20000000} / 32768; "
          f"lower state {accounted}; upper storage {upper}; flash headroom {0x08010000-end}")


def build(root, profile):
    run("make", "-s", "-j4", profile + "-at32f4", cwd=root)
    app = root / "out/at32f4" / profile / "greaseweazle"
    compile_control(root, app, host=False)
    baseline = symbols(app / "target.elf")
    (app / "window.ld").write_text(window_script((app / "target.ld").read_text()))
    make = ["make", "-s", "-f", str(root / "Rules.mk"), "window.elf",
            f"ROOT={root}", "mcu=at32f4", "at32f4=y", f"{profile}=y",
            "greaseweazle=y", "FW_MAJOR=1", "FW_MINOR=8",
            "LDFLAGS-y=-Wl,--fatal-warnings,-z,noexecstack,-z,max-page-size=4096"]
    main = root / "src/main.c"
    original = main.read_text()
    hooked = replace_once(original, "    canary_init();",
                          "    journal_copy_window();\n    canary_init();")
    main.write_text("void journal_copy_window(void);\n" + hooked)
    mk = root / "src/Makefile"
    stock_rules = mk.read_text()
    mk.write_text(stock_rules + "\nOBJS += window.o ep0_probe.o adapter.o pma_ep0.o\n")
    try:
        run(*make, cwd=app)
        values = symbols(app / "window.elf")
        headers = run("arm-none-eabi-readelf", "-lW", app / "window.elf")
        ranges = sorted((int(base, 16), int(base, 16) + int(size, 16))
                        for base, size in re.findall(
                            r"^\s*LOAD\s+\S+\s+\S+\s+(0x\w+)\s+(0x\w+)", headers, re.M)
                        if int(size, 16))
        assert ranges[0][0] == baseline["vector_table"] and ranges[-1][1] <= 0x08010000
        assert all(a[1] <= b[0] for a, b in zip(ranges, ranges[1:]))
        start, end = values["_journal_start"], values["_journal_end"]
        assert start % 512 == 0 and start == values["journal_vectors"]
        assert all(start <= values[name] < end for name in
                   ("IRQ_19", "journal_poll_default_ep0", "mw_ep0_poll_registers", "mw_window_step", "journal_poll_busy", "unexpected_vector", "mw_ep0_reset", "mw_ep0_setup",
                    "mw_ep0_tx_len", "mw_ep0_tx_byte", "mw_ep0_in_complete", "mw_ep0_status_out"))
        assert baseline["vector_table"] == values["vector_table"] == 0x08004000
        assert values["_journal_load"] >= values["_etext"]
        assert values["_ldat"] == values["_journal_load"] + end - start
        run("arm-none-eabi-objcopy", "--dump-section", ".window=window.bin",
            "window.elf", cwd=app)
        blob = (app / "window.bin").read_bytes()
        vectors = struct.unpack_from("<84I", blob)
        assert vectors[0] == values["_irq_stacktop"]
        assert vectors[35] == values["IRQ_19"] | 1
        assert all(ptr == values["unexpected_vector"] | 1
                   for index, ptr in enumerate(vectors) if index not in (0, 35))
        # The pinned code has no computed dispatch. Reject newly introduced
        # indirect calls/jumps; simple function returns are allowed.
        listing = run("arm-none-eabi-objdump", "-d", "-j", ".window", app / "window.elf")
        for line in listing.splitlines():
            if re.search(r"\b(blx|tbb|tbh)\b|\bbx\s+(?!lr\b)\w+|"
                         r"\b(?:ldr|mov)(?:\.w)?\s+pc,", line):
                raise ValueError("review indirect control transfer: " + line)
        for offset in range(0, len(blob) - 3, 4):
            word, = struct.unpack_from("<I", blob, offset)
            if 0x08000000 <= word < 0x08040000:
                raise ValueError(f"possible bank-1 address at window offset {offset}")
        for name in ("_reset_flag", "_irq_stacktop", "u_buf"):
            assert 0x20000000 <= values[name] < 0x20008000
        def flash_end(table):
            return table["_ldat"] + table["_edat"] - table["_sdat"]

        print(f"{profile}: window={end-start} B at {start:#x}, "
              f"load={values['_journal_load']:#x}, "
              f"static SRAM={values['u_buf']-0x20000000} B "
              f"(+{values['u_buf']-baseline['u_buf']}), "
              f"flash delta={flash_end(values)-flash_end(baseline)} B")
        floppy = root / "src/floppy.c"
        stock_floppy = floppy.read_text()
        compile_floppy = make.copy()
        compile_floppy[compile_floppy.index("window.elf")] = "floppy.o"
        guarded = replace_once(stock_floppy, "void floppy_process(void)\n{\n    int len;",
            (HERE / "upper.h").read_text() + "\nstatic struct upper_gate upper_gate;\n"
            "void floppy_process(void)\n{\n    int len;\n    if (upper_gate.held) return;")
        try:
            floppy.write_text(guarded + "\n" + (HERE / "upper.c").read_text())
            run(*compile_floppy, cwd=app)
            measure_services(root, app, make, profile)
        finally:
            floppy.write_text(stock_floppy)
            run(*compile_floppy, cwd=app)
        # Demonstrate that the stock foreground USB dispatch cannot be called
        # safely from this selection. Match the reason, not just a failed link.
        source = root / "src/window.c"
        clean = source.read_text()
        try:
            for bad_edge, target in (
                ("void bad_call(void) { usb_process(); }", "usb_process"),
                ("unsigned char bad_read(void) { "
                 "return device_descriptor[0]; }", "device_descriptor"),
            ):
                source.write_text(clean + "\nextern const unsigned char device_descriptor[];\nWINDOW " + bad_edge + "\n")
                failed = subprocess.run(make, cwd=app, text=True, capture_output=True)
                if not failed.returncode or not re.search(
                        r"prohibited cross reference.*" + target, failed.stderr):
                    raise RuntimeError("unexpected negative control: " + failed.stderr)
                print(f"{profile}: cross-reference to {target} rejected")

            source.write_text(clean)
            script = app / "window.ld"
            script.write_text(replace_once(script.read_text(), "*(.text.IRQ_USB_HP",
                                           "*(.text.usbd_process .text.IRQ_USB_HP"))
            failed = subprocess.run(make, cwd=app, text=True, capture_output=True)
            edges = sorted(set(re.findall(r"prohibited cross reference from .*? to `([^`']+)'",
                                          failed.stderr)))
            if not failed.returncode or not edges:
                raise RuntimeError("unexpected foreground link: " + failed.stderr)
            print(f"{profile}: foreground flash dependencies: " + ", ".join(edges))
        finally:
            source.write_text(clean)
    finally:
        main.write_text(original)
        mk.write_text(stock_rules)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        archive = root / "stock.tar"
        run("git", "archive", "-o", archive, STOCK, "--", "Makefile",
            "Rules.mk", "scripts", "inc", "src", cwd=REPO)
        run("tar", "-xf", archive, cwd=root)
        for name in ("window.c", "adapter.c", "adapter.h", "pma_ep0.c"):
            shutil.copyfile(HERE / name, root / "src" / name)
        run("cc", "-std=c99", "-Wall", "-Wextra", "-Werror", HERE / "upper_test.c",
            "-o", root / "upper-test")
        run(root / "upper-test")
        run("cc", "-std=c99", "-Wall", "-Wextra", "-Werror", "-no-pie",
            f"-Wl,--defsym=mw_upper_start={UPPER_BASE:#x},--defsym=mw_upper_end={SRAM_END:#x}",
            HERE / "upper_adapter_test.c", "-o", root / "upper-adapter")
        run(root / "upper-adapter")
        compile_control(root, root, host=True)
        for profile in ("prod", "debug"):
            build(root, profile)
