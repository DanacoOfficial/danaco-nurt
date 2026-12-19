---
command: sandbox.show
group: sandbox
summary: Show one layer: its record, the steps of its plan of mounts, or both.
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
<!-- Version:          0.1.13, 2026-12-19 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.show

## Synopsis

```text
sandbox.show <id> [name: value]...
```

## Description

`sandbox.show` returns what the store of the account knows about one copy-on-write layer. With `part: summary` it returns the record of the kind `sandbox` of the layer, with the same fields as `sandbox.list`. With `part: mounts` it returns the steps of the plan of the mounts of the layer, one record of the kind `map` per step; a layer that never ran has no plan and gives no records. With `part: all` it returns the record of the layer and then the steps.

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

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `text` | required | The layer, for example sb3. |
| `part` | `enum(summary\|mounts\|all)` | `summary` | The record of the layer, the steps of its plan of mounts as map records, or both. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `sandbox`, `map` |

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
| `E_SANDBOX_CORRUPT` | The record or the plan of the layer is damaged. | Discard the layer with `sandbox.discard`. |
| `E_CONFIG` | The engine has no state directory. | Configure the state directory of the engine. |

## Related

`sandbox.list`, `sandbox.discard`, `sandbox.check`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
