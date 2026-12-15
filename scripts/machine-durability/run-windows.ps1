# SPDX-License-Identifier: MIT OR Apache-2.0
<#
.SYNOPSIS
  The Machine durability test on Windows/NTFS: write on a Hyper-V Windows guest, cut its power the
  moment the host has seen N acknowledgements, boot it, and check every acknowledged file.

.DESCRIPTION
  The NTFS counterpart of the blob half of run.ps1, with the same guest binary (machine_vm_blob, built
  for x86_64-pc-windows-msvc with -C target-feature=+crt-static) and the same rules:
    std-synced     write, flush, rename, flush the directory   must HOLD (the positive control)
    std-unsynced   a plain write, no flush                     the KNOWN-BAD CONTROL: must LOSE
    every other    MEASURED: HELD or LOST is the finding; a matrix row only for one that HELD in every
                   cycle with both controls as required (persistant_opendal::machine)
  Image: build-windows-image.ps1. It only stops or removes the VM it created.

  What a pass does NOT show: host power loss, the physical disk's own cache, torn sector writes, other
  Windows versions and filesystems than the guest's NTFS, remote object stores.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$BlobBinary,
    [Parameter(Mandatory)][string]$StateDir,
    [string[]]$Backends = @('std-synced', 'opendal-fs', 'opendal-fs-atomic', 'opendal-fs-create', 'opendal-fs-sync-write', 'opendal-fs-sync-replace', 'opendal-fs-sync-delete', 'opendal-fs-sync-append', 'opendal-fs-sync-kv'),
    [int]$Cycles = 3,
    [int]$ControlCycles = 3,
    [int]$AckTarget = 300,
    [string]$Switch = 'Default Switch',
    [string]$ResultFile = '',
    [string]$MatrixFile = ''
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$base = Join-Path $StateDir 'base-windows.vhdx'
$stateKey = Join-Path $StateDir 'id_pa_windows'
foreach ($p in $BlobBinary, $base, $stateKey) { if (-not (Test-Path $p)) { throw "missing $p" } }
$work = Join-Path $StateDir 'run'
New-Item -ItemType Directory -Force -Path $work | Out-Null
# OpenSSH refuses a key another account can read: a copy for this account only.
$key = Join-Path $work "id_$PID"
Copy-Item -Force $stateKey $key
& icacls $key /inheritance:r /grant:r "$(whoami):(F)" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "could not restrict the ACL of $key" }

$vm = "pa-durability-win-$PID"
$script:Guest = $null
# The guest's host key is recorded at the first contact and required from then on, across its reboots
# and address changes (HostKeyAlias names the VM, not the address).
$knownHosts = Join-Path $work "known_hosts_$PID"
$sshOpts = @('-i', $key, '-o', 'StrictHostKeyChecking=accept-new', '-o', "UserKnownHostsFile=$knownHosts",
    '-o', "HostKeyAlias=$vm", '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5', '-o', 'LogLevel=ERROR')
$results = [System.Collections.Generic.List[object]]::new()
$failures = [System.Collections.Generic.List[string]]::new()
$exe = 'C:\pa\machine_vm_blob.exe'

function Invoke-Guest([string]$Command) {
    $ErrorActionPreference = 'Continue'
    $out = & ssh @sshOpts "Administrator@$script:Guest" $Command 2>&1 | ForEach-Object { "$_" }
    @{ Code = $LASTEXITCODE; Out = ($out -join "`n") }
}

function Wait-Guest([int]$Seconds = 600) {
    # The address the guest reports over Hyper-V's KVP channel, asked of THIS VM only.
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        $ip = @((Get-VMNetworkAdapter -VMName $vm).IPAddresses) |
            Where-Object { $_ -match '^\d+\.\d+\.\d+\.\d+$' -and $_ -notlike '169.254.*' } | Select-Object -First 1
        if ($ip) {
            $script:Guest = $ip
            if ((Invoke-Guest 'ver').Code -eq 0) { return }
        }
        Start-Sleep -Seconds 3
    }
    throw "the guest did not accept SSH within $Seconds s (address: $script:Guest)"
}

function Start-PowerCut([string]$Backend, [string]$Dir, [int]$Target) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new('ssh')
    $psi.Arguments = (($sshOpts + @("Administrator@$script:Guest", "$exe write $Backend $Dir")) | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.UseShellExecute = $false
    $proc = [System.Diagnostics.Process]::Start($psi)
    $seen = 0
    try {
        while ($null -ne ($line = $proc.StandardOutput.ReadLine())) {
            if ($line -match '^acked (\d+)$') {
                $seen = [int]$Matches[1] + 1
                if ($seen -ge $Target) { break }
            }
        }
        if ($seen -lt $Target) {
            throw "the writer stopped after $seen acknowledgements: $($proc.StandardError.ReadToEnd())"
        }
        Stop-VM -Name $vm -TurnOff -Force   # power off: guest memory is discarded, nothing is flushed
    } finally {
        if (-not $proc.HasExited) { $proc.Kill() }
        $proc.Dispose()
    }
    $seen
}

function Add-Result([string]$Backend, [int]$Cycle, [string]$Verdict, [string]$Detail) {
    $results.Add([pscustomobject]@{ test = 'powercut'; backend = $Backend; cycle = $Cycle; verdict = $Verdict; detail = $Detail })
    Write-Host ("{0,-24} cycle {1}: {2}  {3}" -f $Backend, $Cycle, $Verdict, $Detail)
}

function Get-Count([string]$Backend, [string]$Verdict) {
    @($results | Where-Object { $_.backend -eq $Backend -and $_.verdict -like $Verdict }).Count
}

$disk = Join-Path $work "$vm.vhdx"
Copy-Item $base $disk
try {
    $null = New-VM -Name $vm -Generation 2 -MemoryStartupBytes 4GB -VHDPath $disk -SwitchName $Switch -Path $work
    Set-VM -Name $vm -AutomaticCheckpointsEnabled $false -ProcessorCount 2 -StaticMemory
    Start-VM -Name $vm
    Wait-Guest
    $ErrorActionPreference = 'Continue'
    & scp @sshOpts $BlobBinary "Administrator@${script:Guest}:C:/pa/machine_vm_blob.exe" 2>&1 | Out-Null
    $scp = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($scp -ne 0) { throw 'could not copy the guest binary' }
    $r = Invoke-Guest "$exe"
    if ($r.Out -notmatch 'usage') { throw "the guest binary does not run: exit $($r.Code): $($r.Out)" }
    Write-Host "guest: $((Invoke-Guest 'ver').Out.Trim()); filesystem of C: $((Invoke-Guest 'fsutil fsinfo volumeinfo C: | findstr /C:\"File System Name\"').Out.Trim())"

    $plan = @()
    foreach ($b in $Backends) {
        $role = if ($b -eq 'std-synced') { 'hold' } else { 'measure' }
        for ($i = 1; $i -le $Cycles; $i++) { $plan += , @($b, $i, $role) }
    }
    for ($i = 1; $i -le $ControlCycles; $i++) { $plan += , @('std-unsynced', $i, 'control') }
    foreach ($step in $plan) {
        $backend, $i, $role = $step
        $dir = "C:\pa\d\c_$($backend.Replace('-', '_'))_$i"
        # A fresh store, flushed to the disk first, so only the writes under test are at risk.
        $r = Invoke-Guest "mkdir $dir && powershell -NoProfile -Command Write-VolumeCache C"
        if ($r.Code -ne 0) { throw "could not prepare $dir`: $($r.Out)" }
        $seen = Start-PowerCut $backend $dir $AckTarget
        Start-VM -Name $vm
        Wait-Guest
        $c = Invoke-Guest "$exe check $backend $dir $seen"
        # After two unclean boots in a row Windows takes the boot for broken and stops at its recovery
        # menu. A CLEAN restart after each check starts the next cut from a boot that ended well. (Do not
        # turn recovery off with bcdedit over ssh: the host's antivirus rightly takes that command line
        # for ransomware.)
        Stop-VM -Name $vm -Force   # a shutdown through the guest, not a power cut
        Start-VM -Name $vm
        Wait-Guest
        if ($c.Code -notin 0, 1) {
            $failures.Add("$backend cycle ${i}: checker exit $($c.Code): $($c.Out)")
            Add-Result $backend $i 'ERROR' $c.Out
        } elseif ($role -eq 'control') {
            if ($c.Code -eq 1) { Add-Result $backend $i 'LOST (as the control must)' $c.Out }
            else { Add-Result $backend $i 'held (control did not lose)' $c.Out }
        } elseif ($c.Code -eq 0) {
            Add-Result $backend $i 'HELD' "$seen acknowledged, $($c.Out)"
        } else {
            if ($role -eq 'hold') { $failures.Add("$backend cycle ${i}: acknowledged $seen, $($c.Out)") }
            Add-Result $backend $i 'LOST' $c.Out
        }
    }
    if ($ControlCycles -gt 0 -and (Get-Count 'std-unsynced' 'LOST*') -eq 0) {
        $failures.Add("the known-bad control (std-unsynced) lost nothing in $ControlCycles cycles: the harness cannot show a loss, so no result above counts")
    }
    if ($MatrixFile) {
        $header = $null
        $lines = [System.Collections.Generic.List[string]]::new()
        foreach ($b in $Backends) {
            if ($b -eq 'std-synced') { continue }
            $r = Invoke-Guest ("$exe row backend=$b cycles=$(Get-Count $b '*') held=$(Get-Count $b 'HELD') errors=$(Get-Count $b 'ERROR') acked=$AckTarget " +
                "synced_cycles=$(Get-Count 'std-synced' '*') synced_held=$(Get-Count 'std-synced' 'HELD') " +
                "unsynced_cycles=$(Get-Count 'std-unsynced' '*') unsynced_lost=$(Get-Count 'std-unsynced' 'LOST*')")
            if ($r.Code -ne 0) { $failures.Add("matrix row for ${b}: exit $($r.Code): $($r.Out)"); continue }
            $out = @($r.Out -split "`n" | ForEach-Object { $_.TrimEnd("`r") } | Where-Object { $_ -ne '' })
            if ($out.Count -ge 2) { if (-not $header) { $header = $out[0] }; $lines.Add($out[1]) }
        }
        if ($lines.Count -gt 0) {
            $head = @(
                '# blob.durable and kv.durability.machine rows measured by run-windows.ps1: a Hyper-V guest (Windows Server 2025 evaluation, Core, NTFS) power-cut on one machine.',
                '# Written by scripts/machine-durability/run-windows.ps1 from the guest binary; never edited by hand. Rows carry no run id, so two agreeing runs give the same rows.',
                "# machine: $env:COMPUTERNAME; run: $(if ($env:GITHUB_RUN_ID) { $env:GITHUB_RUN_ID } else { 'local' }); commit: $(if ($env:GITHUB_SHA) { $env:GITHUB_SHA } else { (& git rev-parse HEAD) }); generated: $((Get-Date).ToUniversalTime().ToString('s'))Z",
                $header)
            [IO.File]::WriteAllText($MatrixFile, ((@($head) + $lines) -join "`n") + "`n", [Text.UTF8Encoding]::new($false))
            Write-Host "wrote $($lines.Count) row(s) to $MatrixFile"
        }
    }
} finally {
    if (Get-VM -Name $vm -ErrorAction SilentlyContinue) {
        Stop-VM -Name $vm -TurnOff -Force -ErrorAction SilentlyContinue
        Remove-VM -Name $vm -Force
    }
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue (Join-Path $work $vm)
    Remove-Item -Force -ErrorAction SilentlyContinue $disk, $key, $knownHosts
}
if ($ResultFile) { $results | ConvertTo-Json -Depth 4 | Set-Content -Path $ResultFile }
if ($failures.Count -gt 0) {
    $failures | ForEach-Object { Write-Host "FAIL: $_" }
    exit 1
}
Write-Host "machine durability (NTFS): all $($results.Count) checks done"
