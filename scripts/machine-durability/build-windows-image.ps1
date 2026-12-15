# SPDX-License-Identifier: MIT OR Apache-2.0
<#
.SYNOPSIS
  Build the Windows guest of the Machine durability test on NTFS: an unattended install of Windows
  Server 2025 evaluation, Core (image index 1), with OpenSSH on and one authorized key.

.DESCRIPTION
  Needs "Hyper-V Administrators" only: nothing is mounted or written on the host's disks. The ISO is
  attached to the VM, and Hyper-V then adds an access entry to that file, so give a copy of your own,
  never a shared original. The evaluation licence is for testing; whether it may be used is the
  person's decision, not this script's (it writes AcceptEula into the answer file).

  Leaves <StateDir>\base-windows.vhdx and <StateDir>\id_pa_windows. The VM it creates is removed.
  The administrator password is random, written only to the answer file, which is deleted.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Iso,
    [Parameter(Mandatory)][string]$StateDir,
    [string]$Switch = 'Default Switch',
    [int]$TimeoutMinutes = 45
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$base = Join-Path $StateDir 'base-windows.vhdx'
$key = Join-Path $StateDir 'id_pa_windows'
$seed = Join-Path $StateDir 'seed'
$seedIso = Join-Path $StateDir 'seed.iso'
$vm = "pa-durability-win-build-$PID"
if (Test-Path $base) { throw "$base already exists: remove it to build a new one" }
foreach ($p in $Iso) { if (-not (Test-Path $p)) { throw "missing $p" } }
New-Item -ItemType Directory -Force -Path $seed | Out-Null
if (-not (Test-Path $key)) {
    & ssh-keygen -q -t ed25519 -N '""' -f $key
    if ($LASTEXITCODE -ne 0) { throw 'ssh-keygen failed' }
}
Copy-Item -Force "$key.pub" (Join-Path $seed 'authorized_key')

$setup = @'
$ErrorActionPreference = 'Stop'
Start-Transcript C:\pa-setup.log
Set-Service sshd -StartupType Automatic
Start-Service sshd
$keys = 'C:\ProgramData\ssh\administrators_authorized_keys'
Copy-Item -Force (Join-Path $PSScriptRoot 'authorized_key') $keys
icacls $keys /inheritance:r /grant 'Administrators:F' /grant 'SYSTEM:F'
New-NetFirewallRule -Name pa-ssh -DisplayName pa-ssh -Direction Inbound -Protocol TCP -LocalPort 22 -Action Allow -Profile Any
# No update may reboot the guest in the middle of a measurement.
Set-Service wuauserv -StartupType Disabled
New-Item -ItemType Directory -Force C:\pa\d | Out-Null
Stop-Transcript
Stop-Computer -Force
'@
[IO.File]::WriteAllText((Join-Path $seed 'setup.ps1'), $setup)

$bytes = New-Object byte[] 24
[Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
$password = 'Pa1!' + [Convert]::ToBase64String($bytes).Replace('+', 'x').Replace('/', 'y')
$c = 'processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS"'
$unattend = @"
<?xml version="1.0" encoding="utf-8"?>
<unattend xmlns="urn:schemas-microsoft-com:unattend" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
 <settings pass="windowsPE">
  <component name="Microsoft-Windows-International-Core-WinPE" $c>
   <SetupUILanguage><UILanguage>en-US</UILanguage></SetupUILanguage>
   <InputLocale>en-US</InputLocale><SystemLocale>en-US</SystemLocale><UILanguage>en-US</UILanguage><UserLocale>en-US</UserLocale>
  </component>
  <component name="Microsoft-Windows-Setup" $c>
   <DiskConfiguration><Disk wcm:action="add"><DiskID>0</DiskID><WillWipeDisk>true</WillWipeDisk>
    <CreatePartitions>
     <CreatePartition wcm:action="add"><Order>1</Order><Type>EFI</Type><Size>200</Size></CreatePartition>
     <CreatePartition wcm:action="add"><Order>2</Order><Type>MSR</Type><Size>16</Size></CreatePartition>
     <CreatePartition wcm:action="add"><Order>3</Order><Type>Primary</Type><Extend>true</Extend></CreatePartition>
    </CreatePartitions>
    <ModifyPartitions>
     <ModifyPartition wcm:action="add"><Order>1</Order><PartitionID>1</PartitionID><Format>FAT32</Format></ModifyPartition>
     <ModifyPartition wcm:action="add"><Order>2</Order><PartitionID>3</PartitionID><Format>NTFS</Format><Letter>C</Letter></ModifyPartition>
    </ModifyPartitions>
   </Disk></DiskConfiguration>
   <ImageInstall><OSImage>
    <InstallFrom><MetaData wcm:action="add"><Key>/IMAGE/INDEX</Key><Value>1</Value></MetaData></InstallFrom>
    <InstallTo><DiskID>0</DiskID><PartitionID>3</PartitionID></InstallTo>
   </OSImage></ImageInstall>
   <UserData><AcceptEula>true</AcceptEula></UserData>
  </component>
 </settings>
 <settings pass="oobeSystem">
  <component name="Microsoft-Windows-Shell-Setup" $c>
   <UserAccounts><AdministratorPassword><Value>$password</Value><PlainText>true</PlainText></AdministratorPassword></UserAccounts>
   <AutoLogon><Enabled>true</Enabled><LogonCount>1</LogonCount><Username>Administrator</Username><Password><Value>$password</Value><PlainText>true</PlainText></Password></AutoLogon>
   <OOBE><HideEULAPage>true</HideEULAPage></OOBE>
   <FirstLogonCommands><SynchronousCommand wcm:action="add"><Order>1</Order>
    <CommandLine>cmd /c for %d in (D E F G) do if exist %d:\setup.ps1 powershell -NoProfile -ExecutionPolicy Bypass -File %d:\setup.ps1</CommandLine>
   </SynchronousCommand></FirstLogonCommands>
  </component>
 </settings>
</unattend>
"@
[IO.File]::WriteAllText((Join-Path $seed 'Autounattend.xml'), $unattend)
& (Join-Path $PSScriptRoot 'New-SeedIso.ps1') -SourceDir $seed -IsoPath $seedIso -Label 'PASEED'

$disk = Join-Path $StateDir "$vm.vhdx"
$ok = $false
try {
    $null = New-VHD -Path $disk -SizeBytes 40GB -Dynamic
    $null = New-VM -Name $vm -Generation 2 -MemoryStartupBytes 4GB -VHDPath $disk -SwitchName $Switch -Path $StateDir
    Set-VM -Name $vm -AutomaticCheckpointsEnabled $false -ProcessorCount 2 -StaticMemory
    $dvd = Add-VMDvdDrive -VMName $vm -Path $Iso -Passthru
    Add-VMDvdDrive -VMName $vm -Path $seedIso
    Set-VMFirmware -VMName $vm -FirstBootDevice $dvd
    Start-VM -Name $vm
    # "Press any key to boot from CD or DVD": typed through the VM's virtual keyboard.
    $system = Get-CimInstance -Namespace root\virtualization\v2 -ClassName Msvm_ComputerSystem -Filter "ElementName='$vm'"
    $keyboard = Get-CimAssociatedInstance -InputObject $system -ResultClassName Msvm_Keyboard
    foreach ($i in 1..20) {
        $null = Invoke-CimMethod -InputObject $keyboard -MethodName TypeKey -Arguments @{ keyCode = [uint32]13 }
        Start-Sleep -Milliseconds 700
    }
    $started = Get-Date
    $said = 0
    while ((Get-VM -Name $vm).State -ne 'Off') {
        $min = [int]((Get-Date) - $started).TotalMinutes
        if ($min -ge $TimeoutMinutes) { throw "the install did not power off in $TimeoutMinutes minutes (disk $([int]((Get-Item $disk).Length / 1MB)) MB)" }
        if ($min -ge $said) { Write-Host "  $min min: disk $([int]((Get-Item $disk).Length / 1MB)) MB"; $said += 3 }
        Start-Sleep -Seconds 15
    }
    $ok = $true
} finally {
    if (Get-VM -Name $vm -ErrorAction SilentlyContinue) {
        Stop-VM -Name $vm -TurnOff -Force -ErrorAction SilentlyContinue
        Remove-VM -Name $vm -Force
    }
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue (Join-Path $StateDir $vm), $seed, $seedIso
    if (-not $ok) { Remove-Item -Force -ErrorAction SilentlyContinue $disk }
}
Move-Item $disk $base
Write-Host "built $base ($([int]((Get-Item $base).Length / 1MB)) MB)"
