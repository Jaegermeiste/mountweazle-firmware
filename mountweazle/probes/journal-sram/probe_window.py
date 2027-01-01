# SPDX-License-Identifier: MIT
"""Build two disposable stock ELFs with a flash-loaded IRQ19 journal window."""
import argparse
from contextlib import nullcontext
import json
from pathlib import Path
import re
import shutil
import struct
import subprocess
import tempfile

from size_layout import run

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
KIB = 1024
FLASH_BASE = 0x08000000
FLASH_END = FLASH_BASE + 256 * KIB  # Installed AT32F403ACCT7
QUEUE_COMPARISONS = ("mw_size_one_more", "mw_size_two_more", "mw_size_double_depth")
APP_BASE = FLASH_BASE + 16 * KIB
APP_BYTES = 48 * KIB
APP_END = APP_BASE + APP_BYTES
GROWTH_BYTES = 128 * KIB  # Approved envelope, isolated comparison only
SRAM_BASE = 0x20000000
STATIC_BYTES = 32 * KIB
STATIC_END = SRAM_BASE + STATIC_BYTES
STREAM_BYTES = 128 * KIB
UPPER_BASE = STATIC_END + STREAM_BYTES
EXTENDED_SRAM_KIB = 224
SRAM_END = SRAM_BASE + EXTENDED_SRAM_KIB * KIB
UPPER_STORAGE_BYTES = 8 * KIB
PMA = HERE.parent / "usb-pma"
STOCK = "e6396e9ca5fa8b58b8bfbb76805443cc215c339c"


def replace_once(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"unexpected pinned layout at {old!r}")
    return text.replace(old, new)


def window_script(stock):
    # Claim the specific input sections before the stock .text* wildcard.
    # Forward address expressions put the load image after stock .text.
    block = """
  .flags ORIGIN(RAM) (NOLOAD) : { _reset_flag = .; . += 4; } >RAM :flag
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
  } >RAM :window
  _journal_load = LOADADDR(.window);
"""
    flags = re.compile(r"  \.flags : \{[^}]+\} >RAM")
    if len(flags.findall(stock)) != 1:
        raise ValueError("missing stock reset flag reservation")
    # Give each discontinuous region its own segment. In particular the
    # copied code and mutable state are adjacent in both VMA and LMA.
    # Let ld derive permissions from sections, so an RWX regression fails.
    script = replace_once(flags.sub("", stock), "SECTIONS", """PHDRS
{
  flash PT_LOAD;
  flag PT_LOAD;
  window PT_LOAD;
  state PT_LOAD;
}
SECTIONS""")
    script = replace_once(script, "  } >FLASH", "  } >FLASH :flash")
    script = script.replace("  } >RAM", "  } >RAM :state")
    script = replace_once(script, "  .text :", block + "  .text ORIGIN(FLASH) :")
    script = replace_once(script, ".data : AT (_etext)",
                          ".ARM.exidx : { *(.ARM.exidx*) _eunwind = .; } >FLASH\n"
                          "  .data : AT (LOADADDR(.window) + SIZEOF(.window))")
    return script + """
NOCROSSREFS_TO(.text .window)
ASSERT(LOADADDR(.data) + SIZEOF(.data) <= ORIGIN(FLASH) + LENGTH(FLASH),
       "flash load image outside application")
"""


def load_headers(elf):
    headers = run("arm-none-eabi-readelf", "-lW", elf)
    loads = [line.split() for line in headers.splitlines() if line.lstrip().startswith("LOAD ")]
    permissions = ["".join(row[6:-1]) for row in loads]
    expected = ["RE", "RW", "RE", "RW"]
    if elf.name == "services.elf":
        expected.append("RW")
    if permissions != expected:
        raise ValueError(f"unexpected {elf.name} segment permissions: {permissions}")
    return headers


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
        planner = root / "bulk-host.o"
        run("cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-c",
            PMA / "bulk_copy.c", "-o", planner)
        bridge = root / "bulk-recovery"
        run(*args[:-1], PMA / "recovery.rs", "--test", "-C", f"link-arg={planner}",
            "-Dwarnings", "-o", bridge, cwd=crate)
        print(run(bridge))


def sized_core(crate, opt, *, hardware_crc=False):
    features = ["--features", "at32f403a"] if hardware_crc else []
    report = run("env", "CARGO_PROFILE_RELEASE_OPT_LEVEL=z", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1",
                 "RUSTFLAGS=-Cembed-bitcode=yes -Cpanic=abort -Dwarnings", "cargo", "build", "--frozen",
                 "--target", "thumbv7em-none-eabi", "--release", "--target-dir", opt,
                 "--message-format=json-render-diagnostics", *features, cwd=crate)
    if hardware_crc:
        # The final C/Rust link invokes rustc directly. Ask Cargo for the exact
        # adapter artifact instead of relying on its internal directory layout.
        messages = map(json.loads, report.splitlines())
        adapter, = (Path(filename) for msg in messages if msg["reason"] == "compiler-artifact"
                    and msg["target"]["name"] == "at32_crc" for filename in msg["filenames"]
                    if filename.endswith(".rlib"))
        shutil.copyfile(adapter, opt / "thumbv7em-none-eabi/release/libat32_crc.rlib")


def crc_core(root, crate):
    """Build the board configuration in a directory separate from the portable controls."""
    output = root / "crc-core"
    sized_core(crate, output, hardware_crc=True)
    return output


def measure_services(root, app, make, profile, compare, emulate, traces, hardware_crc):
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
    script = replace_once(script, "  state PT_LOAD;", "  state PT_LOAD;\n  upper PT_LOAD;")
    script = replace_once(script, "  /DISCARD/", """
  .upper (NOLOAD) : {
    mw_upper_start = .;
    . += LENGTH(UPPER);
    mw_upper_end = .;
  } >UPPER :upper
  /DISCARD/""")
    # Sizes are exported from the exact target Rust compilation.
    sizes = run("arm-none-eabi-nm", "-S", "--defined-only", archive)
    reservations = [int(size,16) for size in re.findall(
        r"^\w+ (\w+) R mw_size_(?:pools|fat|storage|volume|port|bot|layout|async)$", sizes, re.M)]
    if len(reservations) != 8:
        raise ValueError("missing target storage sizes")
    upper = int(re.search(r"^\w+ (\w+) R mw_size_upper$", sizes, re.M)[1], 16)
    if upper != UPPER_STORAGE_BYTES:
        raise ValueError("unexpected upper storage size")
    pool_bytes = int(re.search(r"^\w+ (\w+) R mw_size_pools$", sizes, re.M)[1], 16)
    previous = pool_bytes
    for alternative in QUEUE_COMPARISONS:
        deeper_bytes = int(re.search(rf"^\w+ (\w+) R {alternative}$", sizes, re.M)[1], 16)
        if deeper_bytes <= previous:
            raise ValueError("unexpected queue depth size comparison")
        print(f"Journal pools {pool_bytes} B, {alternative} {deeper_bytes} B "
              f"(+{deeper_bytes - pool_bytes} B, comparison only)")
        previous = deeper_bytes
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
        flash = address("_ldat") + address("_edat") - address("_sdat") - APP_BASE
        print(f"{profile} ordinary release dependency: guarded link rejected {flash} / {APP_BYTES} B")
    # Optimize the transitive library too. Preserve all operational roots,
    # the stock code, the physical update guard and the SRAM reservation.
    opt = root / "sized-core"
    sized_core(crate, opt)
    variants = [("z", None)]
    if compare:
        helpers = app / "compact_memory.o"
        compile_arm = ("arm-none-eabi-gcc", "-mcpu=cortex-m4", "-mthumb", "-mfloat-abi=soft",
                       "-Os", "-Wall", "-Wextra", "-Werror", "-ffreestanding",
                       "-fno-tree-loop-distribute-patterns", "-ffunction-sections", "-c")
        run(*compile_arm, HERE / "compact_memory.c", "-o", helpers)
        imports = run("arm-none-eabi-nm", "-u", helpers)
        if set(imports.split()) != {"U", "memcpy", "memset"}:
            raise ValueError("unexpected memory helper dependency: " + imports)
        variants.extend([("s", None), ("z", helpers), ("s", helpers)])
    for level, obj in variants:
        if compare:
            print(f"Final optimization {level}, compact memory {bool(obj)}")
        link_services(app, extra, profile, roots, accounted, upper, opt, level, obj)

    if compare:
        # Add the foreground copies separately to keep the four comparisons fair.
        bulk = app / "bulk_copy.o"
        run(*compile_arm, PMA / "bulk_copy.c", "-o", bulk)
        extra[-1] += f" -Wl,-u,mw_bulk_stage_in,-u,mw_bulk_read_out,-u,mw_bulk_plan {bulk}"
        for obj in (None, helpers):
            print(f"Final optimization s, compact memory {bool(obj)}, with PMA copies")
            link_services(app, extra, profile, roots, accounted, upper, opt, "s", obj)
            linked = symbols(app / "services.elf")
            for name in ("mw_bulk_stage_in", "mw_bulk_read_out", "mw_bulk_plan"):
                assert APP_BASE <= linked[name] < APP_END
        if emulate:
            from emulate_services import verify
            verify(app, linked, APP_BASE, APP_BYTES, SRAM_BASE, STATIC_BYTES)

        # Keep the comparison matrix and emulation images unchanged. Add a
        # separate compact link for the file recovery adapter and its state.
        print("Additional compact PMA link with device recovery")
        initial_layout = (app / "services.ld").read_text()
        extra[-1] += " -Wl,-u,mw_measure_device_recovery"
        link_services(app, extra, profile, roots + ("device_recovery",), accounted,
                      upper, opt, "s", helpers)


        print("Additional compact PMA link with committed validation and statistics")
        (app / "services.ld").write_text(initial_layout)
        extra[-1] += " -Wl,-u,mw_measure_validation"
        link_services(app, extra, profile, roots + ("device_recovery", "validation"),
                      accounted, upper, opt, "s", helpers)

        if emulate or traces:
            # All stock checks above keep the original 48 KiB guard. Measure
            # the added panic paths only in a separate growth-envelope link.
            from emulate_services import verify_crash
            print("Additional panic recorder link (not a stock upgrade)")
            layout = replace_once(initial_layout, f"LENGTH = {APP_BYTES // KIB}K",
                                  f"LENGTH = {GROWTH_BYTES // KIB}K")
            layout = replace_once(layout, "  .bss : {", """  .mw_retained (NOLOAD) : {
    . = ALIGN(4);
    mw_retained_start = .;
    KEEP(*(.mw_retained))
    mw_retained_end = .;
  } >RAM :state
  .bss : {""")
            (app / "services.ld").write_text(layout)
            extra[-1] += " -Wl,-u,mw_measure_crash,-u,mw_crash_report,-u,mw_crash_cold,-u,mw_measure_archive,-u,mw_measure_telemetry"
            link_services(app, extra, profile, roots + ("device_recovery", "validation", "crash", "archive", "telemetry"),
                          accounted, upper, opt, "s", helpers)
            if emulate:
                verify_crash(app, symbols(app / "services.elf"), APP_BASE, GROWTH_BYTES,
                             SRAM_BASE, STATIC_BYTES, footprint)
            # Compare against the same growth image, replacing only the
            # shared transport reservation. Retain both code paths for sizing.
            from emulate_split import verify_split
            print("Additional split foreground link (synthetic only)")
            (app / "services.ld").write_text(layout)
            extra[-1] += " -Wl,-u,mw_measure_split,-u,mw_split_init,-u,mw_split_capture,-u,mw_split_turn,-u,mw_split_tick,-u,mw_split_paint,-u,mw_split_setup,-u,mw_split_status,-u,mw_split_attach,-u,mw_split_bus_reset,-u,mw_split_irq,-u,mw_split_resume,-u,mw_split_resume_quiet,-u,mw_split_service"
            split_roots = roots + ("device_recovery", "validation", "crash",
                                   "archive", "telemetry", "split")
            script = app / "services.ld"
            template = script.read_text()
            if hardware_crc:
                opt = crc_core(root / profile, crate)
                extra[-1] += " -Wl,--defsym=mw_crc_model=1"
            for writable, diagnostic_ram, store in ((False, False, False), (True, False, False),
                                                    (True, True, False), (False, False, True)):
                if traces and writable:
                    continue
                if store:
                    build_busy = make.copy()
                    build_busy[build_busy.index("window.elf")] = "busy.o"
                    run(*build_busy, cwd=app)
                    extra[-1] += " -Wl,-u,mw_store_poll,-u,mw_store_maintain,-u,mw_store_evidence busy.o"
                script.write_text(template)
                link_services(app, extra, profile, split_roots, accounted, upper, opt, "s",
                              helpers, writable=writable, diagnostic_ram=diagnostic_ram, store=store)
                restart_board = verify_split(
                    profile, app, symbols(app / "services.elf"), APP_BASE, GROWTH_BYTES,
                    SRAM_BASE, STATIC_BYTES, writable=writable, diagnostic_ram=diagnostic_ram,
                    traces_only=traces)

                if store and not traces:
                    # Independent temporary link. Never replace stock startup
                    # or give the normal synthetic replay physical addresses.
                    from emulate_board_store import verify_board
                    board = build_busy.copy()
                    board[board.index("busy.o")] = "board_store.o"
                    run(*board, cwd=app)
                    command = extra.copy()
                    command[-1] = replace_once(command[-1], " busy.o", " board_store.o -Wl,-u,mw_board_start")
                    (app / "services.elf").unlink()
                    run(*command, cwd=app)
                    load_headers(app / "services.elf")
                    board_symbols = symbols(app / "services.elf")
                    verify_board(app, board_symbols, profile, restart_board)
                    verify_maintenance_sram(app, board, board_symbols, profile, hardware_crc)


def verify_maintenance_sram(app, board, board_symbols, profile, hardware_crc):
    from emulate_board_store import replay
    from emulate_sram_loader import Image, qualify

    stems = ("maintenance", "caught", "bank")
    if hardware_crc:
        stems += ("physical", "observe", "batch")
    for stem in stems:
        qualification = stem if stem in ("observe", "batch") else None
        name = f"{stem}_sram.o"
        compile_sram = board.copy()
        compile_sram[compile_sram.index("board_store.o")] = name
        run(*compile_sram, cwd=app)
        elf = app / f"{stem}.elf"
        crc = ["--defsym=mw_crc_model=1"] if hardware_crc else []
        run("arm-none-eabi-ld", "--gc-sections", "-z", "noexecstack", "--fatal-warnings",
            *crc, "-T", HERE / "maintenance_sram.ld", name,
            "compact_memory.o", "util.o", "durability.a" if qualification else "footprint.a", "-o", elf, cwd=app)
        linked = symbols(elf)
        loader, image = Image.from_link(app, linked, board_symbols, stem=stem)
        if stem == "maintenance":
            qualify(loader, image)
        packets = stem == "caught" and hardware_crc and profile == "prod"
        if packets or qualification or stem in ("bank", "physical"):
            import sys
            sys.path.insert(0, str(REPO / "docs/mountweazle/engineering"))
        binding = nullcontext()
        if packets or qualification or stem == "physical":
            from emulate_bank import replay_binding
            binding = replay_binding(stem, loader, image)
        with binding:
            replay(app, linked, profile, image, loader, caught=stem != "maintenance", packets=packets,
                   bank=bool(qualification) or stem in ("bank", "physical"),
                   physical=bool(qualification) or stem == "physical", qualification=qualification)


def link_services(app, extra, profile, roots, accounted, upper, opt, level, helpers, *, writable=False, diagnostic_ram=False, store=False):
    crate = REPO / "mountweazle/crates/core"
    footprint = HERE.parent / "diagnostic-volume/footprint.rs"
    archive = app / "footprint.a"
    device = "device_recovery" in roots
    options = ["--cfg", "device_recovery"] if device else []
    capacity = APP_BYTES
    if "crash" in roots:
        options.extend(["--cfg", "crash_probe", "--remap-path-prefix", f"{REPO}=."])
        capacity = GROWTH_BYTES
    if "split" in roots:
        options.extend(["--cfg", "split_probe", f"-Ldependency={opt}/thumbv7em-none-eabi/release"])
    if store:
        options.extend(["--cfg", "split_store"])

    if writable:
        assert "split" in roots
        options.extend(["--cfg", "split_ram"])
    if diagnostic_ram:
        assert writable
        options.extend(["--cfg", "split_diag"])
    limit = APP_BASE + capacity
    compile_rust = [
        "rustc", *options, "--edition=2024", "--target", "thumbv7em-none-eabi", "--crate-type=staticlib",
        f"-Copt-level={level}", "-Clto=fat", "-Ccodegen-units=1", "-Cpanic=abort", footprint,
        "--extern", f"mountweazle_core={opt}/thumbv7em-none-eabi/release/libmountweazle_core.rlib",
    ]
    run(*compile_rust, "-o", archive, cwd=crate)
    if store:
        run(*compile_rust, "--cfg", "durability_probe", "-o", app / "durability.a", cwd=crate)
    if device:
        sizes = run("arm-none-eabi-nm", "-S", "--defined-only", archive)
        attempt = int(re.search(r"^\w+ (\w+) R mw_size_attempt$", sizes, re.M)[1], 16)
        prior = accounted
        if "validation" in roots:
            stats = int(re.search(r"^\w+ (\w+) R mw_size_stats$", sizes, re.M)[1], 16)
            accounted += stats
            print(f"Frozen stats {stats} B, reuses idle bank scratch for validation")
        if "telemetry" in roots:
            def symbol_size(symbol):
                return int(re.search(rf"^\w+ (\w+) R {symbol}$", sizes, re.M)[1], 16)
            growth = symbol_size("mw_size_controller_log") - symbol_size("mw_size_pools")
            assert growth > 0
            accounted += growth + symbol_size("mw_size_frozen_crash")
            if "split" in roots:
                shared = symbol_size("mw_size_port") + symbol_size("mw_size_bot")
                split = symbol_size("mw_size_split")
                log_bytes = symbol_size("mw_size_controller_log")
                buffers = symbol_size("mw_size_split_buffers")
                assert split % 8 == log_bytes % 8 == buffers % 8 == 0
                buffer_region = f"mw_split_buffers = .; . += {buffers}; "
                if writable or store:
                    # Private SRAM experiment only. Reserve the final 32 KiB
                    # independently of the dormant upper-bank service.
                    window = 32 * KIB
                    start = SRAM_END - window
                    assert UPPER_BASE + upper <= start and buffers < window
                    buffer_region = (f"mw_split_buffers = ABSOLUTE({start:#x}); "
                                     f"mw_split_buffer_end = ABSOLUTE({start + buffers:#x}); ")
                    print(f"Writable split upper buffers {buffers} B at {start:#x}")
                    buffers = 0
                else:
                    print(f"Frozen sectors and cursors {buffers - symbol_size('mw_size_fat')} B")
                accounted += buffers - symbol_size("mw_size_fat")
                accounted += split - shared
                print(f"Split owner, attachment and tickets {split} B vs {shared} B shared")
            print(f"Controller logging adds {growth} B including runtime queue")
        accounted += attempt
        script = app / "services.ld"
        reservation = f". += {accounted};"
        if "split" in roots:
            other = accounted - split - log_bytes - buffers
            assert other >= 0
            reservation = (f". += {other}; . = ALIGN(8); "
                           f"{buffer_region}"
                           f"mw_split_storage = .; . += {split}; "
                           f"mw_log_storage = .; . += {log_bytes};")
        script.write_text(replace_once(script.read_text(), f". += {prior};", reservation))
        if "split" in roots:
            # Only the integrated Mount link changes. Keep the pinned stock
            # script and all other comparisons byte-for-byte independent.
            from stack_profile import GUARD_BYTES, IRQ_BYTES, THREAD_BYTES
            layout = script.read_text()
            for role, old, size in (("thread", 1024, THREAD_BYTES), ("irq", 512, IRQ_BYTES)):
                bottom = f"_{role}_stackbottom = .;"
                layout = replace_once(layout, f"{bottom}\n    . = . + {old};",
                                      f". = ALIGN({GUARD_BYTES}); _{role}_guard = .; "
                                      f". += {GUARD_BYTES}; {bottom} . += {size};")
            layout += """
ASSERT(_irq_stacktop == _thread_guard, "noncontiguous split stacks")
ASSERT(_thread_stacktop == _sbss, "stack painting overlaps BSS")
"""
            script.write_text(layout)

        print(f"Attempt {attempt} B, requires exclusive reuse of idle FAT workspace")
    # The archives are external to the stock Make dependency graph.
    (app / "services.elf").unlink(missing_ok=True)
    if helpers:
        extra = extra.copy()
        extra[-1] = replace_once(extra[-1], str(archive), f"{helpers} {archive}")
    tuned = subprocess.run(extra, cwd=app, text=True, capture_output=True)
    if tuned.returncode and profile == "debug" and capacity == APP_BYTES and (
            (level == "z" and helpers is None) or "validation" in roots):
        # These two exploratory debug combinations can outgrow the stock
        # slot. Keep its rejection visible. Never consume a rejected ELF.
        # All production links and both compact PMA links must still fit.
        if "flash load image outside application" in tuned.stderr:
            listing = (app / "services.map").read_text()
            def address(symbol):
                return int(re.search(r"^\s*(0x[0-9a-f]+)\s+" + symbol + " =", listing, re.M)[1], 16)
            required = address("_ldat") + address("_edat") - address("_sdat") - APP_BASE
            if not APP_BYTES < required <= GROWTH_BYTES:
                raise RuntimeError(tuned.stderr)
            print(f"debug: stock guard rejected {required} / {APP_BYTES} B. Measuring growth link.")
            script = app / "services.ld"
            stock = script.read_text()
            script.write_text(replace_once(stock, f"LENGTH = {APP_BYTES // KIB}K",
                                           f"LENGTH = {GROWTH_BYTES // KIB}K"))
            try:
                (app / "services.elf").unlink(missing_ok=True)
                tuned = subprocess.run(extra, cwd=app, text=True, capture_output=True)
            finally:
                script.write_text(stock)
            capacity = GROWTH_BYTES
            limit = APP_BASE + capacity
    if tuned.returncode:
        raise RuntimeError(tuned.stderr + (app / "services.map").read_text()[-200:])
    load_headers(app / "services.elf")
    measured = symbols(app / "services.elf")
    assert not set(QUEUE_COMPARISONS).intersection(measured)
    assert APP_BASE == measured["vector_table"]
    assert measured["_journal_load"] >= measured["_etext"]
    assert measured["_ldat"] == (measured["_journal_load"] +
                                 measured["_journal_end"] - measured["_journal_start"])
    assert all("mw_measure_" + name in measured for name in roots)
    assert SRAM_BASE <= measured["mw_ep0_storage"] < measured["_ebss"]
    assert measured["mw_upper_start"] == UPPER_BASE
    assert measured["mw_upper_end"] == SRAM_END
    assert "mw_upper_probe" in measured and "mw_upper_init" in measured
    assert "mw_upper_begin" in measured and "mw_upper_event" in measured
    assert measured["u_buf"] == measured["_ebss"]
    assert measured["u_buf"] + STREAM_BYTES <= UPPER_BASE
    end = measured["_ldat"] + measured["_edat"] - measured["_sdat"]
    assert APP_BASE < end <= limit
    if helpers:
        listing = run("arm-none-eabi-nm", "-C", app / "services.elf")
        if ("at32_crc::compute" in listing) != ("mw_crc_model" in measured):
            raise ValueError("linked CRC implementation disagrees with the requested board configuration")
        if "compiler_builtins::mem::" in listing:
            raise ValueError("duplicate Rust memory helper retained")
        for name in ("memset", "memcpy", "memmove", "memclr"):
            address = measured["__aeabi_" + name]
            assert APP_BASE <= address < limit
            assert all(measured["__aeabi_" + name + suffix] == address
                       for suffix in ("4", "8"))
    print(f"{profile} retained services: flash {end-APP_BASE} / {capacity}; "
          f"SRAM {measured['u_buf']-SRAM_BASE} / {STATIC_BYTES}; "
          f"lower state {accounted}; upper storage {upper}; flash headroom {limit-end}")


def build(root, profile, compare, emulate, traces, hardware_crc):
    run("make", "-s", "-j4", profile + "-at32f4", cwd=root)
    app = root / "out/at32f4" / profile / "greaseweazle"
    baseline = symbols(app / "target.elf")
    if emulate:
        import emulate_flux
        emulate_flux.verify(app, baseline)
    compile_control(root, app, host=False)
    (app / "window.ld").write_text(window_script((app / "target.ld").read_text()))
    make = ["make", "-s", "-f", str(root / "Rules.mk"), "window.elf",
            f"ROOT={root}", "mcu=at32f4", "at32f4=y", f"{profile}=y",
            "greaseweazle=y", "FW_MAJOR=1", "FW_MINOR=8",
            "LDFLAGS-y=-Wl,--fatal-warnings,--warn-rwx-segments,-z,noexecstack,-z,max-page-size=4096"]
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
        headers = load_headers(app / "window.elf")
        ranges = sorted((int(base, 16), int(base, 16) + int(size, 16))
                        for base, size in re.findall(
                            r"^\s*LOAD\s+\S+\s+\S+\s+(0x\w+)\s+(0x\w+)", headers, re.M)
                        if int(size, 16))
        assert ranges[0][0] == baseline["vector_table"] and ranges[-1][1] <= APP_END
        assert all(a[1] <= b[0] for a, b in zip(ranges, ranges[1:]))
        start, end = values["_journal_start"], values["_journal_end"]
        assert start % 512 == 0 and start == values["journal_vectors"]
        assert all(start <= values[name] < end for name in
                   ("IRQ_19", "journal_poll_default_ep0", "mw_ep0_poll_registers", "mw_window_step", "journal_poll_busy", "unexpected_vector", "mw_ep0_reset", "mw_ep0_setup",
                    "mw_ep0_tx_len", "mw_ep0_tx_byte", "mw_ep0_in_complete", "mw_ep0_status_out"))
        assert baseline["vector_table"] == values["vector_table"] == APP_BASE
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
            if FLASH_BASE <= word < FLASH_END:
                raise ValueError(f"possible bank-1 address at window offset {offset}")
        for name in ("_reset_flag", "_irq_stacktop", "u_buf"):
            assert SRAM_BASE <= values[name] < STATIC_END
        def flash_end(table):
            return table["_ldat"] + table["_edat"] - table["_sdat"]

        print(f"{profile}: window={end-start} B at {start:#x}, "
              f"load={values['_journal_load']:#x}, "
              f"static SRAM={values['u_buf']-SRAM_BASE} B "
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
            measure_services(root, app, make, profile, compare, emulate, traces, hardware_crc)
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
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compare-size", action="store_true",
                        help="also measure size tuning and isolated Arm memory helpers")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--profile-only", type=Path, metavar="NEW_DIRECTORY",
                      help="run just the USB and paired maintenance traces for both builds")
    mode.add_argument("--emulate", action="store_true",
                        help="compare sizes and execute the compact Thumb link in Unicorn")
    parser.add_argument("--arm-build", choices=("prod", "debug"),
                        help="restrict --emulate to one build (default: both)")
    parser.add_argument("--hardware-crc", action=argparse.BooleanOptionalAction,
                        help="use AT32F403A CRC in split foreground builds (default on)")
    output_group = parser.add_mutually_exclusive_group()
    output_group.add_argument("--shadow-output", type=Path, metavar="NEW_FILE",
                              help="retain only the pinned SRAM shadow template after a full replay")
    output_group.add_argument("--maintenance-output", type=Path, metavar="NEW_FILE",
                              help="retain only the inert production SRAM template after a full replay")
    output_group.add_argument("--physical-output", type=Path, metavar="NEW_FILE",
                              help="retain an empty-grant bank template after production replay only")
    output_group.add_argument("--qualification-output", type=Path, metavar="NEW_DIRECTORY",
                              help="retain the two empty-grant qualification images after production replay")
    args = parser.parse_args()
    destination = args.maintenance_output or args.shadow_output or args.physical_output or args.qualification_output
    if destination and (not args.emulate or args.arm_build != "prod"
                            or args.hardware_crc is False or destination.exists()):
        parser.error("maintenance output requires --emulate --arm-build prod, board CRC and a new destination")
    if args.hardware_crc is not None and not (args.emulate or args.profile_only):
        parser.error("--hardware-crc requires --emulate or --profile-only")
    if args.arm_build and not args.emulate:
        parser.error("--arm-build requires --emulate")
    if not __debug__:
        parser.error("link and emulation checks require enabled assertions")
    if args.profile_only:
        args.profile_only = args.profile_only.resolve()
        args.profile_only.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        if args.compare_size:
            test = root / "memory-test"
            run("gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-Os",
                "-fno-builtin", "-fno-tree-loop-distribute-patterns",
                HERE / "compact_memory_test.c", "-o", test)
            run(test)
            print("host memory helper differential tests passed")
            test = root / "bulk-copy-test"
            run("cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-Os",
                PMA / "bulk_copy.c", PMA / "test_bulk_copy.c", "-o", test)
            run(test)
            print("configuration C bank copy and invalid count tests passed")
        archive = root / "stock.tar"
        run("git", "archive", "-o", archive, STOCK, "--", "Makefile",
            "Rules.mk", "scripts", "inc", "src", cwd=REPO)
        run("tar", "-xf", archive, cwd=root)
        for name in ("window.c", "busy.c", "board_store.c", "maintenance_sram.c", "caught_sram.c", "bank_sram.c",
                     "physical_sram.c", "observe_sram.c", "batch_sram.c", "adapter.c", "adapter.h", "pma_ep0.c"):
            shutil.copyfile(HERE / name, root / "src" / name)
        run("cc", "-std=c99", "-Wall", "-Wextra", "-Werror", HERE / "upper_test.c",
            "-o", root / "upper-test")
        run(root / "upper-test")
        run("cc", "-std=c99", "-Wall", "-Wextra", "-Werror", "-no-pie",
            f"-Wl,--defsym=mw_upper_start={UPPER_BASE:#x},--defsym=mw_upper_end={SRAM_END:#x}",
            HERE / "upper_adapter_test.c", "-o", root / "upper-adapter")
        run(root / "upper-adapter")
        compile_control(root, root, host=True)
        builds = (args.arm_build,) if args.arm_build else ("prod", "debug")
        for profile in builds:
            build(root, profile, args.compare_size or args.emulate or bool(args.profile_only),
                  args.emulate, args.profile_only, args.hardware_crc is not False)

        if destination:
            # The committed transfer policy independently pins the only approved
            # bytes. An ordinary replay never exports a hardware artifact.
            import sys
            sys.path.insert(0, str(REPO / "docs/mountweazle/engineering"))
            from maintenance_transfer import placement
            app = root / "out/at32f4/prod/greaseweazle"
            if args.qualification_output:
                from maintenance_physical import validate
                images = {}
                for stem, operation in (("observe", "observe"), ("batch", "critical-batch")):
                    images[stem] = (app / f"{stem}.bin").read_bytes()
                    validate(images[stem], operation)
                destination.mkdir(mode=0o700)
                for stem, template in images.items():
                    with (destination / f"{stem}.bin").open("xb") as output:
                        output.write(template)
                raise SystemExit(0)
            if args.physical_output:
                from maintenance_physical import validate
                template = (app / "physical.bin").read_bytes()
                validate(template)
            elif args.shadow_output:
                from maintenance_authority import validate
                template = (app / "caught.bin").read_bytes()
                validate(template)
            else:
                template = (app / "maintenance.bin").read_bytes()
                placement(template)
            with destination.open("xb") as output:
                output.write(template)
