# SPDX-License-Identifier: MIT OR Apache-2.0
<#
.SYNOPSIS
  The Machine durability test (kv.durability.machine): write on a Hyper-V Gen2 Linux guest, cut the
  guest's power the moment the host has seen N acknowledgements, boot it, and check that every
  acknowledged key is there. Then fill a small disk and check that the write fails loudly.

.DESCRIPTION
  Backends (the names `machine_vm` takes):
    sqlite      SQLite WAL, synchronous=FULL           must HOLD every acknowledged key
    postgres    PostgreSQL defaults in the guest       must HOLD
    mysql       MySQL/InnoDB defaults in the guest     must HOLD
    sqlite-off  SQLite synchronous=OFF                 the KNOWN-BAD CONTROL: must LOSE keys in at
                                                       least one cycle, or the harness proves nothing

  With -BlobBinary (machine_vm_blob; blob.durable, files instead of keys), the same cut is made on:
    std-synced         write+fsync, rename, fsync the directory    must HOLD (the positive control)
    std-unsynced       a plain write, no sync                      the KNOWN-BAD CONTROL: must LOSE
    opendal-fs         OpendalBlob::fs, write                      MEASURED: HELD or LOST is the finding;
    opendal-fs-atomic  OpendalBlob::fs + atomic_write_dir          neither fails the run, but a row
                                                                   `blob.durable` is recorded only for one
                                                                   that HELD in every cycle, with both
                                                                   controls passing in the same run
    opendal-fs-create  atomic_write_dir + sync_directories(),      MEASURED, the same way
                       create_exclusive in new subdirectories
    opendal-fs-sync-write / -sync-replace / -sync-delete           MEASURED, the same way: the same
                       store cut during write, replace_atomic, and delete (check wants the file absent)
    opendal-fs-sync-append                                        MEASURED, the same way: the same
                       store cut during append, 20 records to a file (check wants every acknowledged
                       record whole in its place)
    opendal-fs-sync-kv                                            MEASURED, the same way: the
                       key-value store (KvOnBlob) over that store, cut during put (kv.durability.machine)

  With -RedisBinary (machine_vm_redis, the guest's apt redis-server):
    redis       appendonly yes, appendfsync always     must HOLD every acknowledged key
    redis-off   appendonly yes, appendfsync no         the KNOWN-BAD CONTROL: must LOSE in at least one cycle
  (Valkey is not cut: its AOF is the same code; say so if that ever stops being true.) NOT RUN as of this
  writing: the image needs rebuilding for redis-server (guest-user-data.yaml), and the first run is the test.

  Each cycle uses a fresh database, so keys from an earlier cycle cannot satisfy a later check. The
  host learns of an acknowledgement when the line `acked N` arrives over SSH, so what it checks is
  "every key the host had seen acknowledged"; more may have been acknowledged in the guest.

  Needs the "Hyper-V Administrators" group, the image from build-image.ps1, and the Linux
  machine_vm binary (cargo build --release --example machine_vm --features sqlite,mysql on a glibc
  no newer than the guest's, i.e. Ubuntu 24.04). It only ever stops or deletes the VM it created, and
  `pa-durability-run-<PID>` VMs left by a run that is no longer alive.

  What a pass does NOT show (stated in docs/DESIGN-DURABILITY-MACHINE.md section 4): the physical
  disk's own cache and host power loss, NTFS and Windows flush behaviour, torn sector writes, and
  remote object stores. The guest power cut discards guest memory; the host stays up.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Binary,
    [string]$StateDir = 'C:\ProgramData\persistant-machine-durability',
    [string]$WorkDir = (Join-Path $env:TEMP 'persistant-machine-durability'),
    [string[]]$Backends = @('sqlite', 'postgres', 'mysql'),
    # blob.durable: the Linux machine_vm_blob binary, and which of its backends to cut. Empty = no blob step.
    [string]$BlobBinary = '',
    [string[]]$BlobBackends = @('std-synced', 'opendal-fs', 'opendal-fs-atomic', 'opendal-fs-create', 'opendal-fs-sync-write', 'opendal-fs-sync-replace', 'opendal-fs-sync-delete', 'opendal-fs-sync-append', 'opendal-fs-sync-kv'),
    [int]$BlobCycles = 3,
    [int]$BlobControlCycles = 3,
    # Redis: the Linux machine_vm_redis binary (crates/persistant-redis/examples/machine_vm_redis.rs). Empty = no Redis
    # step. `redis` is the server with appendonly yes + appendfsync always (must HOLD); `redis-off` is appendfsync no
    # (the KNOWN-BAD CONTROL: must LOSE in at least one cycle, or the Redis step proves nothing).
    [string]$RedisBinary = '',
    [int]$RedisCycles = 3,
    [int]$RedisControlCycles = 3,
    [int]$Cycles = 5,
    [int]$ControlCycles = 4,
    [int]$AckTarget = 300,
    [string]$ResultFile = '',
    # With -BlobBinary: where to write the matrix rows for `blob.durable` (matrix/opendal-machine.tsv's format).
    [string]$MatrixFile = ''
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$StateKey = Join-Path $StateDir 'id_pa'
$Base = Join-Path $StateDir 'base.vhdx'
foreach ($p in $Binary, $StateKey, $Base) { if (-not (Test-Path $p)) { throw "missing $p" } }
. (Join-Path $PSScriptRoot 'Remove-OrphanVm.ps1')
# Before Get-VM: an orphan with a wiped configuration makes every Get-VM throw. A failure here is only
# a warning, so the Get-VM check below still gives the permissions message.
try { Remove-OrphanVm } catch { Write-Warning "orphaned VM cleanup failed: $($_.Exception.Message)" }
try { $null = Get-VM -ErrorAction Stop } catch {
    throw "Hyper-V is not usable by $(whoami): add the account to 'Hyper-V Administrators' and start a new session. ($($_.Exception.Message))"
}

# OpenSSH on Windows refuses a private key whose owner is not the current user (or Administrators/SYSTEM)
# or that another account can read: "UNPROTECTED PRIVATE KEY FILE" / "Bad owner or permissions", exit
# 255, which Wait-Guest would retry until its timeout. The state directory's key belongs to whoever
# built the image and is readable by the runner account, so use a copy owned by this account, with
# an ACL for this account only.
New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
$Key = Join-Path $WorkDir "id_pa_$PID"
Copy-Item -Force $StateKey $Key
& icacls $Key /inheritance:r /grant:r "$(whoami):(F)" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "could not restrict the ACL of $Key" }

$VmName = "pa-durability-run-$PID"
# The guest's address. NOT its DNS name: the Default Switch keeps the name of the provisioning VM (same
# hostname, another address) and answers with that, so port 22 times out. Found from the VM's own
# adapter instead (Resolve-GuestAddress). The name is never connected to (see Wait-Guest); it is only the
# value shown in diagnostics until an address is found.
$Guest = 'pa-durability.mshome.net'
$SshOpts = @('-i', $Key, '-o', 'StrictHostKeyChecking=no', '-o', 'UserKnownHostsFile=NUL',
    '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5', '-o', 'LogLevel=ERROR')
$script:LastSsh = ''
$results = [System.Collections.Generic.List[object]]::new()
$failures = [System.Collections.Generic.List[string]]::new()

function Resolve-GuestAddress {
    # 1. the address the guest reports over the Hyper-V KVP channel (needs hv_kvp_daemon in the guest);
    # 2. else the host's neighbor table entry for the VM adapter's MAC (the guest's DHCP and ARP traffic
    #    put it there). Sets $script:Guest when one is found; returns it, or $null.
    $nic = Get-VMNetworkAdapter -VMName $VmName -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $nic) { return $null }
    $ip = @($nic.IPAddresses) | Where-Object { $_ -match '^\d+\.\d+\.\d+\.\d+$' } | Select-Object -First 1
    if (-not $ip -and $nic.MacAddress) {
        $mac = ($nic.MacAddress -replace '(..)(?!$)', '$1-')
        $n = Get-NetNeighbor -AddressFamily IPv4 -ErrorAction SilentlyContinue |
            Where-Object { $_.LinkLayerAddress -eq $mac -and $_.State -notin 'Unreachable', 'Incomplete' } |
            Select-Object -First 1
        if ($n) { $ip = $n.IPAddress }
    }
    if ($ip) { $script:Guest = $ip }
    $ip
}

function Write-VmDiagnostics {
    # What a person needs to see why the guest is not reachable. Never throws.
    $ErrorActionPreference = 'Continue'
    Write-Host '--- guest unreachable: diagnostics ---'
    Get-VM -Name $VmName | Format-List Name, State, Status, Uptime, Heartbeat | Out-String | Write-Host
    $nic = Get-VMNetworkAdapter -VMName $VmName
    $nic | Format-List Name, MacAddress, SwitchName, Status, IPAddresses | Out-String | Write-Host
    Get-NetNeighbor -AddressFamily IPv4 | Where-Object { $_.State -ne 'Unreachable' } |
        Format-Table IPAddress, LinkLayerAddress, State, InterfaceAlias | Out-String | Write-Host
    Write-Host "name $Guest resolves to: $((Resolve-DnsName pa-durability.mshome.net -Type A -ErrorAction SilentlyContinue | ForEach-Object IPAddress) -join ', ')"
    Write-Host "using address: $Guest"
    Write-Host "last ssh attempt output: $script:LastSsh"
    Write-Host 'TCP port 22:'
    Test-NetConnection -ComputerName $Guest -Port 22 -WarningAction SilentlyContinue |
        Format-List ComputerName, RemoteAddress, TcpTestSucceeded, PingSucceeded, SourceAddress, InterfaceAlias |
        Out-String | Write-Host
    Write-Host 'firewall profiles:'
    Get-NetFirewallProfile | Format-Table Name, Enabled, DefaultOutboundAction | Out-String | Write-Host
    Write-Host 'ssh -vvv (stderr):'
    (& ssh @SshOpts '-vvv' "pa@$Guest" true 2>&1 | ForEach-Object { "$_" } | Select-Object -Last 40) -join "`n" | Write-Host
}

function Invoke-Guest([string]$Command) {
    # Returns @{ Code; Out } of a command run in the guest as user pa.
    # Windows PowerShell 5.1 turns native stderr into terminating errors under 'Stop'; keep it as text.
    $ErrorActionPreference = 'Continue'
    $out = & ssh @SshOpts "pa@$Guest" $Command 2>&1 | ForEach-Object { "$_" }
    $script:LastSsh = "exit ${LASTEXITCODE}: $($out -join ' | ')"
    @{ Code = $LASTEXITCODE; Out = ($out -join "`n") }
}

function Wait-Guest([int]$Seconds = 300) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        # No ssh until THIS VM's adapter has an address: another VM built from the same image answers
        # to the same DNS name with the same key (runs 48084083330, 48355907995, 48454847495).
        if (Resolve-GuestAddress) {
            $r = Invoke-Guest 'true'
            if ($r.Code -eq 0) { return }
        }
        Start-Sleep -Seconds 3
    }
    Write-VmDiagnostics
    throw "the guest did not accept SSH within $Seconds s"
}

function Wait-Database([string]$Backend) {
    $probe = switch ($Backend) {
        'postgres' { 'pg_isready -q -h 127.0.0.1' }
        'mysql' { 'mysqladmin --protocol=tcp -h 127.0.0.1 -upa -ppa-test-only ping --silent' }
        { $_ -in 'redis', 'redis-off' } { 'redis-cli -h 127.0.0.1 ping | grep -q PONG' }
        default { 'true' }
    }
    $deadline = (Get-Date).AddSeconds(180)
    while ((Get-Date) -lt $deadline) {
        if ((Invoke-Guest $probe).Code -eq 0) { return }
        Start-Sleep -Seconds 2
    }
    throw "$Backend did not come up after the boot"
}

$BlobSet = @('std-synced', 'std-unsynced', 'opendal-fs', 'opendal-fs-atomic', 'opendal-fs-create', 'opendal-fs-sync-write', 'opendal-fs-sync-replace', 'opendal-fs-sync-delete', 'opendal-fs-sync-append', 'opendal-fs-sync-kv')
$RedisSet = @('redis', 'redis-off')
function Get-Tool([string]$Backend) {
    if ($Backend -in $BlobSet) { 'machine_vm_blob' } elseif ($Backend -in $RedisSet) { 'machine_vm_redis' } else { 'machine_vm' }
}

function Get-Spec([string]$Backend, [string]$Name) {
    if ($Backend -in $BlobSet) { return "/var/lib/pa/$Name" }
    switch ($Backend) {
        { $_ -in 'sqlite', 'sqlite-off' } { "/var/lib/pa/$Name.db" }
        'postgres' { "postgres://pa:pa-test-only@127.0.0.1/$Name" }
        'mysql' { "mysql://pa:pa-test-only@127.0.0.1/$Name" }
        { $_ -in 'redis', 'redis-off' } { 'redis://127.0.0.1:6379' }
    }
}

function Initialize-Store([string]$Backend, [string]$Name) {
    # A fresh store, made durable before the test starts, so only the writes under test are at risk.
    $cmd = switch ($Backend) {
        { $_ -in $BlobSet } { "sudo rm -rf /var/lib/pa/$Name /var/lib/pa/$Name.scratch; sudo mkdir -p /var/lib/pa/$Name && sudo chown pa /var/lib/pa/$Name; sync" }
        { $_ -in 'sqlite', 'sqlite-off' } { "rm -f /var/lib/pa/$Name.db*; sync" }
        'postgres' { "sudo -u postgres psql -qc 'DROP DATABASE IF EXISTS $Name' -c 'CREATE DATABASE $Name' && sync" }
        'mysql' { "sudo mysql -e 'DROP DATABASE IF EXISTS $Name; CREATE DATABASE $Name;' && sync" }
        { $_ -in 'redis', 'redis-off' } {
            # The setting is made persistent (CONFIG REWRITE) because the server comes back from the cut with
            # its config file, not this session's CONFIG SET. Only the flush and the rewrite below happen with
            # the setting in force; the writes under test come after, so only they are at risk.
            $fsync = if ($Backend -eq 'redis') { 'always' } else { 'no' }
            "sudo redis-cli CONFIG SET appendonly yes >/dev/null && sudo redis-cli CONFIG SET appendfsync $fsync >/dev/null && " +
            'sudo redis-cli FLUSHALL >/dev/null && sudo redis-cli BGREWRITEAOF >/dev/null; ' +
            'until sudo redis-cli INFO persistence | grep -q aof_rewrite_in_progress:0; do sleep 0.3; done; ' +
            'sudo redis-cli CONFIG REWRITE >/dev/null && sync'
        }
    }
    if ($Backend -in 'sqlite-off', 'std-unsynced', 'redis-off') { $cmd += '; sudo mount -o remount,commit=3600 /' }
    $r = Invoke-Guest $cmd
    if ($r.Code -ne 0) { throw "could not prepare $Backend store $Name`: $($r.Out)" }
}

function Start-PowerCut([string]$Backend, [string]$Spec, [int]$Target) {
    # Start the writer over SSH, read its acknowledgements as they arrive, and turn the guest off the
    # moment the host has seen $Target of them. Returns how many the host had seen.
    $psi = [System.Diagnostics.ProcessStartInfo]::new('ssh')
    # .NET Framework has no ArgumentList: build the string, quoting each element.
    $psi.Arguments = (($SshOpts + @("pa@$Guest", "$(Get-Tool $Backend) write $Backend '$Spec'")) | ForEach-Object { '"' + $_ + '"' }) -join ' '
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
        Stop-VM -Name $VmName -TurnOff -Force   # power off: guest memory is discarded, nothing is synced
    } finally {
        if (-not $proc.HasExited) { $proc.Kill() }
        $proc.Dispose()
    }
    $seen
}

function Restart-Guest {
    Start-VM -Name $VmName
    Wait-Guest
}

function Add-Result([string]$Test, [string]$Backend, [int]$Cycle, [string]$Verdict, [string]$Detail) {
    $results.Add([pscustomobject]@{ test = $Test; backend = $Backend; cycle = $Cycle; verdict = $Verdict; detail = $Detail })
    Write-Host ("{0,-9} {1,-11} cycle {2}: {3}  {4}" -f $Test, $Backend, $Cycle, $Verdict, $Detail)
}

function Format-Guest($r) { "exit $($r.Code), output: [$($r.Out)]" }

function Write-GuestState {
    # What a person needs to see why a disk-full writer made no progress. Never throws.
    $ErrorActionPreference = 'Continue'
    Write-Host '--- guest state after a stalled disk-full writer ---'
    $cmd = 'pg_isready -h 127.0.0.1; ps aux --sort=-%cpu | head -12; df -k | tail -6; ' +
        'sudo tail -25 /var/log/postgresql/postgresql-*-main.log; sudo tail -25 /var/log/mysql/error.log; sudo dmesg | tail -15'
    (Invoke-Guest $cmd).Out | Write-Host
    Write-Host '--- end guest state ---'
}

function Invoke-Enospc([string]$Backend, [string]$Spec, [int]$NoProgressSeconds = 120, [int]$TotalSeconds = 1500) {
    # Run `machine_vm enospc` over SSH and read its output as it arrives. The writer prints `progress N`
    # every 500 acknowledgements, so a slow fill (each commit waits for a disk flush) is told apart from
    # a hang: no line for $NoProgressSeconds, or $TotalSeconds in all, ends the step as STALLED.
    # Returns @{ Outcome = failed|stalled|never|error; Acked; Text }. `Acked` is a lower bound on what
    # the server acknowledged (the last progress line, or the count in the final line).
    $psi = [System.Diagnostics.ProcessStartInfo]::new('ssh')
    $psi.Arguments = (($SshOpts + @("pa@$Guest", "machine_vm enospc $Backend '$Spec'")) | ForEach-Object { '"' + $_ + '"' }) -join ' '
    $psi.RedirectStandardOutput = $true
    $psi.UseShellExecute = $false
    $proc = [System.Diagnostics.Process]::Start($psi)
    $acked = 0
    $progressLines = 0
    $final = ''
    $started = Get-Date
    $outcome = 'error'
    try {
        while ($true) {
            $task = $proc.StandardOutput.ReadLineAsync()
            $left = $TotalSeconds - ((Get-Date) - $started).TotalSeconds
            $wait = [Math]::Min($NoProgressSeconds, [Math]::Max(1, $left))
            if (-not $task.Wait([int]($wait * 1000))) {
                $outcome = 'stalled'
                $final = "no output for $([int]$wait) s after $acked acknowledged (total $([int]((Get-Date) - $started).TotalSeconds) s)"
                break
            }
            $line = $task.Result
            if ($null -eq $line) { break }
            if ($line -match '^progress (\d+)$') { $acked = [int]$Matches[1]; $progressLines++; continue }
            $final = $line
        }
    } finally {
        if (-not $proc.HasExited) { $proc.Kill() }
    }
    if ($outcome -eq 'stalled') {
        Write-GuestState
        $null = Invoke-Guest 'sudo pkill -x machine_vm; true'
    } elseif ($final -match '^failed (\d+) after acked (\d+)') {
        $outcome = 'failed'; $acked = [int]$Matches[2]
    } elseif ($final -match '^never failed; acked (\d+)') {
        $outcome = 'never'; $acked = [int]$Matches[1]
    }
    $proc.Dispose()
    @{ Outcome = $outcome; Acked = $acked; Text = $final; ProgressLines = $progressLines; Seconds = [int]((Get-Date) - $started).TotalSeconds }
}

$disk = Join-Path $WorkDir "$VmName.vhdx"
Copy-Item $Base $disk
try {
    $null = New-VM -Name $VmName -Generation 2 -MemoryStartupBytes 3GB -VHDPath $disk -SwitchName 'Default Switch' -Path $WorkDir
    Set-VM -Name $VmName -AutomaticCheckpointsEnabled $false -ProcessorCount 2 -StaticMemory
    Set-VMFirmware -VMName $VmName -EnableSecureBoot On -SecureBootTemplate MicrosoftUEFICertificateAuthority
    Start-VM -Name $VmName
    Wait-Guest 600

    $ErrorActionPreference = 'Continue'
    & scp @SshOpts $Binary "pa@${Guest}:/tmp/machine_vm" 2>&1 | Out-Null
    $scpCode = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($scpCode -ne 0) { throw 'could not copy machine_vm into the guest' }
    # The disk-full helper for PostgreSQL and MySQL. Copied now, not baked into the image, so the base
    # disk need not be rebuilt. Carriage returns are stripped HERE, on the host: a `tr -d '\r'` sent
    # through PowerShell and ssh loses its backslash and deletes every letter r (run 39282354886).
    # The guest's copy is then proven byte-identical by SHA-256.
    $helper = Join-Path $WorkDir 'pa-small-db.sh'
    $text = (Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'pa-small-db.sh')) -replace "`r", ''
    [System.IO.File]::WriteAllText($helper, $text, [System.Text.UTF8Encoding]::new($false))
    $want = (Get-FileHash -Algorithm SHA256 -LiteralPath $helper).Hash.ToLower()
    $ErrorActionPreference = 'Continue'
    & scp @SshOpts $helper "pa@${Guest}:/tmp/pa-small-db.sh" 2>&1 | Out-Null
    $scpCode = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if ($scpCode -ne 0) { throw 'could not copy pa-small-db.sh into the guest' }
    $r = Invoke-Guest 'sudo install -m 755 /tmp/pa-small-db.sh /usr/local/bin/pa-small-db && sha256sum /usr/local/bin/pa-small-db'
    if ($r.Code -ne 0 -or $r.Out -notmatch "^$want ") { throw "pa-small-db in the guest is not the file sent (want sha256 $want): $($r.Out)" }
    $r = Invoke-Guest 'sudo install -m 755 /tmp/machine_vm /usr/local/bin/machine_vm && sync && machine_vm 2>&1 | head -1'
    if ($r.Code -ne 0 -and $r.Out -notmatch 'usage') { throw "machine_vm does not run in the guest: $($r.Out)" }
    if ($BlobBinary) {
        $ErrorActionPreference = 'Continue'
        & scp @SshOpts $BlobBinary "pa@${Guest}:/tmp/machine_vm_blob" 2>&1 | Out-Null
        $scpCode = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($scpCode -ne 0) { throw 'could not copy machine_vm_blob into the guest' }
        $r = Invoke-Guest 'sudo install -m 755 /tmp/machine_vm_blob /usr/local/bin/machine_vm_blob && sync && machine_vm_blob 2>&1 | head -1'
        if ($r.Code -ne 0 -and $r.Out -notmatch 'usage') { throw "machine_vm_blob does not run in the guest: $($r.Out)" }
    }

    if ($RedisBinary) {
        $ErrorActionPreference = 'Continue'
        & scp @SshOpts $RedisBinary "pa@${Guest}:/tmp/machine_vm_redis" 2>&1 | Out-Null
        $scpCode = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($scpCode -ne 0) { throw 'could not copy machine_vm_redis into the guest' }
        $r = Invoke-Guest 'sudo install -m 755 /tmp/machine_vm_redis /usr/local/bin/machine_vm_redis && sync && machine_vm_redis 2>&1 | head -1'
        if ($r.Code -ne 0 -and $r.Out -notmatch 'usage') { throw "machine_vm_redis does not run in the guest: $($r.Out)" }
        $r = Invoke-Guest 'redis-cli -h 127.0.0.1 ping'
        if ($r.Code -ne 0 -or $r.Out -notmatch 'PONG') { throw "no redis-server in the guest (rebuild the image, guest-user-data.yaml lists it): $($r.Out)" }
    }

    # --- power cuts -------------------------------------------------------------------------------
    $plan = @()
    foreach ($b in $Backends) { for ($i = 1; $i -le $Cycles; $i++) { $plan += , @($b, $i, 'hold') } }
    for ($i = 1; $i -le $ControlCycles; $i++) { $plan += , @('sqlite-off', $i, 'control') }
    if ($BlobBinary) {
        foreach ($b in $BlobBackends) {
            $role = if ($b -eq 'std-synced') { 'hold' } else { 'measure' }
            for ($i = 1; $i -le $BlobCycles; $i++) { $plan += , @($b, $i, $role) }
        }
        for ($i = 1; $i -le $BlobControlCycles; $i++) { $plan += , @('std-unsynced', $i, 'control') }
    }
    if ($RedisBinary) {
        for ($i = 1; $i -le $RedisCycles; $i++) { $plan += , @('redis', $i, 'hold') }
        for ($i = 1; $i -le $RedisControlCycles; $i++) { $plan += , @('redis-off', $i, 'control') }
    }
    $controlLost = 0
    $blobControlLost = 0
    $redisControlLost = 0
    foreach ($step in $plan) {
        $backend, $i, $role = $step
        $name = "c_$($backend.Replace('-', '_'))_$i"
        Initialize-Store $backend $name
        $spec = Get-Spec $backend $name
        $seen = Start-PowerCut $backend $spec $AckTarget
        Restart-Guest
        Wait-Database $backend
        $c = Invoke-Guest "$(Get-Tool $backend) check $backend '$spec' $seen"
        if ($role -eq 'measure') {
            # blob.durable on an OpenDAL fs backend: HELD or LOST is the finding, not a failure. Only a
            # checker that could not read (an error) is one, because then nothing was measured.
            if ($c.Code -eq 0) { Add-Result 'powercut' $backend $i 'HELD' "$seen acknowledged, $($c.Out)" }
            elseif ($c.Code -eq 1) { Add-Result 'powercut' $backend $i 'LOST (blob.durable not shown)' $c.Out }
            else { $failures.Add("$backend cycle ${i}: checker exit $($c.Code): $($c.Out)"); Add-Result 'powercut' $backend $i 'ERROR' $c.Out }
        } elseif ($role -eq 'control') {
            if ($c.Code -eq 1) { if ($backend -eq 'std-unsynced') { $blobControlLost++ } elseif ($backend -eq 'redis-off') { $redisControlLost++ } else { $controlLost++ }; Add-Result 'powercut' $backend $i 'LOST (as the control must)' $c.Out }
            elseif ($c.Code -eq 0) { Add-Result 'powercut' $backend $i 'held (control did not lose)' $c.Out }
            else { $failures.Add("control $backend cycle ${i}: checker exit $($c.Code): $($c.Out)"); Add-Result 'powercut' $backend $i 'ERROR' $c.Out }
        } elseif ($c.Code -eq 0) {
            Add-Result 'powercut' $backend $i 'HELD' "$seen acknowledged, $($c.Out)"
        } else {
            $failures.Add("$backend cycle ${i}: acknowledged $seen, checker exit $($c.Code): $($c.Out)")
            Add-Result 'powercut' $backend $i 'FAILED' $c.Out
        }
    }
    if ($BlobBinary -and $BlobControlCycles -gt 0 -and $blobControlLost -eq 0) {
        $failures.Add("the known-bad blob control (std-unsynced) lost nothing in $BlobControlCycles cycles: the harness cannot show a loss, so no blob result above counts")
    }
    if ($RedisBinary -and $RedisControlCycles -gt 0 -and $redisControlLost -eq 0) {
        $failures.Add("the known-bad Redis control (redis-off, appendfsync no) lost nothing in $RedisControlCycles cycles: the harness cannot show a loss, so no Redis result above counts")
    }
    # The matrix rows of this run (ROADMAP row 4): built by the guest binary from the counts read off
    # the results above, so the rule (both controls, every cycle) lives in one tested function
    # (persistant_opendal::machine). A backend with an errored cycle gets no row.
    if ($BlobBinary -and $MatrixFile) {
        function Get-BlobCount([string]$Backend, [string]$Verdict) {
            @($results | Where-Object { $_.test -eq 'powercut' -and $_.backend -eq $Backend -and $_.verdict -like $Verdict }).Count
        }
        $header = $null
        $lines = New-Object System.Collections.Generic.List[string]
        foreach ($b in 'opendal-fs', 'opendal-fs-atomic', 'opendal-fs-create', 'opendal-fs-sync-write', 'opendal-fs-sync-replace', 'opendal-fs-sync-delete', 'opendal-fs-sync-append', 'opendal-fs-sync-kv') {
            if ($b -notin $BlobBackends) { continue }
            $rowArgs = "backend=$b cycles=$(Get-BlobCount $b '*') held=$(Get-BlobCount $b 'HELD') errors=$(Get-BlobCount $b 'ERROR') acked=$AckTarget " +
                "synced_cycles=$(Get-BlobCount 'std-synced' '*') synced_held=$(Get-BlobCount 'std-synced' 'HELD') " +
                "unsynced_cycles=$(Get-BlobCount 'std-unsynced' '*') unsynced_lost=$(Get-BlobCount 'std-unsynced' 'LOST*')"
            $r = Invoke-Guest "machine_vm_blob row $rowArgs"
            if ($r.Code -ne 0) { $failures.Add("matrix row for ${b}: $(Format-Guest $r)"); continue }
            $out = @($r.Out -split "`n" | ForEach-Object { $_.TrimEnd("`r") } | Where-Object { $_ -ne '' })
            if ($out.Count -ge 2) { if (-not $header) { $header = $out[0] }; $lines.Add($out[1]) }
        }
        if ($lines.Count -gt 0) {
            $head = @(
                '# blob.durable and kv.durability.machine rows measured by the machine-durability test: a Hyper-V guest (Ubuntu 24.04, ext4) power-cut on the self-hosted runner.',
                '# Written by scripts/machine-durability/run.ps1 from the guest binary; never edited by hand. Rows carry no run id, so two agreeing runs give the same rows.',
                "# machine: $env:COMPUTERNAME; run: $env:GITHUB_RUN_ID; commit: $env:GITHUB_SHA; generated: $((Get-Date).ToUniversalTime().ToString('s'))Z",
                $header)
            [System.IO.File]::WriteAllText($MatrixFile, ((@($head) + $lines) -join "`n") + "`n", (New-Object System.Text.UTF8Encoding($false)))
            Write-Host "wrote $($lines.Count) blob.durable row(s) to $MatrixFile"
        } else {
            Write-Host 'no blob.durable row: nothing was measured for an OpenDAL fs backend'
        }
    }
    if ($ControlCycles -gt 0 -and $controlLost -eq 0) {
        $failures.Add("the known-bad control (sqlite-off) lost nothing in $ControlCycles cycles: the harness cannot show a loss, so no backend result above counts")
    }

    # --- disk full: must fail loudly, never acknowledge and lose --------------------------------
    # SQLite: an 8 MB volume holding the database file. PostgreSQL and MySQL: a volume mounted over the
    # server's own data directory (pa-small-db), sized so the new cluster fits with a little room left;
    # the room is filled by puts. After the failure the server may be down (PostgreSQL PANICs on a WAL
    # write that cannot finish), so the way an operator recovers is done: free the ballast file, wait for
    # the server, and only then check every key acknowledged before the failure.
    $volumeMb = @{ postgres = 80; mysql = 200 }
    $roomMb = 12
    foreach ($b in $Backends) {
        try {
        if ($b -eq 'sqlite') {
            $r = Invoke-Guest 'sudo pa-small make 8'
            if ($r.Code -ne 0) { throw "pa-small make: $(Format-Guest $r)" }
            # A 1 MB ballast, as the PostgreSQL and MySQL volumes have: the writer fills the rest, and the
            # operator's step (delete the ballast) runs before the check. A store that must WRITE to be
            # opened (Synapse's mailbox does) cannot even be read back on a volume with no free block;
            # that says nothing about the acknowledged data, which the check must still find whole.
            $r = Invoke-Guest 'dd if=/dev/zero of=/mnt/small/ballast bs=1k count=1024 status=none && sync'
            if ($r.Code -ne 0) { throw "sqlite ballast: $(Format-Guest $r)" }
            $spec = '/mnt/small/full.db'
        } else {
            $kind = if ($b -eq 'postgres') { 'pg' } else { 'mysql' }
            $r = Invoke-Guest "sudo pa-small-db $kind on $($volumeMb[$b]) $roomMb"
            if ($r.Code -ne 0) { Write-GuestState; throw "pa-small-db $kind on: $(Format-Guest $r)" }
            Write-Host "  $b volume after setup (df -k): $($r.Out.Trim().Split("`n")[-1])"
            $spec = Get-Spec $b 'full'
        }
        $e = Invoke-Enospc $b $spec
        Write-Host "  $b writer: $($e.Outcome) after $($e.Seconds) s, acknowledged >= $($e.Acked), $($e.ProgressLines) progress lines; final line: [$($e.Text)]"
        if ($e.Outcome -notin 'failed', 'stalled') {
            $failures.Add("enospc $b`: expected the full disk to stop the writer, got $($e.Outcome): $($e.Text)")
            Add-Result 'enospc' $b 1 'FAILED' $e.Text
        } else {
            # Loud: the server returned an error. STALLED: it gave no answer (a hang, or InnoDB waiting for
            # space). A client that waits forever on a full disk is worse than one that is told; it is
            # recorded as its own verdict and never as "failed loud".
            $verdict = if ($e.Outcome -eq 'stalled' -or $e.Text -match 'stalled') { 'STALLED' } else { 'FAILED LOUD' }
            $acked = $e.Acked
            if ($b -ne 'sqlite') {
                $null = Invoke-Guest "sudo pa-small-db $kind free"
                try { Wait-Database $b } catch { Write-Host "  $b did not come back: $($_.Exception.Message)" }
                Write-GuestState
            } else {
                $null = Invoke-Guest 'rm -f /mnt/small/ballast && sync'
            }
            # A read that errors is not a lost key: the server may still be recovering. Retry a bounded
            # number of times (exit 5 = could not connect, 6 = reads failed, 124 = the step timed out);
            # only a store that ANSWERS "absent" for an acknowledged key is a loss, and its output names
            # the keys.
            $c = $null
            foreach ($attempt in 1..4) {
                $c = Invoke-Guest "timeout 300 machine_vm check $b '$spec' $acked"
                Write-Host "  $b check attempt ${attempt}: $(Format-Guest $c)"
                if ($c.Code -notin 5, 6, 124, 255) { break }
                Start-Sleep -Seconds 30
            }
            if ($c.Code -eq 0) {
                Add-Result 'enospc' $b 1 "$verdict, ACKED KEPT" "$($e.Text); $($c.Out)"
            } elseif ($c.Code -eq 1 -and $c.Out -match 'first missing keys') {
                $failures.Add("enospc ${b}: $acked acknowledged before the stop, and the store answered without them: $($c.Out)")
                Add-Result 'enospc' $b 1 'LOST AN ACK' $c.Out
            } else {
                $failures.Add("enospc ${b}: could not verify the $acked acknowledged keys (not proven lost): $(Format-Guest $c)")
                Add-Result 'enospc' $b 1 'UNVERIFIED' (Format-Guest $c)
                Write-GuestState
            }
        }
        } catch {
            # One backend's step failing must not take the others' results with it (no result file would
            # be written): record it, keep the evidence, go on.
            $failures.Add("enospc ${b}: the step itself failed: $($_.Exception.Message)")
            Add-Result 'enospc' $b 1 'ERROR' $_.Exception.Message
            Write-GuestState
        }
        if ($b -eq 'sqlite') { $null = Invoke-Guest 'sudo pa-small drop' }
        else { $null = Invoke-Guest "sudo pa-small-db $kind off" }
    }
} finally {
    if (Get-VM -Name $VmName -ErrorAction SilentlyContinue) {
        Stop-VM -Name $VmName -TurnOff -Force -ErrorAction SilentlyContinue
        Remove-VM -Name $VmName -Force
    }
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue (Join-Path $WorkDir $VmName)
    Remove-Item -Force -ErrorAction SilentlyContinue $disk, $Key
}

if ($ResultFile) { $results | ConvertTo-Json -Depth 4 | Set-Content -Path $ResultFile }
if ($failures.Count -gt 0) {
    $failures | ForEach-Object { Write-Host "FAIL: $_" }
    exit 1
}
Write-Host "machine durability: all $($results.Count) checks passed"
