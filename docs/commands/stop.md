---
command: stop
group: core
summary: Stop jobs, processes or services.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/stop.md -->
<!-- Responsibility:   Reference of the `stop` command: stop jobs, processes or services. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# stop

## Synopsis

```text
job|process|service |> stop [name: value]...
```

## Description

Stops every input job: the signal `signal` goes to the whole process group
or job object of the program, and after `grace` the remaining processes are
killed. The command returns after the job has ended and its final record,
its detected changes and its trash entry are written.

Only running and suspended jobs can be stopped. Job and process records are
handled by this implementation (the signal goes to the process of a `process`
record); service records are handled by the implementations of the system
commands, selected by the record kind of the input.

`stop` takes its records from the previous stage and cannot start a program.
`stop "j1"`, `stop 4242` and `stop "nginx"` are refused with `E_TYPE`, and the
`fix` of the error holds the program to send instead. The shape of each
identifier gives the kind: `j` followed by digits is a job, an integer is a
process and any other text is a service. A list that mixes kinds gets one
program per identifier, since the kinds are read by different sources.

| Written | Program in `fix` |
|---|---|
| `stop "j1"` | `jobs "j1" \|> stop` |
| `stop 4242` | `processes pid: 4242 \|> stop` |
| `stop "nginx"` | `services "nginx" \|> stop` |

`signal` is any signal of the system, by name (`usr1`, `SIGUSR1`, `winch`) or by
number (`10`); `signals` lists them. `signals` writes the names in the form
of the system (`TERM`, `USR1`); `stop` reads a name in any case, so `signal: TERM`
is corrected to `signal: term` and `signal: "TERM"` is read as written. `terminate`, `kill`, `interrupt` and
`hangup` end a program by default. Any other signal can be handled by the
program, so `stop` waits `grace` for the end after it and then kills the
program; `signal` sends a signal and leaves the program running. A suspended
program that is stopped by `terminate` or by another signal than `stop` is
resumed first, so that the signal reaches it.

On Windows `terminate`, `interrupt`, `hangup` and `kill` end the program, as
`TerminateProcess` does, and a console program group receives a console
event first where the console is shared. `quit` and `break` are the console
break, and `stop`, `tstp` and `cont` suspend and resume every thread of the
process. Any other signal, such as `usr1` or `winch`, has no equivalent on
Windows and fails with `E_OS_ONLY`; the fix is `signals`, which lists the
signals with their Windows equivalents.

**Privilege.** System units need the administrator: write `privilege: elevated` on the stage. `undo` of the entry starts the services that the command stopped; stopping a process or a job is irreversible.

```nurt
services name: "nginx" |> stop privilege: elevated
```

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `signal` | `enum(terminate\|kill\|interrupt\|hangup\|term\|int\|hup\|quit\|usr1\|usr2\|cont\|stop\|tstp\|winch\|alrm\|pipe\|chld\|abrt\|ill\|trap\|bus\|fpe\|segv\|ttin\|ttou\|urg\|xcpu\|xfsz\|vtalrm\|prof\|io\|pwr\|sys\|stkflt\|emt\|info\|break) \| int \| text` | `terminate` | Signal sent first: a name such as usr1 or SIGUSR1, or a number; a signal other than terminate, kill, interrupt and hangup is followed by kill after grace when the program goes on. |
| `grace` | `duration` | `5s` | Time to wait before the process is killed. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `job`, `process`, `service` | `effect` |

Input `job`, `process` or `service` records. Produces one `effect` record per
input record; for a job its `job` field holds the final job record with the
state `stopped`.

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |

## Examples

Stop job `j7`.

```nurt example
jobs "j7" |> stop
```

```text expected
stopped  job:j7
```

Stop all running jobs at once, without a grace period.

```nurt example
jobs state: running |> stop signal: kill
```

Interrupt job `j3` and kill it after ten seconds.

```nurt example
jobs "j3" |> stop signal: interrupt grace: 10s
```

Ask a worker to quit with `SIGQUIT` and kill it after two seconds.

```nurt example
processes pid: 4132 |> stop signal: quit grace: 2s
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_JOB_STATE` | The job has already ended or lost its supervisor. | Read the job with `jobs "j7"`. |
| `E_UNKNOWN_JOB` | No job has the identifier. | Use one of the identifiers in `candidates`. |
| `E_TIMEOUT` | The supervisor of the job did not answer. | Read the state with `jobs "j7"`. |
| `E_INVALID_VALUE` | `signal` is not a name or a number of a signal of the system. | List them with `signals`. |
| `E_OS_ONLY` | The signal has no equivalent on Windows. | List the equivalents with `signals`. |

## Related

`jobs`, `suspend`, `resume`, `remove`, `signal`, `signals`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
