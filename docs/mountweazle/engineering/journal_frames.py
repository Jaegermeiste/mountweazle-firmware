# SPDX-License-Identifier: MIT
"""Compare the sizing root's Thumb frame at four journal ring sizes."""
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3]
CORE = ROOT / "mountweazle/crates/core"
TARGET = "thumbv7em-none-eabi"


def measure(tmp):
    subprocess.run(["cargo", "build", "--release", "--frozen", "--target", TARGET,
                    "--target-dir", tmp], cwd=CORE, check=True)
    lib = tmp / TARGET / "release/libmountweazle_core.rlib"
    source = (ROOT / "mountweazle/probes/diagnostic-volume/footprint.rs").read_text()
    for routine in (4, 16, 32, 43):
        variant = source
        for old, new, count in [
            ("JournalPools<2, 4,", f"JournalPools<2, {routine},", 1),
            ("Page; 6", f"Page; {routine + 2}", 2),
            ("\n        6\n", f"\n        {routine + 2}\n", 1),
        ]:
            if variant.count(old) != count:
                raise ValueError("Review changed sizing fixture")
            variant = variant.replace(old, new)
        path = tmp / "budget.rs"
        asm = tmp / "budget.s"
        path.write_text(variant)
        subprocess.run(["rustc", "--edition=2024", "--target", TARGET,
                        "--crate-type=staticlib", "-Copt-level=s", "-Cpanic=abort",
                        "-Clto=fat", "-Ccodegen-units=1", "--emit=asm", "--extern",
                        f"mountweazle_core={lib}", path, "-o", asm], cwd=CORE, check=True)
        body = asm.read_text().split("\nmw_measure_journal:\n", 1)[1].split(".Lfunc_end", 1)[0]
        saves = re.findall(r"\.save\s+\{([^}]+)\}", body)
        pads = re.findall(r"\.pad\s+#(\d+)", body)
        if not saves or len(pads) != 1 or any("-" in group for group in saves):
            raise ValueError("Inspect prologue manually")
        saved = sum(len(group.split(",")) for group in saves) * 4
        print(f"{routine} routine pages: {saved} saved + {pads[0]} local = "
              f"{saved + int(pads[0])} B in root frame, excluding callees")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        measure(Path(work))
