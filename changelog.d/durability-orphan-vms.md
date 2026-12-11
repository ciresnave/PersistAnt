kind: `blob.durable` row for `opendal-fs-create`; machine test removes VMs left by dead runs
---
A reboot in the middle of `scripts/machine-durability/run.ps1` left its `pa-durability-run-<PID>` VM registered, and once that
VM's configuration was gone every `Get-VM` threw, so later runs failed at preflight. The script now first removes, through
WMI, any such VM whose PID is not a running PowerShell. Checked by hand on Hyper-V with three throwaway VMs: the one with a
dead PID was removed; the one with a live PID and the one with a different name stayed. The wiped-configuration state itself
was not reproduced.

`persistant_opendal::machine::blob_durable_row` now also gives a row for `opendal-fs-create` (`atomic_write_dir` and
`sync_directories()`, measured with `create_exclusive` of keys in new subdirectories), and `run.ps1` writes it to the
generated matrix.
Power-cut in run 48724425638 it held 3 of 3 cycles with both controls as required, and the row is in
`matrix/opendal-machine.tsv`.
