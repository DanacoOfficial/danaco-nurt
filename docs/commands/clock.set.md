---
command: clock.set
group: administration
summary: Set the date and time of the clock.
since: 0.1.1
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/clock.set.md -->
<!-- Responsibility:   Documents clock.set. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# clock.set

## Synopsis

```text
clock.set <time>
```

## Description

`clock.set` sets the date and time of the clock to an instant in UTC: `clock_settime(2)` on Linux (`date -u -s` when it is not available, with the note `native_fallback`), `date -u` on macOS and `SetSystemTime` on Windows (with `date` and `time` of `cmd` as the fallback). Setting the time is irreversible: the previous reading is lost, so `undo` cannot restore it and the report lists the change as irreversible. A system with network time switched on corrects the clock again; switch it off first with `clock.ntp`.

The previous value is read before the change and recorded as the target `clock:time`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `time` | `instant` | required | New time; an instant in UTC. |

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
| Reversibility conditions | The previous reading of the clock cannot be restored. |
| External use | `system_program`: `timedatectl`, `systemsetup`, `tzutil`, `date`, `reg`, `sc`, `cmd`; On Linux the time zone and network time go through systemd-timedated on the system bus and the clock through clock_settime(2), with timedatectl and date as the fallback; elsewhere the clock is read and set through systemsetup and tzutil; on Windows the clock is set through SetSystemTime, with cmd (date and time) as the fallback, and the time service is read from the registry (reg) and switched with sc and net start or net stop run by cmd. |

## Examples

Set the clock.

```nurt example
clock.set "2026-11-21T09:12:00Z" privilege: elevated
```

Set the clock to midnight UTC.

```nurt example
clock.set "2027-01-01T00:00:00Z" privilege: elevated
```

Set the clock to the last minute of the year.

```nurt example
clock.set "2026-12-31T23:59:00Z" privilege: elevated
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_TYPE` | `time` is not an instant. | Write an instant such as `2026-11-21T09:12:00Z`. |
| `E_PRIVILEGE` | The program of the system refused the change for want of rights. | Repeat the call with `privilege: elevated`. |

## Related

`clock.ntp`, `clock.timezone_set`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
