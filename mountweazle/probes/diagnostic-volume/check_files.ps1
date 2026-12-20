# SPDX-License-Identifier: MIT
# Fixed, synthetic file expectations only. No disk discovery or mount operations.
param(
    [Parameter(Mandatory)][string]$Root,
    [Parameter(Mandatory)][ValidateSet('valid', 'rejected', 'broken-chain', 'lost-seal')][string]$Scenario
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
$status = "fixture=RAM`r`nsnapshot=1`r`n"
if ($Scenario -eq 'broken-chain') { $status += "recovery=directory`r`n" }
if ($Scenario -eq 'lost-seal') { $status += "recovery=staging`r`n" }
Assert-FixtureFile 'STATUS.TXT' ($ascii.GetBytes($status))
Assert-FixtureFile 'ACTIVE.INI' ($ascii.GetBytes($active))
if ($Scenario -in @('broken-chain', 'lost-seal')) {
    Assert-FixtureFile 'CONFIG.INI' ([byte[]]@())
    Assert-FixtureFile 'COMMAND.INI' ([byte[]]@())
    if ([IO.Directory]::GetFiles($Root, 'BENCH.INI').Length -ne 0) {
        throw 'Stale profile after staging recovery'
    }
} else {
    Assert-FixtureFile 'CONFIG.INI' ($ascii.GetBytes($common + "profile=bench`n"))
    Assert-FixtureFile 'COMMAND.INI' ($ascii.GetBytes("[command]`noperation=status`n"))
    Assert-FixtureFile 'BENCH.INI' ($ascii.GetBytes($profile))
}
Assert-FixtureFile 'REPORTS\RESULT.TXT' ([byte[]]@())
Assert-FixtureFile 'REPORTS\CONFIG.ERR' ($ascii.GetBytes($message))
Assert-FixtureFile 'REPORTS\SNAPSHOT.BIN' ([byte[]](0x4d,0x57,0x53,0x31,1,0,0,0,1,0,0,0))
# One synthetic controller fault survives a burst of nine routine resets.
# The depth-eight ring holds seven entries. Two routine arrivals are lost.
$stats = @(
    'MWST1 hex per boot'
    'pool,erase_starts,batches,events,dropped,min_batch,max_batch'
    'critical,00000000,00000001,00000001,00000000,00000001,00000001'
    'routine,00000000,00000001,00000007,00000002,00000007,00000007'
    ''
) -join "`r`n"
$events = @(
    'MWLOG1 gen=00000001 omitted=00000000'
    'id,boot,seq,uptime_us'
    '0003,00000001,0000000A,000000000000000A'
    ''
) -join "`r`n"
Assert-FixtureFile 'REPORTS\STATS.TXT' ($ascii.GetBytes($stats))
Assert-FixtureFile 'REPORTS\EVENTS.LOG' ($ascii.GetBytes($events))
Write-Output "Verified $Scenario staging, active settings, rejection report, snapshot and journal reports."
