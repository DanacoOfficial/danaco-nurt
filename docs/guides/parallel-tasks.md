---
name: parallel-tasks
description: Running several programs or tasks at the same time, collecting their results, limiting their number and their time, and cancelling them.
commands: [run, jobs, stop]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/parallel-tasks.md -->
<!-- Responsibility:   Guide: running several programs or tasks at the same time, collecting their results, limiting their number and their time, and cancelling them. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# parallel-tasks

Nurt has no `async` and `await`: a task is a program started in the background, and the stages of one pipeline run in order. Concurrency is expressed with three forms that behave the same on every system: a run over input records with `batch` and `parallel`, background jobs that `jobs` collects, and the loop `each ... parallel:`. Each form has a limit of concurrency, a limit of time and a way to cancel.

## Equivalents

The table gives, for each task of a Node.js, bash or PowerShell program that runs work at the same time, the form of Nurt, with the limit of concurrency, the limit of time and the way to cancel that the form has.

| Task | Node.js | bash | PowerShell | Nurt |
|---|---|---|---|---|
| Run a program for every item, at most 4 at once | `Promise.all` with a pool | `xargs -P4 -n8` | `ForEach-Object -Parallel -ThrottleLimit 4` | `find ... \|> run [...] batch: 8 parallel: 4` |
| Start tasks and wait for all of them | `await Promise.all(tasks)` | `cmd1 & cmd2 & wait` | `Start-Job; Wait-Job` | `run ... background: true` for each task, then `jobs [...] until: all_finished wait: <time>` |
| First task that ends | `Promise.race(tasks)` | `wait -n` | `Wait-Job -Any` | `jobs [...] until: any_finished wait: <time>` |
| Stop at the first failure | `Promise.all` rejects | `set -e` with `wait` | `-ErrorAction Stop` | `jobs [...] until: any_failed wait: <time>`, then `stop` |
| Time limit of the whole group | `AbortSignal.timeout` | `timeout 60 ...` | `Wait-Job -Timeout` | `wait:` of `jobs`, `timeout:` of each `run` |
| Cancel the tasks that still run | `AbortController.abort()` | `kill %1 %2` | `Stop-Job` | `jobs [...] state: running \|> stop` |

## Many programs over input records

`run` after a source of records starts one process per record, or one per `batch` of records, and runs `parallel` batches at the same time. The results keep the order of the batches. After a failure the remaining batches still run, unless `bail: true` stops starting new ones. A time limit applies to every process (`timeout`).

```nurt
find "/srv/app/images" glob: "**/*.png" |> run ["optipng", "-quiet"] batch: 8 parallel: 4 timeout: 5m bail: true
```

## Background jobs and their results

A program started with `background: true` is a job with an identifier. `jobs` with a list of identifiers returns one record per job in one step, waits for them together up to `wait` (at most `run.max_wait`) and ends the wait by the condition `until`.

```nurt
run ["make", "build-api"] cwd: "/srv/app" background: true
```

```nurt
run ["make", "build-web"] cwd: "/srv/app" background: true
```

```nurt
jobs ["j1", "j2"] until: all_finished wait: 10m
```

The records hold the `state`, the `exit_code` and the `diagnostics` of every job, so the next stage reads the verdict of the group:

```nurt
jobs ["j1", "j2"] until: all_finished wait: 10m |> select id state
```

## First result, first failure and cancellation

`until: any_finished` ends the wait when one job ends, and `until: any_failed` when one job ends without success. The wait does not stop the other jobs, so the cancellation is an explicit second statement, and its effect is recorded in the report like every other `stop`:

```nurt
jobs ["j1", "j2", "j3"] until: any_failed wait: 10m
```

```nurt
jobs ["j1", "j2", "j3"] state: running |> stop grace: 3s
```

A wait that reaches its limit is not an error: the header has `timed_out_wait: true` and the records list the jobs that still run. `stop` sends the signal `terminate` first and ends the process tree after `grace`.

## Loops

`each <records> as name parallel: <n> atomic: true { ... }` runs the iterations of a loop at most `n` at a time when their targets are disjoint, and in order otherwise; the report states which.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
