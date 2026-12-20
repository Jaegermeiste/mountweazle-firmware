#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Linux host fixtures only. No device paths or target binaries are executed.
set -euo pipefail
cd "$(dirname "$0")/../.."
q=mountweazle/quality
a=mountweazle/probes/journal-sram
b=mountweazle/probes/usb-pma
c=mountweazle/crates/core
out=${MW_OUT:-$(mktemp -d)}
mkdir -p "$out"
out=$(realpath "$out")
echo "Quality output $out"
export CARGO_TARGET_DIR="$out/target"
strict=(-std=c11 -Wall -Wextra -Werror -Wpedantic -Wconversion -Wsign-conversion
        -Wshadow -Wformat=2 -Wundef -Wcast-align -Wstrict-prototypes
        -Wmissing-prototypes -Wdouble-promotion -Wswitch-enum)
fixtures=(layout bulk upper upper_adapter memory ep0)
sources() {
    case "$1" in
        layout) files=("$b/test_layout.c");;
        bulk) files=("$b/bulk_copy.c" "$b/test_bulk_copy.c");;
        upper) files=("$a/upper_test.c");;
        upper_adapter) files=("$a/upper_adapter_test.c");;
        memory) files=("$a/compact_memory_test.c");;
        ep0) files=("$a/adapter.c" "$a/adapter_test.c" "$a/pma_ep0.c");;
    esac
}

analyze() {
    local inputs=() regular=() reference=()
    for name in "${fixtures[@]}"; do
        sources "$name"
        inputs+=("${files[@]}")
        for f in "${files[@]}"; do
            gcc "${strict[@]}" -fanalyzer -O0 -c "$f" -o "$out/${f##*/}.o"
            case "$f" in
                # These two oracles deliberately use ISO C memory routines.
                */compact_memory_test.c|*/test_bulk_copy.c) reference+=("$f");;
                *) regular+=("$f");;
            esac
        done
    done
    cppcheck --quiet --enable=warning,performance,portability --error-exitcode=1 --std=c11 "${inputs[@]}"
    local checks='-*,clang-analyzer-*,bugprone-sizeof-expression,bugprone-suspicious-memset-usage'
    clang-tidy --warnings-as-errors='*' --checks="$checks" "${regular[@]}" "$a/compact_memory.c" -- -std=c11
    clang-tidy --warnings-as-errors='*' --checks="$checks,-clang-analyzer-security.insecureAPI.DeprecatedOrUnsafeBufferHandling" "${reference[@]}" -- -std=c11
}

build_ep0() {
    (cd "$c"
     RUSTFLAGS=-Dwarnings cargo build --frozen --release
     rustc --edition=2024 -Dwarnings --extern "mountweazle_core=$CARGO_TARGET_DIR/release/libmountweazle_core.rlib" \
         "$OLDPWD/$a/ep0.rs" --crate-type=lib --emit=obj -Copt-level=s -Cpanic=abort \
         -Coverflow-checks=no -o "$out/ep0.o")
}

run_suite() {
    local mode=$1 cc=clang opts=(-O1 -g -fno-omit-frame-pointer) extra=() bin
    case "$mode" in
        gcc|valgrind) cc=gcc;;
        clang) opts+=(-DNDEBUG);;
        sanitize) opts+=("-fsanitize=address,undefined" -fno-sanitize-recover=all);;
        memory) opts+=(-fsanitize=memory -fsanitize-memory-track-origins=2 -fPIE -pie);;
        coverage) opts+=(-fprofile-instr-generate -fcoverage-mapping);;
    esac
    # MemorySanitizer requires instrumented callees. Exclude the Rust FFI
    # and the non-PIE fixture with absolute target linker symbols.
    if [[ $mode != memory ]]; then build_ep0; fi
    for name in "${fixtures[@]}"; do
        sources "$name"
        extra=()
        case "$name" in
            upper_adapter)
                if [[ $mode == memory ]]; then continue; fi
                extra=(-no-pie "-Wl,--defsym=mw_upper_start=0x20028000,--defsym=mw_upper_end=0x20038000");;
            memory)
                extra=(-fno-builtin)
                if [[ $cc == gcc ]]; then extra+=(-fno-tree-loop-distribute-patterns); fi;;
            ep0)
                if [[ $mode == memory ]]; then continue; fi
                extra=("$out/ep0.o");;
        esac
        bin="$out/$mode-$name"
        "$cc" "${strict[@]}" "${opts[@]}" "${files[@]}" "${extra[@]}" -o "$bin"
        if [[ $mode == valgrind ]]; then
            valgrind --error-exitcode=88 --leak-check=full --errors-for-leak-kinds=all --track-origins=yes "$bin"
        else
            LLVM_PROFILE_FILE="$bin.profraw" "$bin"
        fi
        echo "$mode $name passed"
    done
    if [[ $mode == coverage ]]; then
        local objects=() profiles=()
        for name in "${fixtures[@]}"; do
            objects+=(-object "$out/coverage-$name")
            profiles+=("$out/coverage-$name.profraw")
        done
        llvm-profdata merge -sparse "${profiles[@]}" -o "$out/c.profdata"
        llvm-cov report "${objects[@]}" -instr-profile="$out/c.profdata" | tee "$out/c-report.txt"
    fi
}

case ${1:-check} in
    check) clang-format --dry-run --Werror "$q/check.h" "$q/pma_fuzz.c"; analyze; run_suite gcc; run_suite clang;;
    sanitize|memory|coverage|valgrind) run_suite "$1";;
    fuzz)
        mkdir -p "$out/corpus" "$out/failures"
        python3 -c 'import sys; open(sys.argv[1],"wb").write(bytes([0]+[v for i in range(8) for v in (i,1,64,2)]))' "$out/corpus/ep"
        clang "${strict[@]}" -g -O1 -fsanitize=fuzzer,address,undefined -fno-sanitize-recover=all \
            -I"$b" "$q/pma_fuzz.c" -o "$out/pma-fuzz"
        "$out/pma-fuzz" -runs="${MW_RUNS:-100000}" -seed="${MW_SEED:-389}" -max_len=129 \
            -artifact_prefix="$out/failures/" "$out/corpus" 2>&1 | tee "$out/fuzzer.log";;
    *) echo "Expected check, sanitize, memory, coverage, valgrind or fuzz" >&2; exit 2;;
esac
