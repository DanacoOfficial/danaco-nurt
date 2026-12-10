---
command: signal
group: system
summary: Send a signal, by name or number, to jobs or processes.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/signal.md -->
<!-- Responsibility:   Reference of the `signal` command: send a signal, by name or number, to jobs or processes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# signal

## Synopsis

```text
job|process |> signal <signal> [name: value]...
```

## Description

Sends `signal` to every input job or process and leaves it running, unless the
program ends because of the signal. It is `kill -SIGNAL` of a shell and
`process.kill` of Node.js. `stop` is the command that ends a program: it
sends a signal and kills the program after `grace`.

`signal` is a name (`usr1`, `SIGUSR1`, `USR1`, `terminate`) or a number. A
number is read against the table of the system that runs the command, as `kill`
reads it, because the numbers of `USR1`, `USR2`, `CHLD`, `CONT` and `STOP`
differ between Linux and macOS. `signals` lists the names and the numbers. The
number `0` sends nothing and fails when the target cannot be signalled, as
`kill -0` does.

A job receives the signal in its whole process group, so the signal reaches
every process of the job. A process record is signalled alone, after the start
time of the process was compared with the start time of the record, so that a
process that received the identifier after the listed one ended is never
signalled. `group: true` sends the signal to the whole process group of the
process; the group of the console itself is refused with `E_INVALID_VALUE`. The
signals `stop` and `cont` of a job go through `suspend` and `resume`, so the
state of the job and the time it was suspended stay true.

On Windows, which has no signals, the names stand for the actions of the
system, listed in the column `windows` of `signals`:

| Signal | Windows |
|---|---|
| `int` | `CTRL_C_EVENT` to the process group of the program |
| `quit`, `break` | `CTRL_BREAK_EVENT` to the process group of the program |
| `term`, `hup`, `abrt`, `kill` | `TerminateProcess`, or the end of the job object |
| `stop`, `tstp` | suspension of every thread of the process |
| `cont` | resumption of every thread of the process |

A console event reaches only a program that shares the console and has its own
process group; for another program the command fails with `E_UNSUPPORTED` and
the fix is `stop`. Every other signal, such as `usr1`, `usr2`, `winch` or `alrm`,
has no equivalent and fails with `E_OS_ONLY` and the fix `signals`; the command
does not pretend to send it.

**Receiving.** A program of the command line receives the signals that end it
and runs the handlers `on_signal interrupt`, `on_signal terminate` and
`on_signal hangup`, then the cleanups of `on_exit`, and rolls back the entry
that was running:

| Unix | Windows | Handler |
|---|---|---|
| `SIGINT` | Ctrl-C, Ctrl-Break | `interrupt` |
| `SIGTERM` | logoff, shutdown | `terminate` (also runs `hangup`) |
| `SIGHUP` | closing of the console | `hangup` |

A second signal ends the process at once, for a program that does not react to
the first. On Windows the system ends a closing console after about five
seconds, so the handlers have 4.5 seconds. The signals are received by the
process of the command line (`nurt exec`, `nurt <program>`, a script and a
program file); the servers answer many programs and end them by cancellation.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `signal` | `enum(terminate\|kill\|interrupt\|hangup\|term\|int\|hup\|quit\|usr1\|usr2\|cont\|stop\|tstp\|winch\|alrm\|pipe\|chld\|abrt\|ill\|trap\|bus\|fpe\|segv\|ttin\|ttou\|urg\|xcpu\|xfsz\|vtalrm\|prof\|io\|pwr\|sys\|stkflt\|emt\|info\|break) \| int \| text` | required | Name such as usr1, SIGHUP or terminate, or a number of the system; 0 only checks that the target can be signalled. |
| `group` | `bool` | `false` | Send the signal to the whole process group of a process; a job always receives it as a group. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `job`, `process` | `effect` |

Input `job` or `process` records. Produces one `effect` record per input
record; `action` is `signal` and the name of the signal, `before` is the state
of the target when the signal was sent, and for a job the field `job` holds the
job record after the signal.

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |

## Examples

Ask a server to reload its configuration.

```nurt example
processes name: "nginx" |> signal hup
```

Send `SIGUSR1` to job `j7`, as `kill -USR1` does.

```nurt example
jobs "j7" |> signal usr1
```

Check that a process can be signalled without sending anything.

```nurt example
processes pid: 4132 |> signal 0
```

Tell every process of a process group that the terminal was resized.

```nurt example
processes pid: 4132 |> signal winch group: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | The text is not a signal of this system, or the group is the group of the console. | List the signals with `signals`. |
| `E_OS_ONLY` | The signal has no equivalent on Windows. | List the equivalents with `signals`. |
| `E_UNSUPPORTED` | A console event cannot reach a program with a console of its own. | End the program with `stop`. |
| `E_JOB_STATE` | The job has ended or lost its supervisor. | Read the job with `jobs "j7"`. |
| `E_NOT_FOUND` | The process ended, or its identifier belongs to another process now. | List the processes again. |
| `E_PERMISSION` | The account may not signal the process. | Run the command with the privilege of the owner of the process. |

## Related

`signals`, `stop`, `suspend`, `resume`, `jobs`, `processes`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
