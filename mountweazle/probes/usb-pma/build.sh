#!/bin/bash
# Build detached source exports. No hardware interfaces or install rules.
set -eu -o pipefail
root=$(git rev-parse --show-toplevel)
probe=$root/mountweazle/probes/usb-pma
dest=${1:?supply a new output directory}
mkdir "$dest"
dest=$(realpath "$dest")
for mode in stock expanded; do
    tree="$dest/$mode"
    mkdir "$tree"
    git -C "$root" archive 6f91b834edeac3b6a62c606e96ffcfbdec144092 | tar -x -C "$tree"
    if [[ $mode == expanded ]]; then
        (cd "$tree" && patch -p1 --fuzz=0 < "$probe/integration.patch")
        mkdir -p "$tree/mountweazle/probes/usb-pma"
        cp "$probe/layout.h" "$tree/mountweazle/probes/usb-pma/"
    fi
    for level in prod debug; do
        PATH="$root/.venv/bin:$PATH" make -C "$tree" -j4 MW_PMA="$mode" "$level-at32f4" > "$dest/$mode-$level.log" 2>&1
        arm-none-eabi-size "$tree/out/at32f4/$level/"{bootloader,greaseweazle}/target.elf
    done
done
