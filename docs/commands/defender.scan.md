---
command: defender.scan
group: defender
summary: Start a quick, full or custom scan of Microsoft Defender and wait for its end.
since: 0.1.7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/defender.scan.md -->
<!-- Responsibility:   Documents defender.scan. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# defender.scan

## Synopsis

```text
defender.scan [<kind>] [name: value]...
```

## Description

`defender.scan` calls the static method `Start` of the class `MSFT_MpScan` and returns when the scan has ended. It replaces `Start-MpScan`. A quick scan reads the places where malware usually stays, a full scan every file and running program, a custom scan the files under `path`. The threats found are read with `defender.status threat`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `kind` | `enum(quick\|full\|custom)` | `quick` | The kind of the scan. |
| `path` | `path` | none | File or directory of a custom scan. |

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
| Reversibility conditions | A scan reads files and may quarantine the threats it finds; it changes no setting that undo could restore. |
| Operating systems | `windows` |

## Examples

Run a quick scan.

```nurt example
defender.scan
```

Scan one directory.

```nurt example
defender.scan custom path: "C:/Users/user/Downloads"
```

Run a full scan of all files and running programs.

```nurt example
defender.scan full
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_MISSING_PARAM` | A custom scan has no `path`. | Give `path`. |
| `E_INVALID_VALUE` | `path` is given to a quick or full scan. | Use the kind custom. |
| `E_STAGE_FAILED` | The method returned an error code; the code is in the details. | Read the code; check that Defender is the active antivirus. |
| `E_PERMISSION` | The user may not start a scan. | Run elevated. |

## Related

`defender.status threat` lists what the scan found, `defender.update` brings the signatures up to date before a scan.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
