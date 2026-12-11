# SPDX-License-Identifier: MIT OR Apache-2.0
# Dot-sourced by run.ps1. A reboot (or a killed run) skips run.ps1's `finally`, leaving its
# `pa-durability-run-<PID>` VM registered. After a reboot that VM's configuration can be gone, and then
# every `Get-VM` throws and `Remove-VM` cannot name it. So this uses WMI only: it still lists such a VM,
# and DestroySystem removes it.

function Remove-OrphanVm {
    # Removes each VM named exactly pa-durability-run-<PID> whose PID is not a running PowerShell.
    # A VM with a live run, and any other VM, is left alone. Throws if a removal cannot be confirmed.
    $ns = 'root\virtualization\v2'
    $query = "SELECT * FROM Msvm_ComputerSystem WHERE ElementName LIKE 'pa-durability-run-%'"
    foreach ($vm in @(Get-CimInstance -Namespace $ns -Query $query)) {
        if ($vm.ElementName -notmatch '^pa-durability-run-(\d+)$') { continue }
        $owner = Get-Process -Id ([int]$Matches[1]) -ErrorAction SilentlyContinue
        # After a reboot the PID may belong to an unrelated program.
        if ($owner -and $owner.ProcessName -in 'powershell', 'pwsh') { continue }
        Write-Host "removing orphaned VM $($vm.ElementName) (its run is no longer alive)"
        if ($vm.EnabledState -ne 3) {
            # 3 = off. Best effort: DestroySystem below is what must succeed.
            $null = Invoke-CimMethod -InputObject $vm -MethodName RequestStateChange -Arguments @{ RequestedState = [uint16]3 } -ErrorAction SilentlyContinue
        }
        $service = Get-CimInstance -Namespace $ns -ClassName Msvm_VirtualSystemManagementService
        $r = Invoke-CimMethod -InputObject $service -MethodName DestroySystem -Arguments @{ AffectedSystem = [ciminstance]$vm }
        # 0 = done, 4096 = started as a job. Either way, read it back.
        if ($r.ReturnValue -notin 0, 4096) { throw "could not remove orphaned VM $($vm.ElementName): DestroySystem returned $($r.ReturnValue)" }
        $byId = "SELECT * FROM Msvm_ComputerSystem WHERE Name = '$($vm.Name)'"
        $deadline = (Get-Date).AddSeconds(60)
        while (Get-CimInstance -Namespace $ns -Query $byId) {
            if ((Get-Date) -gt $deadline) { throw "orphaned VM $($vm.ElementName) is still registered 60 s after DestroySystem" }
            Start-Sleep -Seconds 2
        }
    }
}
