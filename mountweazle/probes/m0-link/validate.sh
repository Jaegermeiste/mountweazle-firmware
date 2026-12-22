#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Build-only M0 experiment. Requires a fresh output directory outside the checkout.
set -euo pipefail
probe=$(cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(git -C "$probe" rev-parse --show-toplevel)
out=$(realpath -m -- "${1:?usage: validate.sh NEW_OUTPUT_DIRECTORY}")
case "$out" in
    "$repo"|"$repo"/*|*[[:space:]]*) echo "Use a fresh external path without whitespace (upstream Make requirement)." >&2; exit 2 ;;
esac
mkdir -- "$out"
exec > >(tee "$out/validation.log") 2>&1
cd -- "$probe"
export CARGO_TARGET_DIR="$out/cargo" CARGO_NET_OFFLINE=true
target=thumbv7em-none-eabi
baseline=e6396e9ca5fa8b58b8bfbb76805443cc215c339c
git -C "$repo" rev-parse HEAD
git -C "$repo" rev-parse "$baseline^{tree}"
rustc -vV
arm-none-eabi-gcc --version
arm-none-eabi-ld --version
python3 -c 'from importlib.metadata import version; import crcmod, intelhex; print(version("crcmod"), version("intelhex"))'
[[ $(rustc --version) == "rustc 1.100.1 "* ]]
[[ $(arm-none-eabi-gcc -dumpfullversion) == 14.2.1 ]]
export RUSTFLAGS="-D warnings"
"${MW_FORMAT_PYTHON:-python3}" -B ../../quality/readability.py
clang-format --dry-run --Werror probe.h host.c link.c
clang-tidy --warnings-as-errors='*' host.c link.c -- -std=c11
cppcheck --std=c11 --enable=warning,performance,portability --error-exitcode=1 host.c link.c
cargo clippy --frozen --release --target "$target" -- -D warnings
cargo test --lib --frozen
cargo build --frozen --release
clang -std=c11 -Wall -Wextra -Werror -fsanitize=address,undefined \
    -fno-sanitize-recover=all host.c link.c "$out/cargo/release/libmw_m0_link.a" \
    -Wl,--gc-sections,--wrap=mw_m0_crc8_byte -ldl -lpthread -lm -o "$out/host"
"$out/host"
# The intentional host trap must occur before mock MCU initialization.
(ulimit -c 0; python3 - "$out/host" <<'PY'
import signal, subprocess, sys
code = subprocess.run([sys.argv[1], "--fault"]).returncode
if code != -signal.SIGILL:
    raise SystemExit(f"Bad checksum returned {code}, expected SIGILL")
print("PASS: injected checksum fault stopped before mock initialization")
PY
)
cargo build --frozen --release --target "$target"
archive="$out/cargo/$target/release/libmw_m0_link.a"
arm-none-eabi-gcc -std=c11 -Os -g -Wall -Wextra -Werror -mcpu=cortex-m4 \
    -mthumb -mfloat-abi=soft -ffunction-sections -fstack-usage \
    -c link.c -o "$out/link.o"

git -C "$repo" archive -o "$out/stock.tar" "$baseline" -- \
    Makefile Rules.mk scripts inc src
for level in prod debug; do
    tree="$out/$level"
    mkdir -- "$tree"
    tar -xf "$out/stock.tar" -C "$tree"
    make -C "$tree" VERBOSE=1 "$level-at32f4" > "$tree/stock.log" 2>&1 || { tail -40 "$tree/stock.log"; exit 1; }
    app="$tree/out/at32f4/$level/greaseweazle"
    boot="$tree/out/at32f4/$level/bootloader"
    python3 "$tree/scripts/mk_update.py" verify "$boot/target.upd" "$app/target.upd"
    python3 "$probe/check_elf.py" --prepare "$app/target.ld" "$app/mixed.ld"
    # Reuse the upstream object list, GCC driver, entry point, linker script and GC.
    # Only the proof ELF redirects this one call. No mixed update file is produced.
    make -C "$app" -f "$tree/Rules.mk" mixed.elf ROOT="$tree" mcu=at32f4 at32f4=y \
        "$level=y" greaseweazle=y FW_MAJOR=1 FW_MINOR=8 VERBOSE=1 \
        "LDFLAGS-y=-Wl,--wrap=stm32_init,--fatal-warnings,-z,noexecstack,-z,max-page-size=4096,-Map=$tree/mixed.map $out/link.o $archive" \
        > "$tree/mixed.log" 2>&1 || { tail -40 "$tree/mixed.log"; exit 1; }
    if grep -Ei '(^|[[:space:]])warning:' "$tree/stock.log" "$tree/mixed.log"; then exit 1; fi
    arm-none-eabi-size "$boot/target.elf" "$app/target.elf" "$app/mixed.elf"
    arm-none-eabi-size -A "$app/mixed.elf" > "$tree/sections.txt"
    arm-none-eabi-readelf -A -lW "$app/mixed.elf" > "$tree/abi-segments.txt"
    arm-none-eabi-objdump -d "$app/mixed.elf" > "$tree/disassembly.txt"
    python3 "$probe/check_elf.py" "$app/target.elf" "$app/mixed.elf"
done
