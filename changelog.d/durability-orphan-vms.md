kind: machine-durability test removes VMs left by dead runs
---
A reboot in the middle of `scripts/machine-durability/run.ps1` left its `pa-durability-run-<PID>` VM registered, and once that
VM's configuration was gone every `Get-VM` threw, so later runs failed at preflight. The script now first removes, through
WMI, any such VM whose PID is not a running PowerShell. Checked by hand on Hyper-V with three throwaway VMs: the one with a
dead PID was removed; the one with a live PID and the one with a different name stayed. The wiped-configuration state itself
was not reproduced.
