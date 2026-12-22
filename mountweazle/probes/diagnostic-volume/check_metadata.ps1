# SPDX-License-Identifier: MIT
# Explicit opt-in only. No physical disk selection, formatting or forced removal.
param([switch]$Sparse, [switch]$Wide, [switch]$Tiles,
      [Parameter(Mandatory)][string]$Directory,
      [Parameter(Mandatory)][string]$ManifestHash,
      [Parameter(Mandatory)][switch]$Disposable)
$ErrorActionPreference = 'Stop'
$manifest = Join-Path $Directory 'cases.json'
if (!$Disposable -or (Get-FileHash -LiteralPath $manifest).Hash -ne $ManifestHash) {
    throw 'Require generated cases and pinned manifest'
}
$cases = Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json
if ($Tiles) { $Wide = $true }
if ($Wide -and !$Sparse) {throw 'Wide requires Sparse'}
$names = if ($Tiles) { 'small,tile,full,indexed' } elseif ($Wide) { 'opaque,transparent,gear,board' } elseif ($Sparse) { 'plain,icon,declared,large' } else { 'scratch,directory,empty,synthetic,readonly' }
if (($cases.case -join ',') -cne $names -or $cases.Count -ne $names.Split(',').Count) {throw 'Case mismatch'}
$mounted = @()
try {
foreach ($case in $cases) {
    $dir = Join-Path $Directory $case.case
    $path = Join-Path $dir 'trial.vhd'
    $expected = $case.sha
    $length = if ($Sparse) { [int]$case.sectors * 512 } else { 13312 }
    $passes = if ($Sparse) { 1 } else { 1,2 }
    foreach ($pass in $passes) {
        $copy = Join-Path $dir "after-$pass.vhd"
        if ((Test-Path -LiteralPath $copy) -or (Get-Item -LiteralPath $path).Length -ne (4MB+512) -or
            (Get-FileHash -LiteralPath $path).Hash -ne $expected) {throw 'Require fresh, matching VHD'}
        Write-Output "$($case.case) pass $pass"
        if ((Get-DiskImage -ImagePath $path).Attached) {throw 'Already attached'}
        $image = Mount-DiskImage -ImagePath $path -StorageType VHD -Access ReadWrite -PassThru
        try {
            $disk = $image | Get-Disk
            if (@($disk).Count -ne 1 -or $disk.IsReadOnly -or $disk.IsBoot -or $disk.IsSystem -or
                $disk.Size -ne 4MB -or $disk.PartitionStyle -ne 'GPT' -or [guid]$disk.Guid -ne [guid]$case.disk) {
                throw 'Unexpected virtual disk'
            }
            $part = @($disk | Get-Partition | Where-Object { [guid]$_.Guid -eq [guid]$case.part })
            if ($part.Count -ne 1 -or $part[0].Offset -ne 1MB -or $part[0].Size -ne $length -or
                [guid]$part[0].GptType -ne [guid]'ebd0a0a2-b9e5-4433-87c0-68b6b72699c7') {throw 'Partition mismatch'}
            $volume = $part[0] | Get-Volume
            if (@($volume).Count -ne 1 -or $volume.FileSystemLabel -cne 'MOUNTWEAZLE' -or
                $volume.FileSystem -ne 'FAT' -or $volume.Path -notmatch '^\\\\\?\\Volume\{[0-9a-fA-F-]+\}\\$') {
                throw 'Unexpected volume'
            }
            if ($Sparse) {
                $temp = $volume.Path + 'MWTEMP.TMP'
                if ($Wide) {
                    $temp = $volume.Path + 'MountWeazle diagnostic editor temporary replacement file for testing a second directory sector.tmp'
                }
                $payload = [Text.Encoding]::ASCII.GetBytes(('x' * 4096))
                $file = [IO.File]::Open($temp, 'CreateNew', 'Write', 'None')
                try {
                    $file.Write($payload, 0, $payload.Length)
                    $file.Flush($true)
                } finally { $file.Dispose() }
                if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($temp)) -cne
                    [Convert]::ToBase64String($payload)) {throw 'Scratch mismatch'}
                if ($Wide) {
                    $bench = $volume.Path + 'BENCH.INI'
                    if ([IO.File]::ReadAllText($bench) -cne "head_settle_ms=4`n") {throw 'Wrong profile'}
                    $bytes = [Text.Encoding]::ASCII.GetBytes("head_settle_ms=5`n")
                    $editor = [IO.File]::Open($bench, 'Open', 'Write', 'None')
                    try {
                        $editor.Write($bytes, 0, $bytes.Length)
                        $editor.Flush($true)
                    } finally { $editor.Dispose() }
                    if ([IO.File]::ReadAllText($bench) -cne "head_settle_ms=5`n") {throw 'Wrong edit'}
                }
                $mounted += $path
                Write-Output "$($case.case) $($volume.DriveLetter) verified scratch"
                continue
            }
            $profile = $volume.Path + 'BENCH.INI'
            $original = [Text.Encoding]::ASCII.GetBytes("head_settle_ms=4`n")
            $edited = [Text.Encoding]::ASCII.GetBytes("head_settle_ms=5`n")
            if ($pass -eq 1) {
                if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($profile)) -cne
                    [Convert]::ToBase64String($original)) {throw 'Unexpected initial profile'}
                $file = [IO.File]::Open($profile, 'Open', 'Write', 'None')
                try {
                    $file.Write($edited, 0, $edited.Length)
                    $file.Flush($true)
                } finally { $file.Dispose() }
            }
            Start-Sleep -Seconds 5
            if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($profile)) -cne
                [Convert]::ToBase64String($edited)) {throw 'Edit mismatch'}
            Write-Output "Verified $($volume.FileSystemLabel) profile"
        } finally {
            if ($path -notin $mounted) { Dismount-DiskImage -ImagePath $path | Out-Null }
        }
        if ((Get-DiskImage -ImagePath $path).Attached) {throw 'Still attached'}
        [IO.File]::Copy($path, $copy, $false)
        $expected = (Get-FileHash -LiteralPath $copy).Hash
        Write-Output 'Detached and captured'
    }
}
if ($Sparse) {
    Write-Output 'Ready for visual inspection'
    foreach ($second in 1..150) {
        if (Test-Path -LiteralPath (Join-Path $Directory 'done')) { break }
        Start-Sleep -Seconds 1
    }
}
} finally {
    $failures = @()
    foreach ($path in $mounted) {
        try {
            Dismount-DiskImage -ImagePath $path | Out-Null
            if ((Get-DiskImage -ImagePath $path).Attached) {throw 'Still attached'}
            Write-Output "Detached $path"
        } catch { $failures += $path }
    }
    if ($failures.Count) {throw "Check detach for $failures"}
}
