---
command: retry
group: core
summary: Run the command of a job again with the same working directory and environment.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/retry.md -->
<!-- Responsibility:   Reference of the `retry` command: run the command of a job again with the same working directory and environment. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# retry

## Synopsis

```text
job |> retry [name: value]...
```

## Description

Runs the command of every input job again under the rules of `run`: the same
program and arguments, working directory, environment, standard input,
limits, change detection and output selection. The new job records the
repeated job in `retry_of`, and so does the `exec` record of a program that
ended within `wait`, so the result names the job it repeats also after a
success. The new job belongs to the session that calls `retry`, not to the
session of the repeated job: `jobs` of the calling session lists it and
`jobs "<id>" |> retry` works on a job read with `all_sessions: true`. A job of
`test.*` or `analyze.*` is repeated as such, so that its final record is
produced again.

`retry` repeats one job on request. A run repeats itself after a transient
failure with the parameters `retry`, `retry_on`, `retry_codes` and
`retry_delay` of `run`; the repetitions of that automatic retry are described
there.

The environment of a job is kept outside the job record, in a file of the
state directory readable only by the account of the engine. Neither job
records nor events contain environment values.

Only finished jobs can be repeated. A program that the console ends because of
a limit or cancellation fails the call as in `run`; when several jobs are
repeated, the error has `effect_applied` set once any of them started. Without
`wait` the call returns as soon as the start of the program is confirmed, as
`run background: true` does, so a long program does not hold the call. When the
new program runs longer than `wait`, it continues in the background; the result
is then a `job` record and the stages after `retry` are skipped
(`post_stages_deferred`).

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `timeout` | `duration` | the time limit of the original job | Time limit of the program. |
| `wait` | `duration \| enum(forever)` | the confirmation of the start, as with run background: true | Time to wait for the program before it continues as a job; without it the job is started again in the background and the call returns its job record. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `job` | `exec`, `job` |

Input `job` records. Produces an `exec` record for each program that ended
within `wait` and a `job` record for each program that continues in the
background.

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `process` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `user_program` |
| Reversibility conditions | As for run: changes of watched files are reversible when kept; other effects are irreversible. |

## Examples

Repeat job `j7` and wait until it ends.

```nurt example
jobs "j7" |> retry wait: forever
```

```text expected
exit_code: 0
```

Repeat job `j7` in the background and return its job record at once.

```nurt example
jobs "j7" |> retry
```

Repeat job `j7` with a longer time limit and wait until it ends.

```nurt example
jobs "j7" |> retry timeout: 30m wait: forever
```

Repeat every failed job in the background.

```nurt example
jobs state: failed |> retry wait: 0s
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_JOB_STATE` | The job still runs. | Stop it first: `jobs "j7" \|> stop`. |
| `E_UNKNOWN_JOB` | No job has the identifier. | Use one of the identifiers in `candidates`. |
| `E_PROGRAM_NOT_FOUND` | The program cannot be started again. | Check the program and the working directory. |
| `E_SPAWN` | The program cannot be started again. | Check the program and the working directory. |
| `E_IO` | The stored environment and standard input of the job are missing or unreadable. | Start the command again with `run`. |
| `E_TIMEOUT` | The program reached `timeout` or `idle_timeout`; the details give `reason`, `command`, `cwd`, `pid`, `elapsed`, `timed_out`, `stalled` and the sizes of the output. | Raise the limit or repeat with `wait: 0s`. |
| `E_LIMIT` | The program exceeded `max_cpu` or `max_memory`; the details give `reason`, `command`, `cwd`, `pid`, `elapsed`, `timed_out`, `stalled` and the sizes of the output. | Start the command again with a higher limit. |
| `E_CANCELLED` | The call was cancelled while the program ran; the details give `reason`, `command`, `cwd`, `pid`, `elapsed`, `timed_out`, `stalled` and the sizes of the output. | Repeat the call. |

## Related

`run`, `jobs`, `stop`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
