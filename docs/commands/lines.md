---
command: lines
group: core
summary: Produce the lines of a file, of the input content or of the output of a finished run.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/lines.md -->
<!-- Responsibility:   Reference of the `lines` command: produce the lines of a file, of the input content or of the output of a finished run. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.12, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# lines

## Synopsis

```text
lines <path> [<range>]
entry|content|exec |> lines [<range>]
```

## Description

`lines` produces one `line` record per line of a text file. The source form
reads the given file; the encoding is detected, so UTF-16 and legacy
encodings such as Windows-1250 are decoded. The stage form reads the files of
input `entry` records and the text of input `content` records; directory
entries are passed over, and binary files are skipped and counted (notable
`binary_skipped`). An `exec` record, the result of `run`, gives the lines of
the file of its standard output (`stdout_file`) or of its merged output
(`output_file`), so `run ["git", "log", "--oneline"] cwd: "/srv/app" |> lines |>
first 5` reads the output of a program as records. After `run` the stages
`lines`, `parse` and `split` are allowed besides `assert`, `filter`, `select`,
`first`, `last`, `skip`, `count`, `sort` and `group`.

The text of the response has the columns `no` and `text`, with the path of
the file once above the table (`path  /srv/app/notes.txt`); lines of several
files keep the column `path`. The other fields of a `line` record
(`line_ending`, `etag`, `start`, `end`, `encoding`) are part of the record in
the format `json` and appear in the text with `verbosity: detailed` or when
the call parameter `fields` names them.

A line ends at a line feed, which may be preceded by a carriage return; a
text with carriage returns and no line feed is split at the carriage
returns. A last line without a line ending is a line, and a final line
ending does not start another line, so an empty file has no lines.

`range` selects lines by number from 1; lines past the end of the file are
not produced. Lines of a `content` record keep the numbers of the file, so
`read … lines: 10..20 |> lines` numbers them from 10, and
`read … lines: [10..20, 1..2] |> lines` numbers the lines of every range from
its first line.

When the rest of the program uses only the first records of `lines` (`first 5`,
or the page limit of the call) and needs no entity tag, `lines` of a UTF-8 file
reads only the start of the file, up to the lines that are used and one more,
and the response can hold more lines than are used. A file of 50 MiB then gives
its first lines at once, as `read … lines: 1..3` does. A file in another
encoding, a program that follows with a change, and a file that ends in the
bytes read are read whole.

`start` and `end` are byte offsets of the line in the file as stored,
without the line ending, also for files that are not UTF-8. They are left
out for `content` records that hold one or more ranges of lines.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `path` | required | File to read in the source form. |
| `range` | `range` | `all` | Line range. |

## Input and output

| Form | Input | Output |
|---|---|---|
| `source` | `none` | `line` |
| `stage` | `entry`, `content`, `exec` | `line` |

`line` fields: `path`, `no`, `text` (without the line ending),
`line_ending` (`lf`, `crlf`, `cr` or `none`), `etag`, `start`, `end`,
`encoding`.

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Show the second and third line of a file.

```nurt example
lines "/home/user/app/notes.txt" 2..3
```

```text expected
/home/user/app/notes.txt:2: beta
/home/user/app/notes.txt:3: gamma
```

Split the lines read by `read`, keeping the line numbers of the file.

```nurt example
read "/home/user/app/notes.txt" lines: 3..4 |> lines
```

```text expected
/home/user/app/notes.txt:3: gamma
/home/user/app/notes.txt:4: delta
```

Show the first line of every text file found.

```nurt example
find "/home/user/app" glob: "*.txt" |> lines 1
```

A response that leaves lines out carries `more: next` in its first line and the field
`continuation`; the command `next` returns the next part without running the
command again.

```text
OK lines · shown 50 · more: next
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | No file in the source form. | Give `path`. |
| `E_INVALID_VALUE` | A bound of `range` is below 1. | Number lines from 1, as in `1..20`. |
| `E_TYPE` | `range` is not a range, or an input record is neither `entry` nor `content`. | Give a range such as `10..20`, or pass records of files. |
| `E_BINARY` | The file of the source form has binary content. | Use `read view: hex` for binary files. |
| `E_ENCODING` | The content is not valid in the detected encoding. | Read the file with `read encoding:` and convert it with `convert`. |
| `E_LIMIT` | The file is larger than the text limit. | Read a range of lines with `read lines:`. |
| `E_NOT_FOUND` | The file does not exist. | Check the path. |
| `E_PATH_RELATIVE` | A relative path is given without a base directory. | Give an absolute path or set the `base` option. |

## Related

`read`, `search`, `replace`, `insert`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
