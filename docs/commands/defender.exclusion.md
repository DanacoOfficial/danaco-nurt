---
command: defender.exclusion
group: defender
summary: Add or remove an exclusion of Microsoft Defender: a path, a file name extension or a process.
since: 0.1.7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/defender.exclusion.md -->
<!-- Responsibility:   Documents defender.exclusion. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# defender.exclusion

## Synopsis

```text
defender.exclusion <value> [name: value]...
```

## Description

`defender.exclusion` calls the static method `Add` or `Remove` of the class `MSFT_MpPreference` with `ExclusionPath`, `ExclusionExtension` or `ExclusionProcess`. It replaces `Add-MpPreference -ExclusionPath` and `Remove-MpPreference -ExclusionPath` and their forms for extensions and processes. A value that is already in the list, or already absent, is left alone: the report states `unchanged`. Values are compared without regard to case.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `value` | `text` | required | The path, the extension (such as `log`) or the program of the exclusion. |
| `kind` | `enum(path\|extension\|process)` | `path` | The list of exclusions. |
| `action` | `enum(add\|remove)` | `add` | Add the value to the list or remove it. |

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
| Reversibility conditions | `undo` makes the opposite change: it removes an added exclusion and adds a removed one. |
| Operating systems | `windows` |

## Examples

Exclude a build directory from scanning.

```nurt example
defender.exclusion "C:/src/app/target"
```

Exclude the files with the extension log.

```nurt example
defender.exclusion "log" kind: extension
```

Remove an exclusion.

```nurt example
defender.exclusion "C:/src/app/target" action: remove
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_MISSING_PARAM` | `value` is missing. | Give the value. |
| `E_INVALID_VALUE` | The value is empty, or `kind` or `action` is not one of the words. | Give a value and a listed word. |
| `E_STAGE_FAILED` | The method returned an error code; the code is in the details. | Read the code; a setting of a group policy may forbid the change. |
| `E_PERMISSION` | The user may not change the settings of Defender. | Run elevated. |

## Related

`defender.status preference` lists the exclusions, `undo` reverses a change.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
