---
command: sandbox.show
group: sandbox
summary: Show one layer: its record, the steps of its plan of mounts, the programs it started, its attempts to connect, or all of them.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/sandbox.show.md -->
<!-- Responsibility:   Documents sandbox.show.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.show

## Synopsis

```text
sandbox.show <id> [name: value]...
```

## Description

`sandbox.show` returns what the store of the account knows about one copy-on-write layer. With `part: summary` it returns the record of the kind `sandbox` of the layer, with the same fields as `sandbox.list`. With `part: mounts` it returns the steps of the plan of the mounts of the layer, one record of the kind `map` per step; a layer that never ran has no plan and gives no records. With `part: processes` it returns the programs that the processes of the layer started, one record of the kind `sandbox_process` per start in their order; with `part: network` it returns the attempts to connect, one record of the kind `sandbox_net` per address, port, protocol and verdict. With `part: all` it returns the record of the layer, the steps, the programs and the attempts, in this order.

| Field of a step | Meaning |
|---|---|
| `layer` | identifier of the layer |
| `no` | number of the step, from 1 |
| `step` | `overlay_at`, `bind_alias`, `bind_readonly`, `passthrough`, `kernel` or `hide` |
| `mount_point`, `path` | the mount point, or the hidden path of a `hide` step |
| `k`, `of`, `subpath` | the number of an overlay, and for a view the overlay it shows and the part of it |
| `device`, `root`, `fs_type`, `lower_readonly` | the file system of an overlay |
| `kind` | what a `kernel` step builds (`proc`, `sys`, `dev`, `empty`) or what a `hide` step covers (`dir`, `file`) |

A path that is not valid UTF-8 is shown as `b64:` and its bytes in base64.

| Field of a `sandbox_process` record | Meaning |
|---|---|
| `layer`, `no` | identifier of the layer and number of the start, from 1 |
| `pid`, `ns_pid` | process identifier on the host and inside the layer |
| `ppid_no`, `depth` | number of the start of the parent program, and the number of programs above this one |
| `argv`, `exe`, `cwd` | arguments with the secrets replaced by `***`, the program file as the start named it, the working directory |
| `uid`, `started_ms` | user identifier on the host and milliseconds from the start of the run |

| Field of a `sandbox_net` record | Meaning |
|---|---|
| `layer`, `no` | identifier of the layer and number of the group of attempts, from 1 |
| `pid`, `process_no` | process and number of the start of the program of the first attempt |
| `call`, `family`, `proto` | `connect` or `sendto`; `inet`, `inet6`, `unix` or `other`; `tcp`, `udp` or `unknown` |
| `address`, `port` | the address, the path of a socket or `@name` of an abstract socket, and the port |
| `verdict`, `errno` | `blocked`, `allowed` or `observed`, and the error the layer gave to the program |
| `count`, `first_ms`, `last_ms` | number of attempts and milliseconds from the start of the run to the first and the last |

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `text` | required | The layer, for example sb3. |
| `part` | `enum(summary\|mounts\|processes\|network\|all)` | `summary` | The record of the layer, the steps of its plan of mounts as map records, the started programs as sandbox_process records, the attempts to connect as sandbox_net records, or all of them. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `sandbox`, `map`, `sandbox_process`, `sandbox_net` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Operating systems | `linux` |

## Examples

Show the record of a layer:

```nurt example
sandbox.show "sb3"
```

Show the plan of the mounts of a layer:

```nurt example
sandbox.show "sb3" part: mounts
```

Show the attempts of a layer to connect outside the loopback interface:

```nurt example
sandbox.show "sb3" part: network |> filter verdict != "allowed"
```

Show only the mounts that a layer keeps read-only:

```nurt example
sandbox.show "sb3" part: mounts |> filter step == "bind_readonly"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Linux. | Run the command on a Linux host through `remote.run`. |
| `E_NOT_FOUND` | The layer is not in the store; `problem` is `sandbox`. | List the layers with `sandbox.list`. |
| `E_INVALID_VALUE` | The identifier is not `sb` followed by a number. | Name the layer as `sandbox.list` shows it. |
| `E_SANDBOX_CORRUPT` | The record, the plan or a file of the events of the layer is damaged. | Discard the layer with `sandbox.discard`. |
| `E_CONFIG` | The engine has no state directory. | Configure the state directory of the engine. |

## Related

`sandbox.list`, `sandbox.discard`, `sandbox.check`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
