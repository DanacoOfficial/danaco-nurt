---
command: join
group: text
summary: Attach to each record the records of another stream that have the same key.
since: 0.1.10
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/join.md -->
<!-- Responsibility:   Reference of the `join` command: attach to each record the records of another stream that have the same key. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# join

## Synopsis

```text
any |> join <right> on: <field> [name: value]...
```

## Description

`join` combines two streams of records by a common key in one pipeline. For
each input record it reads the field `on`, finds the records of the right side
whose field `right_on` has the same value, and returns the input record with
the matching records in the list field `into`. The right side is a pipeline in
parentheses or a named result (`@name`); a pipeline must only read.

The output has one record for each input record, in the order of the input, so
a relation of one to many produces no duplicates; a following stage such as
`filter` or `select` works on the list. With `kind: inner` an input record
without a match is dropped; with `kind: left` it stays with an empty list. A
key of `null` matches nothing. Keys compare by the total order of values.

`join` reads the whole right side into memory, within the record limit of the
request, and then streams the input. The header of the input stream passes
through unchanged. `join` also runs after a stage that changes files, on the
records of its effect.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `right` | `pipeline \| stream<any>` | required | Right side: a pipeline without effect or a named result. |
| `on` | `field` | required | Field of the input records that forms the key. |
| `right_on` | `field` | the value of on | Field of the records of the right side that forms the key. |
| `into` | `text` | `"right"` | Name of the list field that holds the matching records of the right side. |
| `kind` | `enum(inner\|left)` | `inner` | `inner` drops records without a match; `left` keeps them with an empty list. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `any` | `any` |

## Effect

| Property | Value |
|---|---|
| Category | `transform` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Attach the matches of a search to each file that has them:

```nurt example
find "/srv/app/src" glob: "**/*.rs" |> join (search "TODO" "/srv/app/src" mode: literal) on: path into: "todos"
```

Keep the files without a match:

```nurt example
find "/srv/app/src" glob: "**/*.rs" |> join (search "TODO" "/srv/app/src" mode: literal) on: path into: "todos" kind: left |> filter len(todos) == 0
```

List the files that the session did not change:

```nurt example
find "/srv/app/src" glob: "**/*.rs" |> join (session.changes) on: path into: "change" kind: left |> filter len(change) == 0 |> select path
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `right` or `on` is missing | give the right side and the key field |
| `E_UNKNOWN_FIELD` | the left or the right records have no key field; `expected` lists the fields of that side | use one of the listed fields or set `right_on` |
| `E_INVALID_VALUE` | `kind` is not `inner` or `left`, or the record already has the field `into` (`problem: field_exists`) | choose `inner` or `left`, or another name for `into` |
| `E_ARG` | the pipeline of `right` has a stage that changes state | give a pipeline that only reads |
| `E_TYPE` | the named result of `right` does not hold records | join a named result of records |
| `E_LIMIT` | the right side has more records than the limit | narrow the right side |

## Related

`group`, `filter`, `select`, `distinct`, `session.changes`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
