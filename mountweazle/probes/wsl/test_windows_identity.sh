#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Only the reviewed offline fixture. Never accept script paths or device IDs.
set -euo pipefail
if (( $# )); then
    echo "This self-test accepts no arguments." >&2
    exit 2
fi
here=$(cd -- "$(dirname -- "$0")" && pwd -P)
source_file="$here/../windows/inspect_identity.ps1"
expected=85217a1fb422520906c640c3fc5f161511b763934d086246984e9cec56dbf848
actual=$(sha256sum -- "$source_file")
if [[ ${actual%% *} != "$expected" ]]; then
    echo "Identity probe differs from the reviewed version. Review before updating its digest." >&2
    exit 1
fi
# Pass the path as data. Copy-Item retains Windows policy checks on the copy.
MW_IDENTITY_SOURCE=$(wslpath -w "$(realpath -- "$source_file")")
export MW_IDENTITY_SOURCE
export MW_IDENTITY_SHA="$expected"
export WSLENV="MW_IDENTITY_SHA:MW_IDENTITY_SOURCE${WSLENV:+:$WSLENV}"
# PowerShell expands its own variables, Bash must leave them intact.
# shellcheck disable=SC2016
powershell.exe -NoProfile -NonInteractive -Command '
$ErrorActionPreference = "Stop"
$source = $env:MW_IDENTITY_SOURCE
$expected = $env:MW_IDENTITY_SHA
$dir = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ("mw-selftest-" + [guid]::NewGuid()))
$file = Join-Path $dir.FullName "inspect_identity.ps1"
try {
    Copy-Item -LiteralPath $source -Destination $file
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $expected) {
        throw "Windows copy differs from the reviewed fixture"
    }
    & $file -SelfTest
} finally {
    if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    [IO.Directory]::Delete($dir.FullName)
}'
