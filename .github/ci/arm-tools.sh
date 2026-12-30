#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Both isolated runners must use the same pinned compiler and firmware tools.
set -euo pipefail
bash .github/ci/python.sh "$RUNNER_TEMP/m0-venv" firmware
cd "$RUNNER_TEMP"
arm="arm-gnu-toolchain-14.2.rel1-x86_64-arm-none-eabi"
curl -fsSLO "https://developer.arm.com/-/media/Files/downloads/gnu/14.2.rel1/binrel/$arm.tar.xz"
echo "62a63b981fe391a9cbad7ef51b17e49aeaa3e7b0d029b36ca1e9c3b2a9b78823  $arm.tar.xz" | sha256sum -c -
tar -xf "$arm.tar.xz"
echo "$RUNNER_TEMP/$arm/bin" >> "$GITHUB_PATH"
echo "$RUNNER_TEMP/m0-venv/bin" >> "$GITHUB_PATH"
