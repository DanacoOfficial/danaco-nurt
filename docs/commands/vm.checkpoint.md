---
command: vm.checkpoint
group: hyperv
summary: Take, apply or remove a checkpoint of a virtual machine.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/vm.checkpoint.md -->
<!-- Responsibility:   Documents vm.checkpoint. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.checkpoint

## Synopsis

```text
vm.checkpoint <name> [<checkpoint>] [name: value]...
```

## Description

`vm.checkpoint` takes, applies or removes a checkpoint of one Hyper-V virtual machine. It replaces `Checkpoint-VM`, `Restore-VMSnapshot` and `Remove-VMSnapshot`.

| `action` | Effect | Undo |
|---|---|---|
| `create` | Takes a full checkpoint. `checkpoint` names it; the provider chooses a name when omitted. | `undo` removes the checkpoint that was taken |
| `apply` | Returns the machine to the checkpoint named by `checkpoint`. | Irreversible: the changes made since the checkpoint was taken are discarded |
| `remove` | Deletes the checkpoint named by `checkpoint` and merges its disks into the parent. | Irreversible: a removed checkpoint cannot be restored |

`checkpoint` is the name or the `InstanceID` of the checkpoint; a name that several checkpoints have ends with `E_INVALID_VALUE`, and `vm.list kind: checkpoint` lists the identifiers. `create` records the target `vm:<GUID>/checkpoint:<InstanceID>` from `absent` to `present`; `apply` records the target `vm:<GUID>` from the state of the machine to `checkpoint:<name>`.

The preview of `apply` and `remove` names the irreversible effect before anything runs. To keep a way back before `apply`, take a checkpoint first with `action: create`. A machine that is in a transition of state ends the command with `E_INVALID_VALUE`; wait for the transition to end.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name or GUID of the machine. |
| `action` | `enum(create\|apply\|remove)` | `create` | Take a checkpoint, return the machine to one, or delete one. |
| `checkpoint` | `text` | none | Name or InstanceID of the checkpoint to apply or remove; the name of the new checkpoint for create. |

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
| Reversibility conditions | `undo` removes a checkpoint that was taken. Applying a checkpoint discards the changes made since it was taken and removing one merges it into the disks; neither can be undone. |
| Operating systems | `windows` |
| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `apply` | `external` | `irreversible` | Applies when action is apply. |
| `remove` | `external` | `irreversible` | Applies when action is remove. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `apply` | `external` | `irreversible` | Applies when action is apply. |
| `remove` | `external` | `irreversible` | Applies when action is remove. |

## Examples

Take a checkpoint before an update.

```nurt example
vm.checkpoint "web01" checkpoint: "before-update"
```

List the checkpoints of the machine.

```nurt example
vm.list "web01" kind: checkpoint
```

Return the machine to the checkpoint.

```nurt example
vm.checkpoint "web01" "before-update" action: apply
```

Delete the checkpoint.

```nurt example
vm.checkpoint "web01" "before-update" action: remove
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_MISSING_PARAM` | `apply` or `remove` has no `checkpoint`. | Name the checkpoint. |
| `E_NOT_FOUND` | No machine or no checkpoint has the name. | Check with `vm.list`. |
| `E_INVALID_VALUE` | The name matches several objects, or the machine is in a transition of state. | Use the GUID or the InstanceID; wait. |
| `E_STAGE_FAILED` | The provider or its job failed. | Read the meaning in the message. |
| `E_PERMISSION` | The user may not manage virtual machines. | Run elevated or join Hyper-V Administrators. |

## Related

`vm.list` with `kind: checkpoint` lists checkpoints, `vm.power` changes the power state, `vm.remove` destroys a machine.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
