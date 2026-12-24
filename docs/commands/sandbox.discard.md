---
command: sandbox.discard
group: sandbox
summary: Remove a layer, or every layer older than a duration, from the store of the account; the system is not touched.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/sandbox.discard.md -->
<!-- Responsibility:   Documents sandbox.discard.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-19 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.discard

## Synopsis

```text
sandbox.discard [<id>] [name: value]...
```

## Description

`sandbox.discard` removes copy-on-write layers from the store of the account with their content. The files of the system are not changed: a layer holds writes that were never moved into the system.

With an identifier the command removes that layer in any state, also a layer whose record is damaged. A layer whose program runs or whose changes are being exported is refused with `E_IN_USE`. With `older_than` the command removes every layer of the account that no process holds and whose last run ended, or that was created, longer ago than the duration.

The preview lists the layers and their directories. The effect is irreversible with the reason `purged`: the content of a discarded layer is not kept. The result has one record of the kind `effect` per layer, with the target `sandbox:sb<N>`, the action `discard` and the counter `bytes`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `text` | none | The layer to discard, for example sb3; a layer whose program runs is refused. |
| `older_than` | `duration` | none | Instead of one layer, every layer of the account that no process holds and whose last run ended longer ago. |

The call names either `id` or `older_than`.

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | The content of a discarded layer is lost; the files of the system are not changed. |
| Operating systems | `linux` |

## Examples

Discard one layer:

```nurt example
sandbox.discard "sb3"
```

Discard every layer whose last run ended more than one day ago:

```nurt example
sandbox.discard older_than: 1d
```

Discard a layer that was lost when its process ended:

```nurt example
sandbox.discard "sb7"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Linux. | Run the command on a Linux host through `remote.run`. |
| `E_NOT_FOUND` | The layer is not in the store; `problem` is `sandbox`. | List the layers with `sandbox.list`. |
| `E_INVALID_VALUE` | The identifier is not `sb` followed by a number. | Name the layer as `sandbox.list` shows it. |
| `E_IN_USE` | The program of the layer runs or its changes are being exported. | Wait until the program ends. |
| `E_MISSING_PARAM` | The call names neither a layer nor `older_than`. | Name the layer or the age. |
| `E_PARAM_CONFLICT` | The call names both a layer and `older_than`. | Keep one of them. |
| `E_CONFIG` | The engine has no state directory. | Configure the state directory of the engine. |

## Related

`sandbox.list`, `sandbox.show`, `trash.purge`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
