---
command: vm.power
group: hyperv
summary: Start, stop, save, pause, resume or reset a virtual machine and wait for the new state.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/vm.power.md -->
<!-- Responsibility:   Documents vm.power. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# vm.power

## Synopsis

```text
vm.power <name> <action> [name: value]...
```

## Description

`vm.power` changes the power state of one Hyper-V virtual machine through the provider `root\virtualization\v2` of WMI and waits until the machine has the new state. It replaces `Start-VM`, `Stop-VM`, `Save-VM`, `Suspend-VM`, `Resume-VM` and `Restart-VM -Force`.

| `action` | Result | Allowed from |
|---|---|---|
| `start` | `running` | `off`, `saved`, `paused` |
| `stop` | `off` | `running`, `paused`; with `force` also `saved` |
| `save` | `saved` | `running`, `paused` |
| `pause` | `paused` | `running` |
| `resume` | `running` | `paused` |
| `reset` | `running` | `running` |

`stop` asks the guest to shut down through the integration service and waits for the machine to turn off; with `force` the machine is turned off at once, as when the power is cut. A machine that already has the requested state is left alone: the report states `unchanged`. An action that the current state does not allow ends with `E_INVALID_VALUE` and names the state.

The change is a change of the target `vm:<GUID>` from the state before to the state after. `undo` makes the opposite change: `stop` after `start`, `start` after `stop` or `save`, `resume` after `pause`, and `pause` after `resume`. A reset discards the memory of the machine and cannot be undone; a saved state that `stop` with `force` discards is lost for good. The catalog marks the action `reset` as irreversible and the preview names it.

`wait` limits the wait for the new state; when the machine does not reach it in time, the command ends with `E_TIMEOUT` and the change stays in progress.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name or GUID of the machine. |
| `action` | `enum(start\|stop\|save\|pause\|resume\|reset)` | required | The change of the power state. |
| `force` | `bool` | `false` | Turn the machine off without asking the guest to shut down. |
| `wait` | `duration` | `2m` | Time to wait for the machine to reach the new state. |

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
| Reversibility conditions | `undo` makes the opposite change: stop after start, start after stop or save, resume after pause. A reset discards the memory of the machine and cannot be undone; a saved state that a stop discards is lost. |
| Operating systems | `windows` |
| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `reset` | `external` | `irreversible` | Applies when action is reset. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `reset` | `external` | `irreversible` | Applies when action is reset. |

## Examples

Start a machine.

```nurt example
vm.power "web01" action: start
```

Shut a machine down through the guest and wait up to five minutes.

```nurt example
vm.power "web01" action: stop wait: 5m
```

Turn a machine off at once.

```nurt example
vm.power "web01" action: stop force: true
```

Save the state of a machine to disk before maintenance.

```nurt example
vm.power "web01" action: save
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_MISSING_PARAM` | `name` or `action` is missing. | Give the parameter. |
| `E_NOT_FOUND` | No machine has the name. | Check the name with `vm.list`. |
| `E_INVALID_VALUE` | The name matches several machines, or the state does not allow the action. | Use the GUID; read the state with `vm.list`. |
| `E_STAGE_FAILED` | The provider returned an error code or the job failed; the code and its meaning are in the details. | Read the meaning in the message. |
| `E_TIMEOUT` | The machine did not reach the state within `wait`. | Raise `wait`; check the guest. |
| `E_PERMISSION` | The user may not manage virtual machines. | Run elevated or join Hyper-V Administrators. |

## Related

`vm.list` reads the state, `vm.checkpoint` protects a machine before a risky change, `vm.modify` changes its memory and processors.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
