# SPDX-License-Identifier: MIT
# Read-only Windows virtual-disk fixture. Never selects a disk by number.
param([Parameter(Mandatory)][string]$Image, [Parameter(Mandatory)][string]$Sha256,
      [Parameter(Mandatory)][ValidateSet("letterless","auto")][string]$Policy,
      [ValidateSet("valid","rejected","broken-chain","lost-seal")][string]$Scenario = "valid")
$ErrorActionPreference = 'Stop'
$source = Get-Item -LiteralPath $Image
if ($source.Extension -ne '.vhd' -or $source.Length -ne (4MB + 512) -or
    (Get-FileHash -LiteralPath $source.FullName).Hash -ne $Sha256) {
    throw 'Unexpected fixture size, extension or SHA-256'
}
$tempDir = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))
$copy = Join-Path $tempDir.FullName 'mountweazle-diag.vhd'
try {
    Copy-Item -LiteralPath $source.FullName -Destination $copy
    if ((Get-FileHash -LiteralPath $copy).Hash -ne $Sha256) {throw 'Copied fixture checksum mismatch'}
    $diskImage = Mount-DiskImage -ImagePath $copy -StorageType VHD -Access ReadOnly -PassThru
    try {
        $disk = $diskImage | Get-Disk
        if (-not $disk.IsReadOnly -or $disk.PartitionStyle -ne 'GPT') {throw 'Unexpected attached fixture'}
        $part = @($disk | Get-Partition | Where-Object GptType -eq '{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}')
        if ($part.Count -ne 1 -or $part[0].Offset -ne 1MB -or $part[0].Size -ne 13312) {
            throw 'Unexpected diagnostic partition'
        }
        $volume = $part[0] | Get-Volume
        [pscustomobject]@{Windows=[Environment]::OSVersion.Version.ToString()
            NoDefaultDriveLetter=$part[0].NoDefaultDriveLetter
            DriveLetter=[string]$volume.DriveLetter
            FileSystem=$volume.FileSystem;Label=$volume.FileSystemLabel}
        if ($volume.FileSystemLabel -cne 'MOUNTWEAZLE') {throw 'Unexpected FAT volume label'}
        $expected = $Policy -eq 'letterless'
        if ([bool]$part[0].NoDefaultDriveLetter -ne $expected) {throw 'GPT policy mismatch'}
        if ($expected -and ([string]$volume.DriveLetter).Trim([char]0).Length -gt 0) {throw 'Unexpected assigned letter'}
        if ($volume.Path -notmatch '^\\\\\?\\Volume\{[0-9a-fA-F-]+\}\\$') {
            throw 'Missing volume GUID path on the attached fixture'
        }
        & (Join-Path $PSScriptRoot 'check_files.ps1') -Root $volume.Path -Scenario $Scenario
    } finally {
        Dismount-DiskImage -ImagePath $copy
    }
} finally {
    # Delete only the unique copy we created, after confirming it is detached.
    if (Test-Path -LiteralPath $copy) {
        if ((Get-DiskImage -ImagePath $copy).Attached) {throw 'Fixture is still attached'}
        Remove-Item -LiteralPath $copy
    }
    Remove-Item -LiteralPath $tempDir.FullName
}
