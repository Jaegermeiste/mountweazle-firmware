# SPDX-License-Identifier: MIT
# Fixed, synthetic file expectations only. No disk discovery or mount operations.
param(
    [Parameter(Mandatory)][string]$Root,
    [Parameter(Mandatory)][ValidateSet('valid', 'rejected')][string]$Scenario
)
$ErrorActionPreference = 'Stop'

function Assert-FixtureFile([string]$Name, [AllowEmptyCollection()][byte[]]$ExpectedBytes) {
    $path = [IO.Path]::Combine($Root, $Name)
    $actual = [IO.File]::ReadAllBytes($path)
    if ($actual.Length -ne $ExpectedBytes.Length -or
        [Convert]::ToBase64String($actual) -cne [Convert]::ToBase64String($ExpectedBytes)) {
        throw "Unexpected synthetic file contents in $Name"
    }
}

$ascii = [Text.Encoding]::ASCII
$common = "[system]`nschema_version=1`n[drive_a]`nphysical_unit=0`ninstance_id=fixture`n"
$active = $common + "profile=old`n[profile.old]`nhead_settle_ms=3`n"
$profile = "head_settle_ms=4`n"
$message = ''
if ($Scenario -eq 'rejected') {
    $profile = "head_settle_ms=9`n"
    $message = "Outside drive limits.`r`n"
}
Assert-FixtureFile 'STATUS.TXT' ($ascii.GetBytes("fixture=RAM`r`nsnapshot=1`r`n"))
Assert-FixtureFile 'ACTIVE.INI' ($ascii.GetBytes($active))
Assert-FixtureFile 'CONFIG.INI' ($ascii.GetBytes($common + "profile=bench`n"))
Assert-FixtureFile 'BENCH.INI' ($ascii.GetBytes($profile))
Assert-FixtureFile 'REPORTS\CONFIG.ERR' ($ascii.GetBytes($message))
Assert-FixtureFile 'REPORTS\SNAPSHOT.BIN' ([byte[]](0x4d,0x57,0x53,0x31,1,0,0,0,1,0,0,0))
Write-Output "Verified $Scenario staging, active settings, rejection report and snapshot identity."
