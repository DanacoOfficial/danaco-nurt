---
command: renice
group: system
summary: Change the scheduling priority of running jobs or processes.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/renice.md -->
<!-- Responsibility:   Reference of the `renice` command: change the scheduling priority of running jobs or processes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# renice

## Synopsis

```text
job|process |> renice [<priority>] [name: value]...
```

## Description

Changes the scheduling priority of programs that already run: `renice` and
`ionice -p` of a shell, `setpriority` of Unix systems and
`SetPriorityClass` of Windows. `run` sets the same priority when it starts a
program, with the parameters `priority` and `io_priority`.

`priority` is `low`, `normal`, `high` or a niceness from -20 to 19, as `nice -n`
gives it; a lower number is a higher priority. On Unix systems `low` is 10, `normal`
is 0 and `high` is -5. A niceness lower than the current one needs the privilege
of the administrator and fails with `E_PERMISSION` without it. On Windows the
value selects the nearest priority class: 15 to 19 is idle, 1 to 14 below
normal, 0 normal, -1 to -14 above normal and -15 to -20 high.

`io_priority` is the priority of the disk input and output: `idle` runs
only when no other program uses the disk (`ionice -c 3`), `low`, `normal` and
`high` are the levels 7, 4 and 0 of the best-effort class (`ionice -c 2 -n`).
It exists on Linux only and fails with `E_OS_ONLY` elsewhere.

A job is changed in its whole process tree, by its supervisor; a process record
is changed alone, after its start time was compared with the start time of the
record. The command needs `priority` or `io_priority`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `priority` | `enum(low\|normal\|high) \| int` | none | Scheduling priority: low, normal, high, or a niceness from -20 to 19; a lower niceness than the current one needs the privilege. |
| `io_priority` | `enum(idle\|low\|normal\|high)` | none | Priority of the disk input and output (ionice); Linux only. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `job`, `process` | `effect` |

Input `job` or `process` records. Produces one `effect` record per input
record.

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |

## Examples

Lower the priority of job `j7`, as `renice -n 10` does.

```nurt example
jobs "j7" |> renice 10
```

Give a process the lowest priority of the disk, as `ionice -c 3 -p` does.

```nurt example
processes pid: 4132 |> renice io_priority: idle
```

Lower the priority of every running job.

```nurt example
jobs state: running |> renice low
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | Neither `priority` nor `io_priority` is given. | Write `renice 10`. |
| `E_INVALID_VALUE` | The niceness is outside -20 to 19, or a name is unknown. | Use low, normal, high or a niceness from -20 to 19. |
| `E_PERMISSION` | The account may not give the priority. | Run the command with the privilege of the administrator. |
| `E_OS_ONLY` | `io_priority` on a system other than Linux. | Leave out `io_priority`. |
| `E_JOB_STATE` | The job has ended or lost its supervisor. | Read the job with `jobs "j7"`. |
| `E_NOT_FOUND` | The process ended, or its identifier belongs to another process now. | List the processes again. |

## Related

`run`, `session`, `signal`, `jobs`, `processes`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
