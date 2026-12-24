---
command: parse
group: text
summary: Extract fields from text with the named groups of a regular expression.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/parse.md -->
<!-- Responsibility:   Reference of the `parse` command: extract fields from text with the named groups of a regular expression. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# parse

## Synopsis

```text
line|match|content |> parse <pattern>
```

## Description

`parse` matches `pattern` against the text of each record and gives a `row`
record whose `cells` are the named groups of the match; a group that does not
take part in the match is `null`. Groups are named with `(?<name>…)`. The row
keeps the `path` of its input record.

A captured text written as a JSON number is a number: `8080` and `-7` are
`int`, `0.25` is a `number`, and `1.50` or `1e3` keep their digits as an exact
decimal. Every other capture is text, also `007`, `+1`, `.5`, `1.2.3`, an
integer beyond 64 bits and an empty capture, so codes and identifiers keep
their form. `filter port > 1024` and `sort size` therefore compare numbers
without a conversion.

The named groups are addressed directly in the stages that follow:
`group level`, `select level message` and `filter level == "ERROR"` read the
cell `level`, and the written form `cells.level` keeps working. When a row has
a field and a cell of the same name, the cell has precedence; the fields of
a row are `path`, `no` and `table`. A name that is neither a field nor a cell
fails with `E_UNKNOWN_FIELD`, and the error lists the fields together with the
cells.

| Input | Text | Rows |
|---|---|---|
| `line` | `text` | one row for the first match, numbered by the line |
| `match` | `line`, the whole line of the match | one row for the first match, numbered by the line |
| `content` | `text`, read line by line | one row for the first match of each line, numbered by the line |

A `content` record, which `read` gives, is processed exactly as the `line`
records of `lines` are: a pattern is matched against one line at a time, so
`read "/home/user/app.log" |> parse …` and `lines "/home/user/app.log" |> parse …`
give the same rows. When the `content` record holds a range of lines, the
numbering starts at the start of the range.

Records the pattern does not match give no row. The stage is lazy and keeps
the header of the stream.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `pattern` | `regex` | required | Pattern whose named groups become fields. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `line`, `match`, `content` | `row` |

## Effect

| Property | Value |
|---|---|
| Category | `transform` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Split log lines into a level and a message:

```nurt example
lines "/home/user/app.log" |> parse /(?<level>[A-Z]+) (?<message>.*)/
```

Count the log lines of each level; `level` is a named group of the pattern:

```nurt example
read "/home/user/app.log" |> parse /^(?<level>[A-Z]+) (?<message>.*)$/ |> group level
```

Keep the messages of the lines with the level `ERROR`:

```nurt example
lines "/home/user/app.log" |> parse /(?<level>[A-Z]+) (?<message>.*)/ |> filter level == "ERROR" |> select level message
```

Read the settings of an environment file:

```nurt example
read "/home/user/app.env" |> parse /^(?<key>\w+)=(?<value>.*)$/m
```

Extract a name and a number from the lines found by a search:

```nurt example
search /port/ "/home/user/app.conf" |> parse /(?<name>\w+)\s*=\s*(?<value>\d+)/
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | the pattern has no named groups | name the groups, for example `(?<level>\w+)` |
| `E_REGEX` | the pattern does not compile | correct the pattern |
| `E_TYPE` | the input records are not `line`, `match` or `content` | read the text first with `lines`, `search` or `read` |

## Related

`split`, `search`, `lines`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
