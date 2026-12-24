---
command: session.summary
group: session
summary: Summarize the changes of a session as markdown for a person: files by directory, lines added and removed, changed symbols, and the reasons the session states.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/session.summary.md -->
<!-- Responsibility:   Documents session.summary. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session.summary

## Synopsis

```text
session.summary [name: value]...
```

## Description

`session.summary` composes, by fixed rules, a short markdown text
about what a session changed. The text is ready to be pasted into a report. It
is built from the data of `session.changes` and from nothing else: a part for
which the trash has no data is left out, and no reason is ever guessed.

The text has these parts:

| Part | Content |
|---|---|
| overview | the number of files, how many were created, modified, deleted and moved, the lines added and removed, and the number of operations |
| directories | one heading for each directory, in path order, with the files below it; the heading is relative to `base` when the call gives it (`.` is `base` itself) and absolute otherwise, and the structured form always names the absolute directory |
| file line | the file name, what happened to it, the lines added and removed, the number of operations, and a note when the content is binary, the file is a directory or the file was changed outside the trash after the session |
| symbols | for a file in a language that has a built-in grammar (see `code.languages`), the symbols that were added, removed or changed between the content before the first operation and the content now; a symbol is the same when its definition is the same text |
| task | the name of the newest mark (`session.mark`) set before the first operation that touched the file |
| label, description | the `label` and the `description` of the operations that touched the file (`run`) |
| commits | the messages of the commits that the session recorded (`git.commit`), first line only, with the number of the operation |

The `why` of a change is only what these data say: the name of a task, the label
or description a program gave, and the message of a commit. A file that none of
them concerns has no such line. Commit messages are listed apart because a
commit does not name the files it contains in the trash.

`format: json` gives the same data as structure: one `group` record for each
directory whose `key` is the directory, whose `count` is the number of files and
whose `items` are the files with `path`, `action`, `from`, `operations`,
`added`, `removed`, `binary`, `changed_outside_nurt`, `symbols` (the lists
`added`, `removed` and `changed`, each entry with `name` and `kind`), `task` and
`reasons` (each with `op`, `kind` and `text`); a field without data is absent.
The commits are in the `items` of the header record, whose `key` is `commits`.

`since`, `path`, `glob` and `agent` select the operations and the files as for
`session.changes`: `since` takes an operation number, the name of a mark or a time (`ago(10m)`), a
file that expired operations changed is missing, which the text states, and a
call without a session and without `agent` fails with `E_MISSING_PARAM`. A file
of more than 4 MiB, binary content and content that the trash did not keep
have no line counts and no symbols. The result depends only on the trash and
the files, so two calls without a change in between give the same text.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `since` | `int \| instant \| text` | the first operation of the session | Only operations after this operation number, after this mark of the session or committed after this time (`ago(10m)` or an absolute time). |
| `path` | `path` | none | Only this file, or the files below this directory. |
| `glob` | `glob` | none | Only files whose path matches the pattern; a pattern without a separator matches file names at any depth. |
| `agent` | `text` | the current session | Summarize the changes recorded by this session; a session identifies an agent. |
| `format` | `enum(markdown\|json)` | `markdown` | Form of the result: one markdown text, or one group record per directory with the same data. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `text`, `group` |

## Effect

| Property | Value |
|---|---|
| Category | `log` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Summarize the current session:

```nurt example
session.summary
```

Summarize the task that started at a mark:

```nurt example
session.summary since: "refactor-config"
```

Summarize one directory and get the data as structure:

```nurt example
session.summary path: "/home/user/app/src" format: json
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | the call has no session and no `agent` | set the request option `session` or give `agent` |
| `E_INVALID_VALUE` | a pattern is not valid, or `since` or `format` has an invalid value | give a valid pattern and valid values of `since` and `format` |
| `E_NOT_FOUND` | the session has no mark of that name | list the marks with `session.mark` |
| `E_IO` | a file or the content kept by the trash cannot be read | check the file and `log.status` |

## Related

`session.changes`, `session.mark`, `history`, `undo`, `code.symbols`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
