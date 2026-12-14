---
command: defender.update
group: defender
summary: Update the signatures of Microsoft Defender.
since: 0.1.7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/defender.update.md -->
<!-- Responsibility:   Documents defender.update. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# defender.update

## Synopsis

```text
defender.update [name: value]...
```

## Description

`defender.update` calls the static method `Update` of the class `MSFT_MpSignature` and returns when the update has ended. It replaces `Update-MpSignature`. The preview names the version of the signatures before the update; `defender.status` reads the new one.

| `source` | Source |
|---|---|
| `server` | the internal definition update server |
| `microsoft_update` | Microsoft Update |
| `mmpc` | the Microsoft Malware Protection Center |
| `share` | the file share of the settings |

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `source` | `enum(server\|microsoft_update\|mmpc\|share)` | none | Source of the signatures; the order of the settings when omitted. |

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
| Reversibility conditions | The previous signatures are not kept, so the update cannot be undone. |
| Operating systems | `windows` |

## Examples

Update the signatures.

```nurt example
defender.update
```

Update from Microsoft Update.

```nurt example
defender.update source: microsoft_update
```

Update from the Microsoft Malware Protection Center.

```nurt example
defender.update source: mmpc
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_STAGE_FAILED` | The method returned an error code, for example without access to the source; the code is in the details. | Check the network and the source. |
| `E_PERMISSION` | The user may not update the signatures. | Run elevated. |

## Related

`defender.status` reads the version of the signatures, `defender.scan` scans with them.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
