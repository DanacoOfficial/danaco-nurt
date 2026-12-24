---
command: session.changes
group: session
summary: List the files changed in a session with the number of operations, the lines added and removed, and one difference per file.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/session.changes.md -->
<!-- Responsibility:   Documents session.changes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session.changes

## Synopsis

```text
session.changes [name: value]...
```

## Description

`session.changes` answers the question "what did this session change" in one
call. It reads the trash entries of the session and lists every file the
session changed, once, ordered by path: the net change from the state the file
had before the first operation of the session to the state it has now. A file
that was changed and changed back is not listed. Nothing is changed, no
operation number is consumed and no model has to keep track of the operations.

Each file is one `change` record with these fields:

| Field | Meaning |
|---|---|
| `path`, `action` | the file and its net change: `create`, `modify`, `delete` or `rename` |
| `from`, `to` | the source and the destination of a moved file |
| `operations` | the number of operations of the session that touched the file |
| `added`, `removed` | lines added and removed between the first and the current content; absent for binary content, for a file larger than 4 MiB and when the trash did not keep the previous content |
| `size_before`, `size_after`, `hash_before`, `hash_after` | size and content hash before the first operation and now |
| `flags` | notes about the change, listed below |
| `diff` | with `diff: true`, one unified difference per file |

The `diff` of a file is one difference between its content before the first
operation of the range and its current content; it is not a sequence of the
differences of the operations. A created file has a difference against an
empty content and a deleted file against its last content.

The flags are `changed_outside_nurt` (the current content differs from the
content the last operation of the session left, so a program or a person
changed the file after the session: the counts and the difference describe the
current content), `binary`, `too_large_to_compare`, `previous_content_not_kept`
(the trash could not keep the previous content, so no counts are given) and
`directory`.

The first record of the stream describes the whole result: `summary` counts the
operations, the files, the directories, both by action, the files changed
outside the trash and the operations of the range that expired, and `after` names the
session, the first and the last operation and the expired operations. Files
that expired operations changed are missing from the list, which this record
makes visible; while a session is active (`nurt-log.session_idle`), its newest
operations (`nurt-log.session_max_ops`, 500 by default) do not expire by the
step and age limits.

Operations are ordered by number, never by time, so the result does not depend
on the clock of the system.

The text is compact. The first line counts the result (`OK session.changes ·
3 files · 3 created · +9 −0 · ops 22101–22104`: the files and how many were
created, modified, deleted and renamed, the lines added and removed, the files
changed outside the trash and the operations that expired when there are any,
and the first and the last operation). A table follows with the columns `path`,
`action`, `size`, `added`, `removed` and `operations`, and `flags` and `from`
when a file has them; the size is the size after the change, or before it for a
deleted file. The hash of the content is not shown, the detailed text
(`verbosity: detailed`) adds its first eight digits, and the records, and so the
JSON, keep the complete hash and the first record that describes the result.

`since` limits the range to the operations after an operation number, after
a mark set by `session.mark`, or committed after a time (`ago(10m)` or an
absolute time); an unknown mark fails with `E_NOT_FOUND`. `path`
keeps the files at or below a path. `glob` keeps the files whose path matches
the pattern; a pattern without a separator, such as `*.rs`, matches file names
at any depth. `agent` selects the session of another agent; without it the
session of the call is used, as in `history`. A call without a session and
without `agent` fails with `E_MISSING_PARAM`.

Targets that are not files (registry values, repository references) are not
listed. The command reads the files that the session changed; a file that
cannot be read fails the call with `E_IO`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `since` | `int \| instant \| text` | the first operation of the session | Only operations after this operation number, after this mark of the session or committed after this time (`ago(10m)` or an absolute time). |
| `path` | `path` | none | Only this file, or the files below this directory. |
| `glob` | `glob` | none | Only files whose path matches the pattern; a pattern without a separator matches file names at any depth. |
| `diff` | `bool` | `false` | Add one difference per file, from its content before the first operation to its current content. |
| `agent` | `text` | the current session | List the changes recorded by this session; a session identifies an agent. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `change` |

## Effect

| Property | Value |
|---|---|
| Category | `log` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

List what the current session changed:

```nurt example
session.changes
```

List the changes with one difference per file:

```nurt example
session.changes diff: true
```

List the changes made since the mark `build` was set:

```nurt example
session.changes since: "build"
```

List the Rust files the session changed below one directory:

```nurt example
session.changes path: "/home/user/app/src" glob: "*.rs"
```

List what another agent changed:

```nurt example
session.changes agent: "agent-a"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | the call has no session and no `agent` | set the request option `session` or give `agent` |
| `E_INVALID_VALUE` | a pattern is not valid, or `since` is empty | give a valid pattern or a non-empty `since` |
| `E_NOT_FOUND` | the session has no mark of that name | list the marks with `session.mark` |
| `E_IO` | a file or the content kept by the trash cannot be read | check the file and `log.status` |

## Related

`session.mark`, `session.summary`, `history`, `undo`, `log.status`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
