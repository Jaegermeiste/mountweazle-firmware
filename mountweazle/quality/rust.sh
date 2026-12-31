#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
set -euo pipefail
out=${MW_OUT:-$(mktemp -d)}
mkdir -p "$out"
out=$(realpath "$out")
echo "Quality output $out"
suite=${2:-core}
case "$suite" in
    core) ;;
    drive-sim) out="$out/drive-sim"; mkdir -p "$out";;
    *) echo "Unknown Rust suite" >&2; exit 2;;
esac
cd "$(dirname "$0")/../crates/$suite"
mode=${1:-check}
export CARGO_TARGET_DIR="$out/target-$mode" RUSTFLAGS=-Dwarnings
rustc -Vv

# Compare possible losses against an empty libtest binary built by this
# compiler. Keep the complete trace and reject other stacks or extra blocks.
memcheck() {
    local log="$dir/${1##*/}.log"
    LC_ALL=C valgrind --error-exitcode=88 --track-origins=yes --leak-check=full \
        --errors-for-leak-kinds=definite,indirect "$1" --test-threads=1 2>&1 | tee "$log"
    if grep -q 'possibly lost in loss record' "$log"; then
        grep 'possibly lost:' "$log" | sed 's/^==[0-9]*== *//' > "$log.loss"
        grep -A20 'possibly lost in loss record' "$log" | grep -E 'new_current|std::thread::thread::Inner'
        grep -Eq 'in 1 blocks$' "$log.loss"
        cmp "$dir/control.log.loss" "$log.loss"
    fi
}

case "$mode" in
    check)
        # Inspect the complete optional graph too. Only the in-tree AT32
        # register boundary may be linked by the board feature.
        cargo metadata --frozen --all-features --format-version 1 | python3 -c '
import json, sys
from pathlib import Path
packages = json.load(sys.stdin)["packages"]
root = Path.cwd().parent
paths = {"mountweazle-core": root / "core"}
if Path.cwd().name == "drive-sim":
    # The host simulator never activates the optional board dependency.
    paths["mountweazle-drive-sim"] = root / "drive-sim"
else:
    paths["at32-crc"] = root / "at32-crc"
if len(packages) != len(paths) or {p["name"] for p in packages} != paths.keys():
    sys.exit("Review dependency inventory before adding packages")
for package in packages:
    if (package["license"] != "MIT" or package["source"] is not None
            or Path(package["manifest_path"]) != paths[package["name"]] / "Cargo.toml"):
        sys.exit("Review local source and license inventory")
    dependencies = package["dependencies"]
    if package["name"] == "at32-crc":
        if dependencies:
            sys.exit("The AT32 CRC adapter must stay dependency-free")
    elif package["name"] == "mountweazle-drive-sim":
        if len(dependencies) != 1 or dependencies[0]["name"] != "mountweazle-core":
            sys.exit("Expected only the local core dependency")
    elif (len(dependencies) != 1 or dependencies[0]["name"] != "at32-crc"
          or dependencies[0]["path"] != str(root / "at32-crc")
          or dependencies[0]["target"] != "thumbv7em-none-eabi" or not dependencies[0]["optional"]):
        sys.exit("Expected only the optional Thumb CRC adapter")'
        # Clippy's min_ident_chars skips const generic parameters. Check
        # formatted declarations, including parameters on continuation lines.
        python3 - <<'PY'
from pathlib import Path
import re

short_const = re.compile(r"\bconst\s+([A-Za-z])\s*:")
errors = []
for root in ("../at32-crc/src", "src", "tests", "examples", "../../probes", "../../quality"):
    for path in sorted(Path(root).rglob("*.rs")):
        if "target" in path.parts:
            continue
        for number, line in enumerate(path.read_text().splitlines(), 1):
            for name in short_const.findall(re.split(r'["/]', line, maxsplit=1)[0]):
                errors.append(f"{path}:{number}: give const {name} a role and units")
if errors:
    raise SystemExit("\n".join(errors))
PY
        if [[ $suite == drive-sim ]]; then
            cargo fmt -- --check
        else
            "${MW_FORMAT_PYTHON:-python3}" -B ../../quality/test_readability.py
            "${MW_FORMAT_PYTHON:-python3}" -B ../../quality/readability.py
        fi
        # Type-check the standalone analysis targets without linking the C planner.
        cargo check --manifest-path ../../Cargo.toml --frozen --all-targets --features register-planner
        cargo clippy --manifest-path ../core/Cargo.toml --frozen --features at32f403a --target thumbv7em-none-eabi --lib -- -D warnings
        # Exercise the same isolated Thumb roots as the split service link.
        RUSTFLAGS="$RUSTFLAGS --cfg device_recovery --cfg crash_probe --cfg split_probe -Cpanic=abort" \
            cargo clippy --manifest-path ../../Cargo.toml --frozen --target thumbv7em-none-eabi \
                --features at32f403a --example footprint -- -D warnings
        RUSTFLAGS="$RUSTFLAGS --cfg device_recovery --cfg crash_probe --cfg split_probe --cfg split_store -Cpanic=abort" \
            cargo clippy --manifest-path ../../Cargo.toml --frozen --target thumbv7em-none-eabi \
                --features at32f403a --example footprint -- -D warnings
        cargo clippy --frozen --all-targets -- -D warnings
        cargo test --frozen
        cargo test --frozen --release
        cargo build --frozen --release --target thumbv7em-none-eabi
        if [[ $suite == drive-sim ]]; then
            cargo test --frozen --example controller_trace
            # Link the same Rust scenarios against a real by-value C call.
            # Keep the C fixture out of firmware, Miri and pure Rust coverage.
            cc -std=c11 -Wall -Wextra -Werror -Wconversion -Wshadow -Wstrict-prototypes -pedantic -c \
                ../../quality/phy/model.c -o "$out/phy.o"
            cargo rustc --frozen --test simulation --message-format=json-render-diagnostics -- \
                --cfg mw_phy_abi -C "link-arg=$out/phy.o" > "$out/phy.jsonl"
            binary=$(python3 -c 'import json,sys
(binary,) = [item["executable"] for item in map(json.loads, sys.stdin)
             if item.get("executable") and item["target"]["name"] == "simulation"]
print(binary)' < "$out/phy.jsonl")
            "$binary" phy:: --test-threads=1
            exit 0
        fi
        rustc --edition=2024 -Dwarnings --test ../../probes/device-recovery/capture.rs -o "$out/capture"
        "$out/capture";;
    fuzz)
        mkdir -p "$out/settings-corpus" "$out/failures"
        cat > "$out/settings-corpus/valid" <<'INI'
[system]
schema_version=1
[drive_a]
physical_unit=0
instance_id=a
profile=p
[profile.p]
head_settle_ms=4
INI
        # Instrument both sides of the harness using rustc's LLVM backend.
        flags=(--edition=2024 -Dwarnings -Cpanic=abort -Copt-level=1 -Cdebug-assertions
               -Zsanitizer=address -Cpasses=sancov-module
               -Cllvm-args=-sanitizer-coverage-level=3
               -Cllvm-args=-sanitizer-coverage-inline-8bit-counters
               -Cllvm-args=-sanitizer-coverage-pc-table
               -Cllvm-args=-sanitizer-coverage-trace-compares)
        rustc "${flags[@]}" --crate-type=rlib --crate-name mountweazle_core src/lib.rs -o "$out/libcore_fuzz.rlib"
        rustc "${flags[@]}" --crate-type=staticlib ../../quality/settings_fuzz.rs \
            --extern "mountweazle_core=$out/libcore_fuzz.rlib" -o "$out/settings.a"
        clang -fsanitize=fuzzer,address "$out/settings.a" -lpthread -ldl -lm -o "$out/settings"
        "$out/settings" -runs="${MW_RUNS:-100000}" -seed="${MW_SEED:-389}" -max_len=4096 \
            -artifact_prefix="$out/failures/" "$out/settings-corpus" 2>&1 | tee "$out/settings.log";;
    miri)
        cargo miri setup
        if [[ $suite == drive-sim ]]; then cargo miri test --frozen; exit 0; fi
        cargo miri test --frozen --lib
        cargo miri test --frozen --test phase_order
        cargo miri test --frozen --test crash_log;;
    asan)
        RUSTFLAGS="-Zsanitizer=address -Dwarnings" cargo test --frozen --target x86_64-unknown-linux-gnu;;
    valgrind|coverage|branches)
        dir=$(mktemp -d "$out/$mode.XXXXXX")
        if [[ $mode != valgrind ]]; then
            profile=()
            export RUSTFLAGS="-Dwarnings -Cinstrument-coverage -Ccodegen-units=1"
            if [[ $mode == branches ]]; then
                export RUSTFLAGS="$RUSTFLAGS -Zcoverage-options=branch"
            fi
            export LLVM_PROFILE_FILE="$dir/%m-%p.profraw"
        else
            profile=(--release)
            export RUSTFLAGS="-Dwarnings -Cdebuginfo=2 -Cdwarf-version=4"
        fi
        cargo test --frozen "${profile[@]}" --tests --no-run --message-format=json > "$dir/build.jsonl"
        python3 - "$dir/build.jsonl" > "$dir/binaries" <<'PY'
import json, sys
for line in open(sys.argv[1]):
    event = json.loads(line)
    if event.get("executable") and event["profile"]["test"]:
        print(event["executable"])
PY
        mapfile -t bins < "$dir/binaries"
        (( ${#bins[@]} > 0 ))
        if [[ $mode == valgrind ]]; then
            echo '#[test] fn empty() {}' | rustc --test -O -Dwarnings - -o "$dir/control"
            memcheck "$dir/control"
        fi
        objects=()
        for bin in "${bins[@]}"; do
            if [[ $mode != valgrind ]]; then
                "$bin" --test-threads=1
                objects+=(-object "$bin")
            else
                memcheck "$bin"
            fi
        done
        if [[ $mode != valgrind ]]; then
            llvm=${MW_LLVM_BIN:-$(rustc --print target-libdir)/../bin}
            "$llvm/llvm-profdata" merge -sparse "$dir"/*.profraw -o "$dir/core.profdata"
            args=("${objects[@]}" -instr-profile="$dir/core.profdata"
                  -ignore-filename-regex='(^|/)(tests|rustc|rustlib|\.cargo)/')
            if [[ $suite == drive-sim ]]; then
                args+=(-ignore-filename-regex='/crates/core/')
            fi
            report=core
            if [[ $mode == branches ]]; then report=branches; fi
            # The crash integration test lives beside its standalone probe.
            # Report that probe separately from the crate's own source.
            if [[ ${PWD##*/} == core ]]; then
                "$llvm/llvm-cov" report "${args[@]}" --include-filename-regex='/diagnostic-volume/crash[.]rs$' \
                    | tee "$out/crash-$report-report.txt"
            fi
            args+=(--sources src/*.rs)
            "$llvm/llvm-cov" report "${args[@]}" | tee "$out/$report-report.txt"
            "$llvm/llvm-cov" show "${args[@]}" -show-branches=count > "$out/$report-lines.txt"
            python3 -B ../../quality/coverage_gate.py "$out" "$report" "$suite"
        fi;;
    *) echo "Expected check, coverage, branches, valgrind, fuzz, miri or asan" >&2; exit 2;;
esac
