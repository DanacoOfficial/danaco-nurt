---
command: signals
group: system
summary: List the signals of the system with numbers, default actions and Windows equivalents.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/signals.md -->
<!-- Responsibility:   Reference of the `signals` command: list the signals of the system with numbers, default actions and Windows equivalents. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# signals

## Synopsis

```text
signals [<signal>]
```

## Description

Lists the signals of the system that runs the command, with the numbers of that
system: `kill -l` of a shell. The numbers differ between systems, for example
`USR1` is 10 on Linux and 30 on macOS, so a number written in a program is
always read against this list.

Every record has the fields `name` (without the prefix `SIG`, in upper case),
`number`, `action` (what the signal does to a program that neither handles nor
ignores it: `terminate`, `core_dump`, `ignore`, `stop` or `continue`),
`description` and `windows`. `windows` is the action of the system that the
signal stands for on Windows, or `null` when Windows has no equivalent:
`ctrl_c_event`, `ctrl_break_event`, `terminate_process`, `suspend_threads` or
`resume_threads`. On Windows the names are the standard ones with the numbers
of Linux, and the record `BREAK` is added.

`signals "usr1"` and `signals 10` give the record of one signal and fail with
`E_INVALID_VALUE` for a name or a number the system does not have, and with
`E_NOT_FOUND` for a number without a name.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `signal` | `enum(terminate\|kill\|interrupt\|hangup\|term\|int\|hup\|quit\|usr1\|usr2\|cont\|stop\|tstp\|winch\|alrm\|pipe\|chld\|abrt\|ill\|trap\|bus\|fpe\|segv\|ttin\|ttou\|urg\|xcpu\|xfsz\|vtalrm\|prof\|io\|pwr\|sys\|stkflt\|emt\|info\|break) \| int \| text` | none | Only this signal, given by name or number. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `any` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

List every signal of the system.

```nurt example
signals
```

Find the number of `SIGUSR1` on this system.

```nurt example
signals usr1 |> select number
```

Show what each signal stands for on Windows.

```nurt example
signals |> select name windows
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | The text is not a signal of this system. | List the signals with `signals`. |
| `E_NOT_FOUND` | The system has no signal with this number. | List the signals with `signals`. |

## Related

`signal`, `stop`, `suspend`, `resume`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
