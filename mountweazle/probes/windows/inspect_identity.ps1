# SPDX-License-Identifier: MIT
# No disk handles, volume discovery, mounting or device configuration.
# Without -SelfTest require both exact PnP paths from a reviewed device tree.
[CmdletBinding(DefaultParameterSetName='Fixture')]
param(
    [Parameter(Mandatory, ParameterSetName='Fixture')][switch]$SelfTest,
    [Parameter(Mandatory, ParameterSetName='Live')][string]$StorageInstance,
    [Parameter(Mandatory, ParameterSetName='Live')][string]$UsbInstance
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Read-IdentityChain([string]$Leaf, [string]$Root, [scriptblock]$Lookup) {
    if ($Leaf -notmatch '^(USBSTOR|SCSI)\\[^\\]+\\[^\\]+$' -or
        $Root -notmatch '^USB\\VID_[0-9A-F]{4}&PID_[0-9A-F]{4}\\[^\\]+$' -or
        ($Leaf + $Root) -match '[*?\[\]\x00-\x1f]') { throw 'Require exact storage and USB paths' }
    $seen = @{}
    $nodes = @()
    $id = $Leaf
    for ($i = 0; $i -lt 8; $i++) {
        if (!$id -or $id -match '[*?\[\]\x00-\x1f]' -or $seen.ContainsKey($id)) {
            throw 'Missing, ambiguous or cyclic device ancestry'
        }
        $seen[$id] = $true
        $matchesFound = @(& $Lookup $id)
        if ($matchesFound.Count -ne 1 -or $null -eq $matchesFound[0] -or $matchesFound[0].Id -ne $id) {
            throw 'Device absent or ambiguous'
        }
        $node = $matchesFound[0]
        $nodes += [pscustomobject]@{
            Class = $node.Class
            Service = $node.Service
            Driver = $node.Driver
            Hardware = @($node.Hardware)
            Compatible = @($node.Compatible)
            Status = $node.Status
        }
        if ($id -eq $Root) {
            $ids = @($nodes[0].Hardware) + @($nodes[0].Compatible)
            return [pscustomobject]@{
                Schema = 1
                GenSFloppy = [bool]($ids -match '(^|\\)GenSFloppy$')
                GenDisk = [bool]($ids -match '(^|\\)GenDisk$')
                Nodes = $nodes
            }
        }
        if ($id -match '^USB\\VID_[0-9A-F]{4}&PID_[0-9A-F]{4}\\') {
            throw 'Different physical USB parent'
        }
        $id = $node.Parent
    }
    throw 'USB parent not found within eight levels'
}

if ($PSCmdlet.ParameterSetName -eq 'Fixture') {
    if (!$SelfTest) { throw 'Use -SelfTest for offline fixtures' }
    # Keep the simulated parent independent of the requested $Root in the caller scope.
    $fixtureUsb = 'USB\VID_0000&PID_0000\PRIVATE'
    $leaf = 'USBSTOR\DiskFixture\PRIVATE&0'
    $fixtureLookup = {
        param($id)
        [pscustomobject]@{Id=$id; Parent=$fixtureUsb; Hardware=@('USBSTOR\DiskFixture')
            Compatible=@($kind); Status='OK'; Service='fixture'; Driver='fixture'; Class='fixture'}
    }
    foreach ($kind in 'USBSTOR\GenSFloppy','GenDisk','Unknown') {
        $result = Read-IdentityChain $leaf $fixtureUsb $fixtureLookup
        if ($result.GenDisk -ne ($kind -eq 'GenDisk') -or
            $result.GenSFloppy -ne ($kind -eq 'USBSTOR\GenSFloppy') -or
            $result.Nodes.Count -ne 2 -or ($result | ConvertTo-Json -Depth 6) -match 'PRIVATE') {
            throw 'Fixture classification or redaction failed'
        }
    }
    $bad = @(
        { Read-IdentityChain ($leaf+'*') $fixtureUsb $fixtureLookup },
        { Read-IdentityChain $leaf ($fixtureUsb+'2') $fixtureLookup },
        { Read-IdentityChain $leaf $fixtureUsb {param($id) & $fixtureLookup $id; & $fixtureLookup $id} },
        { Read-IdentityChain $leaf $fixtureUsb {param($id) $n = & $fixtureLookup $id; $n.Parent=$id; $n} },
        { Read-IdentityChain $leaf $fixtureUsb {param($id) $null} }
    )
    $expected = @(
        'Require exact storage and USB paths',
        'Different physical USB parent',
        'Device absent or ambiguous',
        'Missing, ambiguous or cyclic device ancestry',
        'Device absent or ambiguous'
    )
    for ($case = 0; $case -lt $bad.Count; $case++) {
        $reason = $null
        try { & $bad[$case] | Out-Null } catch { $reason = $_.Exception.Message }
        if ($reason -ne $expected[$case]) {
            throw "Fixture $case expected '$($expected[$case])', got '$reason'"
        }
    }
    'PASS: 3 synthetic identity cases and 5 rejected paths. No device queries.'
    return
}

$readNode = {
    param($id)
    $devices = @(Get-PnpDevice -PresentOnly -InstanceId $id -ErrorAction Stop)
    if ($devices.Count -ne 1 -or $devices[0].InstanceId -ne $id) { throw 'Device changed' }
    $props = @{}
    foreach ($p in Get-PnpDeviceProperty -InstanceId $id -ErrorAction Stop) {
        if ($p.InstanceId -ne $id) { throw 'Property owner changed' }
        $props[$p.KeyName] = $p.Data
    }
    [pscustomobject]@{
        Id=$id; Parent=$props['DEVPKEY_Device_Parent']; Class=$devices[0].Class
        Service=$props['DEVPKEY_Device_Service']; Driver=$props['DEVPKEY_Device_DriverVersion']
        Status=[string]$devices[0].Status; Hardware=$props['DEVPKEY_Device_HardwareIds']
        Compatible=$props['DEVPKEY_Device_CompatibleIds']
    }
}
$report = Read-IdentityChain $StorageInstance $UsbInstance $readNode
[pscustomobject]@{
    WindowsBuild=[Environment]::OSVersion.Version.ToString()
    ObservedUtc=[DateTime]::UtcNow.ToString('o')
    Observation=$report
} | ConvertTo-Json -Depth 7
