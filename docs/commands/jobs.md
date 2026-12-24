---
command: jobs
group: core
summary: Read the state, output or result of background jobs.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/jobs.md -->
<!-- Responsibility:   Reference of the `jobs` command: read the state, output or result of background jobs. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# jobs

## Synopsis

```text
jobs [<id>] [name: value]...
```

## Description

Every program started by `run`, `retry`, `test.*` and `analyze.*` is a job
from its start and has an identifier `j1`, `j2`, … that is never reused in
the state directory. A program that is still running after the `wait` of its
command continues in the background; `jobs` reads its state, its output and
its final result.

Without `id` the command lists the jobs of the session that makes the call:
running and suspended jobs first, then finished jobs, each group in the order
of the identifiers. `state` selects jobs in one state.

The job table is shared by all sessions of the account, and the command line
of a job can hold sensitive text, so the jobs of other sessions are not
shown by default. `all_sessions: true` lists the jobs of every session. The
field `session` of each record shows the session that started the job; a job
started without a session is shown only with `all_sessions: true`. A call with
`id` for a job of another session fails with `E_UNKNOWN_JOB` and does not
reveal the job; add `all_sessions: true` to read it. A request that carries no
session identifier has nothing to select by and lists every job, as `history`
does.

The field `label` is present in the record of a job started with a label and
left out for a job started without one.

With `id` the command returns one job record, filled according to `view`:

* `status`: the verdict and the output, within a budget of characters. For a
  finished job the record holds `state`, `exit_code`, the errors and warnings
  of a recognised tool in `diagnostics`, `digest` after a success, and the
  end of the output as the run showed it: `head`, `tail`, `show` and
  `max_bytes` of the run apply, and `head` and `tail` of this call replace
  them. For a running job the record holds its state and the last 5 lines of
  each output stream. The text of a finished job is its first line (`OK jobs ·
  job j6 · exit_code 0 · 4s`) and the output below it, with the file that holds
  all of it when lines are left out, and no table of the fields of the record,
  which the verbosity `detailed` gives. The table of a list of jobs has the
  columns `id`, `state`, `exit_code`, `elapsed` and `label`;
* `output`: the complete lines written after the cursor `since`, or the whole
  output without `since`; `output_cursor` of the result is the cursor for the
  next read. `stream`, `head`, `tail`, `filter`, `context` and `dedupe`
  select the lines; the cursor of a stream left out by `stream` stays where it
  was, so a later read of that stream misses no line;
* `result`: the final record of a finished job (`exit_code`, `signal`,
  `elapsed`, `changes`, `op`, output files) with the kept output selected by
  the same parameters. For a job of `test.*` or `analyze.*` the stream header
  holds the final record of the tool, a `test_run` or an `analysis`.

The verdict of the result is the verdict of reading the job, `OK`, also for a
job that ended with an exit code other than 0, by a signal, a time limit or a
stall: the first line states the outcome of the job, its state and its exit
code (`OK jobs · job j6 · failed · exit_code 1 · 4s`), and the output and the
errors of a recognised tool are written below it. The report has the status
`ok` and the process `nurt` ends with 0. The program run in the foreground
keeps the verdict `ERROR` for such an end. A program that must fail when the
job fails adds a check: `jobs "j6" wait: 5m |> assert exit_code: 0` ends with
`E_ASSERT` for any other exit code, and also when the job is still running
after 5 minutes (its `exit_code` is then `null`).

`wait` blocks the call until the job ends or the duration elapses, whichever
is first; the job record is then returned as it is. Without `wait` the call
returns the state of the job at once, also inside a script, `steps`, `each` and
`repeat`: only `wait` waits for the job.

The record of a job that ended carries the same `diagnostics` and `digest` as
the `exec` record of a run that was waited for, so the number of errors of a
background build is read from the job without reading its output.

A `run` that outlives its `wait` returns the record of the job with the
beginning and the end of the output so far, within the budget of the run, and
the files of the full output; `jobs "jN"` reads the rest.

A job whose supervising process ended without finishing it has the state
`lost`: its program may still run, but nothing records its output or
changes. The state is determined at every read: each supervised job holds a
lock that the operating system releases when the supervising process ends,
however it ends.

Finished jobs whose end is older than `output.spool_ttl` are removed with
their output when jobs are listed and when the supervisor starts. Running
jobs are never removed.

`remove` on `job` records deletes finished jobs: the entry of each job in
the job table and its kept output in the state directory. Job entries and
their output are internal state of the console, not user files, so the
removal adds no trash entry, cannot be undone and is not marked
irreversible. Jobs in the states `exited`, `failed`, `stopped`, `timed_out`,
`stalled`, `limit` and `lost` can be removed; for a `lost` job only the
entry and the output are deleted, and a program that still runs is not
signalled. A job in the state `running` or `suspended` is refused with
`E_JOB_STATE`; `stop` ends it first. The input is checked as a whole before
the first job is deleted. Each removed job yields one `effect` record with
`kind` and `action` `remove`, `target` `job:<id>` and the last `job` record.
A removed identifier is not reused, and a later reference to it fails with
`E_UNKNOWN_JOB`.

`stop`, `suspend` and `resume` on `job` records report each job they acted on
as one target with a change of the action `state`, `path` `job:<id>`, and
`before` and `after` holding the job state, for example `running` and
`stopped`. The report of `jobs "j7" |> stop` therefore says `targets 1` and
does not say `nothing_matched`.

Waiting for several jobs. Without `id`, `wait` waits for the jobs of the
session that were running when the call started; `state` narrows them.
`until` says what ends the wait:

* `any_finished`: one of the jobs ends. This is the default when `wait` is
  given;
* `all_finished`: every one of the jobs ends;
* `any_failed`: one of the jobs ends in a state other than `exited`, or every
  one of them ends. A job that ends with `exit_code` 0 is `exited`; every other
  end (`failed`, `stopped`, `timed_out`, `stalled`, `limit`, `lost`) is a
  failure;
* `output`: a line of the output of one of the jobs matches the regular
  expression `match`, which `until: output` requires. The lines written before
  the call count. The record of each job with a match holds the first 3
  matching lines in `stdout`.

`until` without `wait` waits up to `run.max_wait`; `wait: 0s` checks once and
does not wait. A `wait` above `run.max_wait` (default `10m`) is shortened to
it. The result is the jobs that ended, one `job` record each with `state`,
`exit_code` and `diagnostics`, and a header with `until`, `waited`, `finished`
and `running`. When the limit ends the wait before the condition holds, the
result is not an error: the header has `timed_out_wait: true` and a `note`,
and the records also list the jobs that still run. A call with nothing to wait
for returns at once with a note. `until` and `match` are refused with `id`
(`E_INVALID_VALUE`); `match` without `until: output` is refused with
`E_INVALID_VALUE` and `until: output` without `match` with
`E_MISSING_PARAM`.

### Several jobs named by identifier

`id` also takes a list of identifiers. The call then returns one `job` record
for each named job, in the order of a list without `id` (running and suspended
jobs first, then the finished ones, each group by identifier), and the other parameters of the
list apply to these jobs only: `state` narrows them, `wait` and `until` wait
for them together. This is the collection of the results of tasks started in
the background in one step, the equivalent of `Promise.all`, of `wait` with
several process identifiers in bash and of `Wait-Job` with several jobs in
PowerShell. Every identifier must name a job of the session; an unknown one
fails the whole call with `E_UNKNOWN_JOB` before anything is waited for. A list
is refused with `view: output` and `view: result` (`E_INVALID_VALUE`), which
read one job.

With a list, `wait` without `until` ends when one of the jobs ends, as it does
without `id`. `until: all_finished` waits for every job, `until: any_failed`
ends the wait at the first failure so that a caller can stop the remaining
jobs, and `until: any_finished` returns the first job that ends, the
equivalent of `Promise.race`. When the time limit ends the wait first, the
result is not an error: the header has `timed_out_wait: true` and the records
list the jobs that still run, which the next statement of the program can stop
with `stop`.

The records of jobs that another session started, listed with
`all_sessions: true`, do not name their output files: a result names only the
files of the jobs of the session that reads it.

### Progress of verification jobs

A job started by `test.run`, `test.failed` or `project.check` reports its
progress while it runs, so the state of a long check is read without the raw
output. The job record has two fields for it:

* `progress`: the last report, with `line` (the counts without times, for
  example `41/118 tests`), `done`, `total`, `passed`, `failed`, `percent`,
  `estimate` (the expected total duration, from the history of earlier runs)
  and, for a step of `project.check`, `begun` (the start of the whole check);
* `progress_line`: the line for a reader, which `jobs` builds at every read from
  `progress` and the clock, so the time is the time of the read:

```text
running · 41/118 tests · elapsed 12s · est. 30s
```

The line has the state of the job first and then the counts, the elapsed time
and the estimate. A part that is not known is left out: the first run of a
project has no estimate, and a framework that writes its report only when it
ends (`bun`, `vitest`, `jest`, `pytest`) has no counts. The elapsed time of a
step of `project.check` counts from the start of the check. The counts are
those of the last progress event, which the job emits at most once every
2 seconds and when the share done moved by 5 percent or more; `jobs "<id>"`
therefore never shows counts that are older than a few seconds. A job that
ended, a job of `run` and a job without a reader of its output have no
`progress_line`.

The same line is the message of the progress notifications of the MCP server
for these commands (see `test.run`, `analyze.check` and `project.check`).

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `text \| list<text>` | none | Job identifier, such as j7, or a list of identifiers that selects those jobs; with a list the call returns one record per job and waits for them together. |
| `state` | `enum(any\|running\|suspended\|exited\|failed\|stopped\|timed_out\|stalled\|limit\|lost)` | `any` | State of the jobs to list. |
| `head` | `int` | none | Number of first output lines returned. |
| `tail` | `int` | none | Number of last output lines returned. |
| `stream` | `enum(both\|stdout\|stderr)` | `both` | Output stream to read. |
| `since` | `text` | none | Cursor of an earlier read; only newer output is returned. |
| `wait` | `duration` | `0s` | Time to wait for the job to finish; without id, for the jobs of until, up to run.max_wait. |
| `until` | `enum(any_finished\|all_finished\|any_failed\|output)` | any_finished when wait is given; without id or with a list of identifiers only | Condition that ends the wait for the running jobs: one ended, all ended, one ended without success (or all ended), or an output line that matches. |
| `match` | `regex` | none | Pattern of the output line to wait for with until: output. |
| `view` | `enum(status\|output\|result)` | `status` | State, output, or final result of the job. |
| `filter` | `regex` | none | Return only output lines that match. |
| `context` | `int` | `0` | Lines of context around lines matching filter. |
| `dedupe` | `bool \| enum(off\|identical\|numbers)` | `off` | Collapse consecutive identical output lines; numbers also collapses lines that differ only in numbers. |
| `all_sessions` | `bool` | `false` | Show the jobs of every session; by default only the jobs of the current session are shown. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `job` |

Source only. Produces `job` records.

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

List the running jobs.

```nurt example
jobs state: running
```

```text expected
j7  running  cargo build
```

List the jobs of every session, with their labels.

```nurt example
jobs all_sessions: true |> select label
```

Read the output of job `j7` written after an earlier read.

```nurt example
jobs "j7" view: output since: "120.4"
```

Wait up to one minute for job `j7` and return its final record.

```nurt example
jobs "j7" view: result wait: 60s
```

Wait for the first of the running jobs to end; the result is one record per
job that ended.

```nurt example
jobs wait: 10m
```

Wait until every running job has ended.

```nurt example
jobs until: all_finished wait: 30m
```

Collect the results of three background jobs in one step.

```nurt example
jobs ["j1", "j2", "j3"] until: all_finished wait: 5m
```

End the wait at the first failure among two jobs.

```nurt example
jobs ["j1", "j2"] until: any_failed wait: 5m
```

Wait until a background server prints that it is ready.

```nurt example
jobs until: output match: /listening on port \d+/ wait: 2m
```

Remove all jobs that exited with code 0, together with their output.

```nurt example
jobs state: exited |> remove
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_UNKNOWN_JOB` | No job has the identifier. | Use one of the identifiers in `candidates`. |
| `E_UNKNOWN_JOB` | The job belongs to another session. | Add `all_sessions: true`. |
| `E_INVALID_VALUE` | `match` without `until: output`, or `until` with `id`. | Add `until: output`, or remove the parameter. |
| `E_MISSING_PARAM` | `until: output` without `match`. | Add `match` with the pattern of the line. |
| `E_JOB_STATE` | `view: result` on a job that still runs. | Add `wait:` or read `view: status`. |
| `E_JOB_STATE` | `remove` on a job that is running or suspended. | End the job with `stop`, then remove it. |
| `E_CONFIG` | The engine has no state directory. | Configure the state directory of the engine. |

## Related

`run`, `retry`, `stop`, `suspend`, `resume`, `remove`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
