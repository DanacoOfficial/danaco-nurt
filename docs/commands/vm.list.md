---
command: vm.list
group: hyperv
summary: List Hyper-V virtual machines, switches, checkpoints, memory, processors, disks and network adapters.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/vm.list.md -->
<!-- Responsibility:   Documents vm.list. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.list

## Synopsis

```text
vm.list [<name>] [name: value]...
```

## Description

`vm.list` reads Hyper-V objects from the provider `root\virtualization\v2` of WMI on the local Windows host and returns one `cim_object` record for each. It replaces `Get-VM`, `Get-VMSnapshot`, `Get-VMSwitch`, `Get-VMMemory`, `Get-VMProcessor`, `Get-VMHardDiskDrive` and `Get-VMNetworkAdapter`, and it needs no PowerShell module.

`kind` chooses what is listed:

| `kind` | Objects | `name` |
|---|---|---|
| `machine` | Virtual machines with `Name` (the GUID), `ElementName`, `EnabledState`, the word `State` (`running`, `off`, `saved`, `paused` and so on), `HealthState`, the uptime and the time of the last change of state | Name or pattern with `*` and `?` of the machines; all when omitted |
| `switch` | Virtual switches | Name or pattern of the switches |
| `checkpoint` | Checkpoints of one machine | The machine by name or GUID, required |
| `memory`, `processor`, `disk`, `adapter` | The settings of the memory, the processors, the attached disks and the network adapters of one machine | The machine by name or GUID, required |

A pattern that matches no machine or switch gives an empty list, not an error; a kind of a machine with a name that matches no machine, or several, ends with `E_NOT_FOUND` or `E_INVALID_VALUE`. `properties` keeps only the named properties of every record.

The command only reads. On a system other than Windows it ends with `E_OS_ONLY`; the program is checked on every system. Reading the namespace needs the privilege `administrator` or membership of the local group Hyper-V Administrators.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | none | Name or wildcard pattern; for the kinds of a machine, the machine by name or GUID. |
| `kind` | `enum(machine\|switch\|checkpoint\|memory\|processor\|disk\|adapter)` | `machine` | What to list. |
| `properties` | `list<text>` | none | Properties to return; the usual ones when omitted. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `cim_object` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Operating systems | `windows` |

## Examples

List the machines of the host with their state.

```nurt example
vm.list
```

Find a machine by a pattern.

```nurt example
vm.list "web*"
```

List the checkpoints of a machine.

```nurt example
vm.list "web01" kind: checkpoint
```

List the virtual switches.

```nurt example
vm.list kind: switch
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_MISSING_PARAM` | A kind of a machine has no `name`. | Name the machine. |
| `E_NOT_FOUND` | No machine has the name, or Hyper-V is not installed. | Check the name with `vm.list`; enable the Hyper-V role. |
| `E_INVALID_VALUE` | The name matches several machines. | Use the GUID. |
| `E_PERMISSION` | The user may not read the namespace. | Run elevated or join Hyper-V Administrators. |

## Related

`vm.power` changes the power state, `vm.checkpoint` takes and removes checkpoints, `windows.cim` reads any other CIM class.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
