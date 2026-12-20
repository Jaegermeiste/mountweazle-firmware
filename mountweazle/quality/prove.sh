#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Linux x86_64. Install only under a disposable working directory.
set -euo pipefail
src=$(realpath "$(dirname "$0")")
work=$(mktemp -d)
echo "Proof directory $work"
cd "$work"
export RUSTUP_HOME="$work/rustup"
version=0.68.0
bundle=kani-$version-x86_64-unknown-linux-gnu.tar.gz
curl -fsSL "https://github.com/model-checking/kani/releases/download/kani-$version/$bundle" -o kani.tgz
echo '32e2b484d73ede0bbf64a2cf0879c4259422497d8aec4ee67d448de9ae7843d3  kani.tgz' | sha256sum -c -
tar xzf kani.tgz
kani_root="$PWD/kani-$version"
toolchain=$(cat "$kani_root/rust-toolchain-version")
rustup toolchain install "$toolchain" --profile minimal --no-self-update
export PATH="$kani_root/bin:$PATH"
export LD_LIBRARY_PATH="$RUSTUP_HOME/toolchains/$toolchain/lib"
ln -s kani-driver "$kani_root/bin/kani"
mkdir -p quality crates/core/src
cp "$src/bot_proof.rs" quality/
cp "$src/../crates/core/src/bot.rs" crates/core/src/
RUSTFLAGS='--edition=2024 --check-cfg=cfg(test) -Dwarnings' kani quality/bot_proof.rs
