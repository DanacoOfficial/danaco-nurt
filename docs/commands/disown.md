---
command: disown
group: system
summary: Detach jobs from their session, so that every session lists them.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/disown.md -->
<!-- Responsibility:   Reference of the `disown` command: detach jobs from their session, so that every session lists them. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# disown

## Synopsis

```text
job |> disown
```

## Description

Detaches every input job from the session that started it: `disown` of a
shell. A job belongs to the session of the call that started it, and `jobs`
lists the jobs of the own session. A disowned job belongs to no session in
particular: every session lists it, waits for it and controls it, and the
session that started it can end without leaving a job that no one is able to
find.

A job that continues in the background is supervised by a process of its own,
the detached supervisor, which outlives the command line, the console and the
session (`spec/supervisor.md`). That is the equivalent of `nohup`: a run
started with `background: true`, or one that outlived its `wait`, survives the
end of the session without any further step, and `disown` only changes who may
see it. A run supervised by the threads of a server (`nurt serve`, `nurt mcp`)
lives as long as that server.

A running job is changed by its supervisor, a finished job in its record. The
state of the job, its process and its output do not change.

## Parameters

The command has no parameters.

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `job` | `effect` |

Input `job` records. Produces one `effect` record per input record; its `job`
field holds the job record after the change.

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `external` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |

## Examples

Detach job `j7` from the session.

```nurt example
jobs "j7" |> disown
```

Detach every running job of the session.

```nurt example
jobs state: running |> disown
```

Detach job `j3` and read its state.

```nurt example
jobs "j3" |> disown |> select job.state
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_UNKNOWN_JOB` | No job has the identifier. | Use one of the identifiers in `candidates`. |
| `E_TIMEOUT` | The supervisor of the job did not answer. | Read the state with `jobs "j7"`. |

## Related

`jobs`, `run`, `stop`, `signal`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
