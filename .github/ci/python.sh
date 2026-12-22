#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Use a new runner-local environment. Bootstrap only from hashed wheels.
set -euo pipefail
dir=$(dirname "$0")
env_dir=${1:?expected a new venv path}
[[ ! -e "$env_dir" ]] || exit 2
python3 -m venv "$env_dir"
py="$env_dir/bin/python"
install=("$py" -Im pip --isolated --disable-pip-version-check install
         --index-url https://pypi.org/simple --no-cache-dir --no-deps --require-hashes)
"${install[@]}" --only-binary=:all: -r "$dir/requirements-pip.txt"
case ${2:?expected firmware, emulator or format} in
    firmware)
        # crcmod is source-only. Prevent fetching unpinned build dependencies.
        "${install[@]}" --only-binary=:all: -r "$dir/requirements-build-tools.txt"
        "${install[@]}" --no-build-isolation --no-binary=crcmod --only-binary=intelhex -r "$dir/requirements-firmware.txt"
        "$py" -I -c 'import crcmod, intelhex';;
    format)
        "${install[@]}" --only-binary=:all: -r "$dir/requirements-format.txt"
        "$py" -I -c 'import tree_sitter, tree_sitter_c, tree_sitter_rust';;
    emulator)
        "${install[@]}" --only-binary=:all: -r mountweazle/probes/journal-sram/requirements-emulator.txt
        "$py" -I -c 'import unicorn';;
    *) exit 2;;
esac
"$py" -Im pip check
