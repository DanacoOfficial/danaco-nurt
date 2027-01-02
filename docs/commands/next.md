---
command: next
group: core
summary: Read the next part of a shortened result.
since: 0.1.1
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/next.md -->
<!-- Responsibility:   Reference of the `next` command: read the next part of a shortened result. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# next

## Synopsis

```text
next [<id>] [<count>] [name: value]...
```

## Description

`next` returns the next part of a result that an earlier response shortened.
The first response of a command stays short; one more call returns the next
part, then the next, until the end.

The text of a response has one budget: `output.budget_chars` characters
(4000 by default). The call parameter `budget_chars` overrides it for one
call, and `0` means no limit. A text of up to the budget is given whole, with
no earlier cut: the output of a `run`, the rows of a table, the text of a
`read`, a `search`, a diff, the report of a change and an error all show every
line while the response fits in the budget. A longer text is cut only at the
end of a line: the last line that fits in the budget, else the first line when
it ends within twice the budget. Only a line longer than that (a minified
file) is cut between two characters. A list of records is cut only between
records, and its first line says `shown 50 of 120`. The text ends with one
summary line
that names the one file with the full text and the one call that reads the
next part:

```text
[shown 120 of 301 lines, 4000 of 10001 chars · full: /home/user/.local/state/nurt/results/continuations/c1.txt · next]
```

The file holds the whole text of the response, written once, and is removed
with the continuation (`continuation.max_age`, 1 h by default); a console
without a state directory writes no file and the line names none.
`next` gives the following budget (4000 characters) of the same text, with no
repeated and no missing character; `next all` gives the whole rest. A count
given to the call (`next 200`) is the length of the part. After the last part
`next` answers that nothing is left. The limit applies to the formats `text`,
`markdown` and `compact`; the format `json` gives the report whole. With
`output.budget_chars = 0` the text is never cut. The earlier key
`output.first_chars` stays as an alias of `output.budget_chars`; when it is
set, it takes the place of the budget.

The text is given whole, whatever the budget says, when the call gave the call
parameter `max_chars` (`0` means no limit) or `save_to`. A `read` with the call
parameter `limit` gives at most that many lines below the header line and keeps
the rest for `next`; when the call gives `budget_chars` as well, the budget
decides the length of the text and the lines are not counted. The whole output of a `run` stays in the spool file whose
path the result names.

A response that leaves lines, records, bytes or the end of long lines out
carries the field `continuation` and its text ends with the hint
"more: next". When the text of such a response is cut as well, `next` first
gives the rest of the text and then the next lines or records; the last part
of the text then ends with `[end of this text; more: next]`.

| Field of `continuation` | Meaning |
|---|---|
| `id` | short identifier, `c1`, `c2`, … within the session of the console |
| `unit` | `chars`, `lines`, `records` or `bytes` |
| `shown` | units in the responses given so far |
| `remaining` | units not yet given; `-1` when not known in advance |
| `cut_lines` | lines of the shown part that were shortened |

The hint is "more: next" when the continuation is the latest one and
"more: next c3" otherwise. The call forms are:

| Call | Short form | Result |
|---|---|---|
| `next` | `next` | next part of the latest continuation |
| `next id: c3` | `next c3` | next part of the continuation `c3` |
| `next count: 200` | `next 200` | a part of 200 units of the field `unit`: characters of a cut text (200 characters are about two lines), records of a list, lines of an output; the default is the size of the first response |
| `next c3 count: 200` | `next c3 200` | both |
| `next id: c3 all: true` | `next c3 all` | everything that is left of `c3` |
| `next id: c3 full_lines: true` | `next c3 full` | the cut lines of `c3`, whole |
| `next all: true` | `next all` | everything that is left |
| `next full_lines: true` | `next full` | the lines of the last shown part that were cut, whole |

The identifier, the count and the words `all` and `full` are positional; a
bare word `all` or `full` stands for the parameter of the same meaning. The
long forms stay valid and give the same result.

Size of a part without a count. A part of records or of text is the size of the
first response: the page of the call (`limit`, 50 by default) or
`output.budget_chars` characters (4000 by default). The call parameter
`budget_chars` of the call of `next` sets the size of its part of text; `0`
gives the rest whole. A part of lines, which is what a `run` of more than 1 MiB leaves out of its record, is the `limit` that
the call gave, or else `output.budget_chars` divided by 100 lines (40 with the
default; the default of the key when the key is `0`), and never fewer lines
than the first response showed. `next` is needed only when the report carries `continuation`
with `remaining` other than `0`; a response without `continuation` is complete,
and a call with `max_chars` or `save_to` gets its text whole.

A result that has no `limit` in the call is given whole when it has up to a
page and half of it (75 records or changes with the default page): the cut
would add the continuation and one more call for the few records that are left.
A call with `limit` gets exactly that many.

The part has the same record type as the first response of a reading command
and the record type `line` for the output of `run`, so a pipeline continues it:
`next |> filter severity == "error"`. A call followed by further stages reads
records: it passes over the rest of a text and fails with `E_INVALID_VALUE`
when only text is left. `next` never computes the result again.
It reads the rest from the source that the first response kept:

| Command | Source of the continuation |
|---|---|
| `run` | the output file of the run (lines): the lines between the head and the tail of the response; a selection of lines is continued from the first line of the file |
| `search`, `find`, `list`, `read`, `lines`, `diff`, `git.log`, `git.diff`, `git.blame`, `history`, `processes`, `ports`, `services`, `package.list`, `package.search`, `query`, `sql` and other reading commands | the computed result kept in the state directory, in the order of the response |
| `logs` | the cursor of the query at the time of the first response, so that the parts neither overlap nor skip events that arrive later |
| a pipeline | the result of its last stage |

Details of the parts. `next` after the last lines of a result that cut lines
reads the cut lines whole, as `next full` does; `next full` on a result
without cut lines gives an empty part, and on the continuation of a query with
a cursor (`logs`) it fails with `E_INVALID_VALUE`. A result that shows a
selection of lines (`show: errors`) is continued from the first line of the
file, so its parts repeat the lines already shown. A `run` whose `stdout` and
`stderr` are both shortened continues one stream after the other. When
one program has several stages that cut their output (for example two `run`),
the first of them in program order is continued; the others are reachable
through their own output files. `next` runs a query with a cursor (`logs`)
again under the options of the first call (`session`, `base`, `timeout`). A
continuation belongs to the session that made it: another session gets
`E_CONTINUATION_EXPIRED`. A result larger than `continuation.max_size` is not
kept; the response has no `continuation`, and a notice explains why.

`next` is a reading command: it changes nothing, writes no trash entry and
costs no effect in `E_ONE_EFFECT`. The answer carries its own `continuation`
with the same `id` while something remains; the last part has `remaining: 0`
and no hint. The lifetime and the space of the kept results are set by
`continuation.max_age` (1 hour), `continuation.max_count` (50) and
`continuation.max_size` (256 MiB); the oldest continuation is removed first,
and the results are removed at the end of the session of the console.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `int \| field \| text` | the latest continuation | Continuation to read, `c3`; also a length (`next 2000`, characters of a text) or the words `all` and `full`. |
| `count` | `int \| field \| text` | the size of the first response | Length of the part in the unit of the continuation: characters of a text, records of a list, lines of an output. |
| `all` | `bool` | `false` | Read everything that is left. |
| `full_lines` | `bool` | `false` | Read the lines of the last shown part that were cut, whole. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `any` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Read the next part of the latest shortened result; without a kept result the
call fails with `E_CONTINUATION_EXPIRED`:

```nurt example
next
```

```text expected
E_CONTINUATION_EXPIRED
```

Read 200 units of the continuation `c3`:

```nurt example
next c3 200
```

Read everything that is left of the latest continuation and count it:

```nurt example
next all |> count
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_CONTINUATION_EXPIRED` | the continuation is older than `continuation.max_age`, was removed by `continuation.max_count` or `continuation.max_size`, or none is kept; `next_steps` holds the call that produced it | run the call from `next_steps` again |
| `E_INVALID_VALUE` | `count` is below 1, or the identifier is not of the form `cN` | give a count of at least 1 and an identifier such as `c3` |

## Related

`run`, `search`, `find`, `list`, `logs`, `help skill: "large-results"`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
