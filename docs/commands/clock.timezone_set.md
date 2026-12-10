---
command: clock.timezone_set
group: administration
summary: Set the time zone of the system.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/clock.timezone_set.md -->
<!-- Responsibility:   Documents clock.timezone_set. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# clock.timezone_set

## Synopsis

```text
clock.timezone_set <zone>
```

## Description

`clock.timezone_set` sets the time zone of the system: `SetTimezone` of `org.freedesktop.timedate1` on Linux (`timedatectl set-timezone` when the bus does not answer, with the note `native_fallback`), `systemsetup -settimezone` on macOS and `tzutil /s` on Windows, where `zone` is a Windows identifier such as `W. Europe Standard Time`. A zone that the system already has changes nothing. `undo` sets the previous zone.

The previous value is read before the change and recorded as the target `clock:timezone`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `zone` | `text` | required | Name of the time zone, for example Europe/Warsaw; on Windows the identifier such as W. Europe Standard Time. |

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
| Reversibility conditions | `undo` sets the previous time zone. |
| External use | `system_program`: `timedatectl`, `systemsetup`, `tzutil`, `date`, `reg`, `sc`, `cmd`; On Linux the time zone and network time go through systemd-timedated on the system bus and the clock through clock_settime(2), with timedatectl and date as the fallback; elsewhere the clock is read and set through systemsetup and tzutil; on Windows the clock is set through SetSystemTime, with cmd (date and time) as the fallback, and the time service is read from the registry (reg) and switched with sc and net start or net stop run by cmd. |

## Examples

Set the time zone of the system.

```nurt example
clock.timezone_set "Europe/Warsaw" privilege: elevated
```

Use UTC.

```nurt example
clock.timezone_set "UTC" privilege: elevated
```

Set a Windows time zone.

```nurt example
clock.timezone_set "W. Europe Standard Time" privilege: elevated
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | `zone` is not a time zone name. | Write a name of the time zone database. |
| `E_PRIVILEGE` | The program of the system refused the change for want of rights. | Repeat the call with `privilege: elevated`. |
| `E_STAGE_FAILED` | The system does not know the zone. | List the zones with `timedatectl list-timezones`. |

## Related

`clock.ntp`, `clock.set`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
