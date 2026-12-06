---
command: session.mark
group: journal
summary: Name the current point of the journal of the session, so that the operations after it form a task, or list or remove the marks.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/session.mark.md -->
<!-- Responsibility:   Documents session.mark. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.5, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session.mark

## Synopsis

```text
session.mark [<name>] [name: value]...
```

## Description

`session.mark` gives a name to the current point of the journal of the
session. The operations with a number greater than the newest operation at that
moment form the task the mark opens. `session.changes since: "name"`,
`session.summary since: "name"` and `undo since: "name"` then work on the
operations of the session after the mark, so a task can be listed, summarized
and undone as a unit without a number being remembered.

A mark takes no operation number, is not an entry of the journal and does not
count as a step. It is kept in a small file of the state directory of the
account, with one file per session, and survives the end of the process. A mark
file that has not changed for `session.ttl` (24 hours by default) is removed
when another mark is set. Marks belong to the session: another session does not
see them.

A mark set under a name that exists moves to the current point. A name is up to
64 characters, has no control characters and is not a number, because a number
given to `since` is an operation number. A session has at most 64 marks.
`remove: true` removes the mark and fails with `E_NOT_FOUND` when there is none.
Without `name` the command changes nothing and lists the marks of the session.

The result is one `effect` record whose `after` field lists the marks of the
session after the call, each with `name`, `op` (the newest operation at the
time of the mark) and `time`, and the mark that was set in `mark`. The
`effect` record states no number of targets, because a mark is not a selection
of targets, so the text does not say that nothing matched. The `row` records
that follow it hold the mark that the call set (`state` is `set`) or removed
(`state` is `removed`), or the marks of the session when the call gives no
name, each with `name`, `op` and `time`. The first line of the text names the
mark and the operation it follows (`OK session.mark · refactor-config · after
op 22101`). A call without a session fails with `E_INVALID_VALUE`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | none; the call only lists the marks | Name of the mark; a name that is not a number, up to 64 characters. |
| `remove` | `bool` | `false` | Remove the mark instead of setting it. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect`, `row` |

## Effect

| Property | Value |
|---|---|
| Category | `journal` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | A mark is removed with remove; setting a mark again under the same name moves it. |

## Examples

Mark the start of a task:

```nurt example
session.mark "refactor-config"
```

List the marks of the session:

```nurt example
session.mark
```

Remove a mark:

```nurt example
session.mark "refactor-config" remove: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | the call has no session, the name is empty, too long, has control characters or is a number, or the session has 64 marks | set the request option `session` and give a short name that is not a number |
| `E_NOT_FOUND` | `remove` names a mark that the session does not have | list the marks with `session.mark` |
| `E_MISSING_PARAM` | `remove` is set without a name | give the name of the mark |
| `E_IO` | the mark file cannot be read or written | check the state directory with `journal.status` |

## Related

`session.changes`, `session.summary`, `undo`, `history`, `journal.pin`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
