---
command: sandbox.list
group: sandbox
summary: List the layers of the session in the order of their numbers, with their state, sizes and the next steps; layers that the retention no longer keeps are removed first.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/sandbox.list.md -->
<!-- Responsibility:   Documents sandbox.list.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-19 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.list

## Synopsis

```text
sandbox.list [name: value]...
```

## Description

`sandbox.list` returns one record of the kind `sandbox` for every copy-on-write layer of the session, in the order of the numbers `sb1`, `sb2` and so on. The layers are kept in the store of the account, `<state>/sandbox/` in the state directory of the engine.

Before the list is read, the retention removes the layers that the configuration no longer keeps: ended layers older than `sandbox.retention`, `pending` and `partial` layers older than `sandbox.pending_max_age`, and the oldest ended layers above `sandbox.max_layers` or `sandbox.store_max_size`. A layer that a process holds is never removed. A failure of the retention leaves the layers for the next call and does not hide the list.

A layer in the state `creating`, `running` or `exporting` whose process ended is shown as `lost`; a layer that a further run continued gets its earlier state and changes back. A layer whose record is damaged is left out of the list; `sandbox.show` names its damage and `sandbox.discard` removes it.

| Field | Meaning |
|---|---|
| `id` | identifier `sb<N>` |
| `state` | `creating`, `running`, `exporting`, `pending`, `partial`, `committed`, `discarded`, `failed` or `lost` |
| `session` | session that created the layer |
| `created`, `finished` | creation and the end of the last run |
| `mode`, `identity`, `net`, `store` | how the layer runs: the mode, the identity of the program, the network and the store of the writes |
| `command`, `cwd`, `exit_code` | the program of the first run, its directory and the exit code of the last run |
| `limit`, `used` | the largest size of the writes and the size of the store of the layer |
| `mounts_overlaid`, `mounts_readonly`, `mounts_hidden` | numbers of overlays, read-only mounts and hidden paths |
| `entries`, `created_files`, `modified`, `deleted`, `attributes`, `links`, `conflicts` | counts of the changes |
| `processes`, `net_attempts` | counts of the recorded processes and attempts to connect |
| `applied`, `committed_op` | whether every change is in the system, and the log operation of the last commit |
| `notes` | short notes, such as `fs_readonly:/mnt/data` |
| `next` | ready program lines for the next steps |

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `state` | `enum(any\|creating\|running\|exporting\|pending\|partial\|committed\|discarded\|failed\|lost)` | `any` | Only layers in this state; a layer whose process ended while it ran is lost. |
| `all_sessions` | `bool` | `false` | Also the layers of the other sessions of the account. |
| `limit` | `int` | none | Only this number of the last layers. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `sandbox` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Operating systems | `linux` |

The command changes no file of the system; the retention removes layers from the store of the account only.

## Examples

List the layers of the session:

```nurt example
sandbox.list
```

List the layers that wait for a commit or a discard:

```nurt example
sandbox.list state: pending
```

Show the last three layers of every session of the account:

```nurt example
sandbox.list all_sessions: true limit: 3 |> select id state session used
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Linux. | Run the command on a Linux host through `remote.run`. |
| `E_CONFIG` | The engine has no state directory. | Configure the state directory of the engine. |
| `E_IO` | The store of the layers cannot be read. | Check the disk that holds `<state>/sandbox/`. |
| `E_PERMISSION` | The account may not read the store of the layers. | Check the rights of `<state>/sandbox/`. |

## Related

`sandbox.show`, `sandbox.discard`, `sandbox.check`, `run`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
