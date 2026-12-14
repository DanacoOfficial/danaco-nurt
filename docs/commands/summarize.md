---
command: summarize
group: text
summary: Compute count, sum, minimum, maximum and average of fields, optionally per group.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/summarize.md -->
<!-- Responsibility:   Reference of the `summarize` command: compute count, sum, minimum, maximum and average of fields, optionally per group. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# summarize

## Synopsis

```text
any |> summarize <fields>... [name: value]...
```

## Description

`summarize` gives one `summary` record per field in `fields`, and per group
when `by` is given, with the fields `field`, `count`, `sum`, `min`, `max` and
`average`; with `by`, the record starts with the group value under the name
of the `by` field.

`count` is the number of values other than `null`; `null` values are
skipped. Integers and numbers sum to an integer or a number and average to a
number. Sizes and durations sum and average in their own unit, rounded to
whole bytes and milliseconds. For text and other types, `sum` and `average`
are `null` and `min` and `max` follow the total order of values.

Values of different type families in one field (`int` and `text`, `size`
and `int`) are `E_TYPE`: they have no common order. A field whose values are
all texts that hold numbers (`"10"`, `"2.5"`), as `parse` and `split`
produce them, is `E_TYPE` too, because the texts would not sum and would
compare as texts (`"10"` below `"3"`). Convert the field with `int` or
`number` first: `select n: int(n) |> summarize n`.

Without `fields`, each group gives one record with the number of its records
in `count`. Groups are ordered by their value. An empty input without `by`
gives one record per field with `count` 0.

`by: directory` groups records that have a `path` by the directory of the path, also
records such as the matches of `search`, which have no field `directory` of their own.
The lines of the files of a tree per directory come from one call, without a shell:
`search /^/ DIR glob: "**/*.rs" |> summarize by: directory`.

The first line of a result that holds all its groups ends with a conclusion in one
sentence: `3 groups hold 12 records; the largest is src (7)`. The statistics of
`fields` without `by` end with one clause for each field: `size: 12 values, 3.2mib in
total, 10b to 1.1mib, 270.5kib on average`; a field whose values have no sum or average
(texts) gives the range only. The statistics of fields in groups, and a result cut by
`limit`, have none.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `fields` | `list<field>` | none | Numeric fields to summarize. |
| `by` | `field` | none | Field whose value forms the groups. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `any` | `summary` |

## Effect

| Property | Value |
|---|---|
| Category | `transform` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Compute the total and average size of the files of a project:

```nurt example
find "/home/user/project" |> summarize size
```

Compute the size statistics per extension:

```nurt example
find "/home/user/project" |> summarize size by: extension
```

Count the files per extension:

```nurt example
find "/home/user/project" |> summarize by: extension
```

Count the lines of the Rust files per directory:

```nurt example
search /^/ "/home/user/project/src" glob: "**/*.rs" |> summarize by: directory
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_UNKNOWN_FIELD` | a field is not in the records; `expected` lists their fields | use one of the listed fields |
| `E_TYPE` | a field mixes type families, or holds only numbers written as text | convert the field first: `select n: int(n)` or `select n: number(n)` |
| `E_LIMIT` | more groups than the limit | group by a field with fewer values |

## Related

`group`, `count`, `distinct`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
