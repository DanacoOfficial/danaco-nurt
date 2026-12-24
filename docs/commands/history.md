---
command: history
group: core
summary: List operations of the log.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/history.md -->
<!-- Responsibility:   Reference of the `history` command: list operations of the log. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# history

## Synopsis

```text
history [<id>] [name: value]...
```

## Description

`history` lists the operations recorded in the trash of the account that
belong to the current session, latest first: the order follows the operation
number (`id`, descending) and never the wall clock, so it stays monotonic even
when the system clock moves back. Reads, previews and failed operations rolled back before they took
effect have no entry and are not listed.

Each operation has a state:

| State | Meaning |
|---|---|
| `available` | the operation can be undone |
| `partial` | only some items can be undone: the others were released to free disk space or were undone individually |
| `undone` | the operation was undone |
| `expired` | the operation can no longer be undone; its metrics remain listed |

Operations still being recorded or rolled back are not listed. An operation
that failed its integrity check is listed as `expired`. An operation outside
the file system that `undo` reversed with its inverse programs (`unmount`,
`stop`, `disable`, `sysctl.set`) is listed as `undone`, and an irreversible
operation that left nothing to restore (`restart`, `disks.format`, `erase`) as
`expired` with `expired_by: irreversible`. These states are given before the
filter `state` and the stages that follow, so `state: undone` and
`filter state == "undone"` list such an operation and `state: available` does
not. `undo` without a number passes both by. The log records these states in
the entry when they arise; an operation recorded by an earlier version gets
them from the file of the inverse operations of the state directory.

The filters combine. `path` selects operations that changed the file,
comparing paths as the volume does (letter case and Unicode normalisation on
case-insensitive volumes); expired operations keep no item list and never
match `path` or `deleted`. Without `limit` at most 20 operations are listed.

The trash is shared by all sessions of the account. Without `agent` and
`all_sessions`, `history` lists only the operations of the session that makes
the call. `all_sessions: true` lists the operations of every session.
`agent` selects the operations of one named session; a session identifies an
agent, so a model can ask what a given agent changed, including after a
compaction or a lost session. `agent` and `all_sessions` exclude each other;
giving both fails with `E_INVALID_VALUE`.

Two cases list without a session filter: a call with `id` describes that
operation whatever its session (an explicit `agent` still applies), and a
request that carries no session identifier lists every session, as `history`
did before the current-session default. The field `session` of each record
shows the session that recorded the operation; operations recorded without a
session are listed only with `all_sessions: true`.

With `details: true` and `id`, an operation that is not in the trash or is
still being recorded fails with `E_LOG_NOOP` instead of an empty result.
With `details: true` every listed record also carries `items`, the targets of
the operation; the list is empty for an `expired` operation, and without
`details` the field is absent.

An `available` or `partial` operation that is not pinned shows `expires`, the
earliest time at which the age limit (`nurt-trash.max_age`) expires it, so that
`undo` stops working; the step limit, the size budget and the need for space
can expire it earlier. The newest operations of a session that has not ended
(`nurt-log.session_max_ops`, 500 by default) do not expire by the step and age
limits before the session ends, which is `nurt-log.session_idle` after its
newest operation: `expires` shows the later of the two times, the age limit
and the end of the session. With the default limits (`24h` and `4h`) that is
the time of the age limit, 24 hours after the operation, and every further
operation of the session can only move it later. An `expired` operation shows
`expired_by`: `ops` (step limit), `time` (age limit), `size` (size budget),
`space` (free space for other programs), `purge` (`trash.purge`) or
`irreversible` (an irreversible operation that left nothing to restore). The
retention limits and the state of the trash are reported by `log.status`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `int` | none | Operation to describe. |
| `limit` | `int` | `20` | Number of operations listed. |
| `state` | `enum(any\|available\|partial\|expired\|undone)` | `any` | State of the operations to list. |
| `before` | `int` | none | List only operations older than this one. |
| `since` | `int` | none | List only operations newer than this one. |
| `path` | `path` | none | List only operations that touched this file. |
| `deleted` | `bool` | `false` | List only operations that removed files. |
| `details` | `bool` | `false` | Include the changes and differences of each operation. |
| `agent` | `text` | none | List only operations recorded by this session; a session identifies an agent. |
| `all_sessions` | `bool` | `false` | List operations of every session; by default only the current session is listed. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `operation` |

Each item of `items` has the fields `path`, `action` (the action on the target,
for example `create`, `modify` or `rename`), `mode` (how the previous content
is kept, for example `clone` or `none`), `before_hash` and `after_hash` (absent
when there was no content), `undone` and `released`.

The text form of the result shows the columns `id`, `time`, `kind`, `state`,
`expires`, `expired_by` (when an operation has them), `files`, `bytes` and
`summary`, and `items` with `details: true`. The other
fields of the operation (`action`, `irreversible`, `bulk`, `session`,
`undo_of`, `redo_of`, `undo_scope`, `ast_hash`, `manifest_sha256`, `chain`
and `pinned`) stay in the JSON form and appear in the text with verbosity
`detailed` or when the request names them in `fields`.

## Effect

| Property | Value |
|---|---|
| Category | `log` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

List the latest operations of the current session:

```nurt example
history
```

List the latest operations of every session:

```nurt example
history all_sessions: true
```

List the operations of one named session:

```nurt example
history agent: "agent-a"
```

List the operations that changed one file:

```nurt example
history path: "/home/user/app/main.go"
```

Describe operation 18; the call fails when the operation is not in the trash:

```nurt example
history 18 details: true
```

List the operations that removed files and can still be undone:

```nurt example
history deleted: true state: available
```

A response that leaves records out carries `more: next` in its first line and the field
`continuation`; the command `next` returns the next part without running the
command again.

```text
OK history · shown 20 of 90 · more: next
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_LOG_NOOP` | with `details: true`, operation `id` is not in the trash or is still being recorded | list operations without `id` |
| `E_INVALID_VALUE` | `limit` or an operation number is below 1 | give a number of at least 1 |
| `E_INVALID_VALUE` | `agent` and `all_sessions` are both given | give only one of them |
| `E_IO` | the trash index cannot be read | check the state directory of the account |

## Related

`undo`, `redo`, `log.status`, `trash.pin`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
