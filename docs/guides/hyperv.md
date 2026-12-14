---
name: hyperv
description: Administering Hyper-V without the PowerShell module: machines, power state, checkpoints, disks, memory and processors.
commands: [vm.list, vm.power, vm.checkpoint, vm.create, vm.modify, vm.remove]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/hyperv.md -->
<!-- Responsibility:   Guide: administering Hyper-V without the PowerShell module: machines, power state, checkpoints, disks, memory and processors. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# hyperv

## Boundaries

The commands of the group `hyperv` manage the virtual machines of the Windows host on which they run, with the Hyper-V role installed. They call the CIM provider `root\virtualization\v2` of WMI directly, so neither the module Hyper-V of PowerShell nor `powershell.exe` is needed. The user needs the privilege `administrator` or membership of the local group Hyper-V Administrators. On Linux and macOS every command ends with `E_OS_ONLY`; to manage a host from another system, run the command on the host through `remote.run` or `remote.exec`.

The objects that `vm.list` returns are `cim_object` records: `class` is the CIM class, `path` the object path and `properties` the properties of the provider. A machine has `Name` (the GUID, the stable identity), `ElementName` (the name that the user gave), `EnabledState` and the word `State`.

## Naming a machine

Every command takes a machine as `name`: the name that the user gave or the GUID. A name that several machines have ends with `E_INVALID_VALUE`; the error lists their GUIDs, and the GUID names exactly one machine. The targets that the trash records use the GUID, so an `undo` reaches the same machine after a rename.

## From PowerShell to Nurt

| PowerShell | Nurt |
|---|---|
| `Get-VM` | `vm.list` |
| `Get-VM web*` | `vm.list "web*"` |
| `Get-VMSwitch` | `vm.list kind: switch` |
| `Get-VMSnapshot -VMName web01` | `vm.list "web01" kind: checkpoint` |
| `Get-VMMemory -VMName web01` | `vm.list "web01" kind: memory` |
| `Get-VMProcessor -VMName web01` | `vm.list "web01" kind: processor` |
| `Get-VMHardDiskDrive -VMName web01` | `vm.list "web01" kind: disk` |
| `Get-VMNetworkAdapter -VMName web01` | `vm.list "web01" kind: adapter` |
| `Start-VM web01` | `vm.power "web01" action: start` |
| `Stop-VM web01` | `vm.power "web01" action: stop` |
| `Stop-VM web01 -TurnOff` | `vm.power "web01" action: stop force: true` |
| `Save-VM web01` | `vm.power "web01" action: save` |
| `Suspend-VM web01` | `vm.power "web01" action: pause` |
| `Resume-VM web01` | `vm.power "web01" action: resume` |
| `Restart-VM web01 -Force` | `vm.power "web01" action: reset` |
| `Checkpoint-VM web01 -SnapshotName s1` | `vm.checkpoint "web01" checkpoint: "s1"` |
| `Restore-VMSnapshot -VMName web01 -Name s1` | `vm.checkpoint "web01" "s1" action: apply` |
| `Remove-VMSnapshot -VMName web01 -Name s1` | `vm.checkpoint "web01" "s1" action: remove` |
| `New-VM -Name web02 -MemoryStartupBytes 2GB -Generation 2` | `vm.create machine "web02" memory: 2gib` |
| `New-VHD -Path D:\vm\a.vhdx -SizeBytes 40GB -Dynamic` | `vm.create disk path: "D:/vm/a.vhdx" size: 40gib` |
| `Set-VMMemory web01 -StartupBytes 4GB` | `vm.modify "web01" memory: 4gib` |
| `Set-VMProcessor web01 -Count 4` | `vm.modify "web01" processors: 4` |
| `Rename-VM web01 -NewName web01-old` | `vm.modify "web01" new_name: "web01-old"` |
| `Remove-VM web02 -Force` | `vm.remove "web02"` |

## Undo

| Command | Undo |
|---|---|
| `vm.power` | The opposite change: `stop` after `start`, `start` after `stop` or `save`, `resume` after `pause`, `pause` after `resume`. A reset and a saved state that `stop` with `force` discards are irreversible. |
| `vm.checkpoint` | A checkpoint that was taken is removed. Applying and removing a checkpoint are irreversible. |
| `vm.create` | The machine is removed with `vm.remove`, the file of a disk with `remove`. |
| `vm.modify` | The previous name, memory and processors are written. |
| `vm.remove` | Irreversible: the definition, the checkpoints and the settings are lost; the files of the disks stay. |

The preview (`preview: true`) names every irreversible effect before anything runs, and a program that stops a machine and then removes it shows both changes.

## Limits

- `vm.create` defines a machine without a disk and a network adapter; the commands for disks, adapters and switches (attach, connect, create a switch) are not part of this release, and `windows.cim` reaches the classes of `root\virtualization\v2` that they would use.
- `memory` is a whole number of mebibytes and `processors` a number from 1 to 240; both are changed while the machine is off.
- A change of a machine on a remote host needs the command on that host: `ssh` with Nurt on the remote side or `remote`.

## Checking on a host

The unit tests run on every system against a fake provider. The scenario for a Windows 11 or Windows Server host with the Hyper-V role is in `tools/windows/hyperv-check.nurt`, run with `nurt script` in an elevated session: it defines a machine, changes it, takes and removes a checkpoint, creates a disk, starts and stops the machine, undoes each change and removes the machine.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
