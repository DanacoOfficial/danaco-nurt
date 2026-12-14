---
command: vm.remove
group: hyperv
summary: Destroy the definition of a virtual machine; the files of its disks stay.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/vm.remove.md -->
<!-- Responsibility:   Documents vm.remove. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.remove

## Synopsis

```text
vm.remove <name>
```

## Description

`vm.remove` destroys the definition of one Hyper-V virtual machine, with its checkpoints and its settings. The files of its virtual hard disks are not deleted; remove them with `remove` when they are no longer needed. The command replaces `Remove-VM`.

The command is irreversible: the definition cannot be restored, and `undo` reports it as irreversible. The preview names the machine and its state and says that the disk files stay. The disk files stay, so the data of the machine is not lost, but its settings and checkpoints must be created again.

A machine must be off; a machine in another state ends the command with `E_INVALID_VALUE` and names the state, and `vm.power action: stop` turns it off.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name or GUID of the machine. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | Irreversible: the definition of the machine, its checkpoints and its settings are lost. The preview names the machine and its state; the virtual hard disks are not deleted. |
| Operating systems | `windows` |

## Examples

Turn a machine off and destroy its definition.

```nurt example
vm.power "web02" action: stop force: true
```

Destroy the definition of the machine.

```nurt example
vm.remove "web02"
```

Show which definition would be removed.

```nurt example
vm.remove "web02" preview: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_MISSING_PARAM` | `name` is missing. | Give the parameter. |
| `E_NOT_FOUND` | No machine has the name. | Check the name with `vm.list`. |
| `E_INVALID_VALUE` | The name matches several machines, or the machine is not off. | Use the GUID; turn the machine off. |
| `E_STAGE_FAILED` | The provider or its job failed. | Read the meaning in the message. |
| `E_PERMISSION` | The user may not manage virtual machines. | Run elevated or join Hyper-V Administrators. |

## Related

`vm.power` turns a machine off, `vm.list` shows the machines, `vm.create` defines a machine.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
