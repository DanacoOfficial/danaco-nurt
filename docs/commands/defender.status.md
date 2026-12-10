---
command: defender.status
group: defender
summary: Read the state of Microsoft Defender, its settings, the threats found or their detections.
since: 0.1.7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/defender.status.md -->
<!-- Responsibility:   Documents defender.status. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# defender.status

## Synopsis

```text
defender.status [<kind>] [name: value]...
```

## Description

`defender.status` reads the provider `root\Microsoft\Windows\Defender` of WMI and returns one record per object. It replaces `Get-MpComputerStatus`, `Get-MpPreference`, `Get-MpThreat` and `Get-MpThreatDetection`.

| `kind` | Class | Usual properties |
|---|---|---|
| `status` | `MSFT_MpComputerStatus` | the switches of the protection, the versions and dates of the signatures and of the engine, the ends of the last scans |
| `preference` | `MSFT_MpPreference` | real time monitoring, the exclusions, the scan schedule, the update interval |
| `threat` | `MSFT_MpThreat` | identifier, name, severity, category, whether active and whether run, resources |
| `detection` | `MSFT_MpThreatDetection` | identifier, threat, times, status, result of the action, resources, process |

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `kind` | `enum(status\|preference\|threat\|detection)` | `status` | What to read. |
| `properties` | `list<text>` | none | Properties to return; the usual ones when omitted. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `cim_object` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Operating systems | `windows` |

## Examples

Read whether the protection is on and how old the signatures are.

```nurt example
defender.status
```

List the exclusions.

```nurt example
defender.status preference properties: ["ExclusionPath", "ExclusionExtension", "ExclusionProcess"]
```

List the active threats.

```nurt example
defender.status threat |> filter properties."IsActive" == true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Windows. | Run the command on the host through `remote.run` or `remote.exec`. |
| `E_NOT_FOUND` | The provider of Defender is absent: Defender is not installed or another antivirus replaced it. | Read the state of the security center of Windows. |
| `E_PERMISSION` | The user may not read the settings of Defender. | Run elevated. |

## Related

`defender.scan` starts a scan, `defender.update` updates the signatures, `defender.exclusion` changes the exclusions.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
