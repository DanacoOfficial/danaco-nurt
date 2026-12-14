---
command: vm.modify
group: hyperv
summary: Change the name, the startup memory or the number of processors of a virtual machine.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/vm.modify.md -->
<!-- Responsibility:   Documents vm.modify. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.modify

## Synopsis

```text
vm.modify <name> [name: value]...
```

## Description

`vm.modify` changes the name, the startup memory and the number of virtual processors of one Hyper-V virtual machine. It replaces `Rename-VM`, `Set-VMMemory` and `Set-VMProcessor`.

`new_name` renames the machine at any time. `memory` (a whole number of mebibytes of at least 32) and `processors` (1 to 240) are changed while the machine is off; a machine in another state ends the command with `E_INVALID_VALUE` and names the state. A value that the machine has already is left out; when nothing remains to change, the report states `unchanged`.

The change is a change of the target `vm:<GUID>` from the settings before to the settings after, written as the name, the memory in mebibytes and the processors. `undo` runs `vm.modify` with the previous values of the fields that changed.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name or GUID of the machine. |
| `new_name` | `text` | none | New name of the machine. |
| `memory` | `size` | none | New startup memory in whole mebibytes. |
| `processors` | `int` | none | New number of virtual processors. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | `undo` writes the previous name, memory and number of processors. |
| Operating systems | `windows` |

## Examples

Give a machine 4 GiB of memory and 4 processors.

```nurt example
vm.modify "web01" memory: 4gib processors: 4
```

Rename a machine.

```nurt example
vm.modify "web01" new_name: "web01-old"
```

Set the processors of a machine to two.

```nurt example
vm.modify "web01" processors: 2
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_MISSING_PARAM` | `name` is missing. | Give the parameter. |
| `E_NOT_FOUND` | No machine has the name. | Check the name with `vm.list`. |
| `E_INVALID_VALUE` | The name matches several machines, a value is out of range, or the machine is not off. | Use the GUID; turn the machine off with `vm.power`. |
| `E_STAGE_FAILED` | The provider or its job failed. | Read the meaning in the message. |
| `E_PERMISSION` | The user may not manage virtual machines. | Run elevated or join Hyper-V Administrators. |

## Related

`vm.power` turns a machine off and on, `vm.list kind: memory` and `kind: processor` read the current settings, `vm.checkpoint` protects a machine before a change.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
