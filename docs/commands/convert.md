---
command: convert
group: text
summary: Convert the text encoding, line endings or byte order mark of files.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/convert.md -->
<!-- Responsibility:   Reference of the `convert` command: convert the text encoding, line endings or byte order mark of files. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.11, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# convert

## Synopsis

```text
convert <path>... [name: value]...
```

## Description

`convert` rewrites text files in another encoding, with other line endings
or with the byte order mark added or removed. At least one of `encoding`,
`line_ending` and `bom` must be given.

The encoding and the line endings of each file are detected as by `read`;
encodings other than UTF-8 and UTF-16 are recognised from the list of the
configuration key `text.legacy_encodings`. The whole conversion is checked
before any file changes: a character the target encoding cannot represent
fails with `E_ENCODING`, with the path, line and column of the character,
and no file is written. A file that already has the requested form is not
written and is reported as `unchanged`. So is a file whose bytes are the same
in the requested encoding: a text of ASCII characters is the same file in
UTF-8 and in `windows-1250`, so no operation is recorded for it.

`line_ending` converts every line ending, also in files with mixed line
endings; a missing line ending at the end of the file stays missing. Without
`bom`, a file that keeps its encoding keeps its byte order mark, a file
converted to UTF-16 receives one, and a file converted to any other encoding
is written without one. A byte order mark exists only in UTF-8 and UTF-16.

In the source form every path must be a text file. In the stage form the
input `entry` records name the files; records of directories and of other
entries that are not regular files are skipped, and files with binary
content are skipped and counted in `binary_skipped`. A path given twice is
converted once.

A conversion that changes the text, for example its line endings, shows the
difference in the `change` record as `edit` does: `diff` holds the hunks, at
most `report.diff_max_hunks` of them, and `added` and `removed` count the lines
of the whole difference.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `list<path>` | none | Files to convert in the source form. |
| `encoding` | `text` | none | Target encoding, such as utf-8 or windows-1250. |
| `line_ending` | `enum(lf\|crlf\|cr\|keep)` | `keep` | Target line ending, or keep to leave line endings unchanged. |
| `bom` | `bool` | none | Add or remove the byte order mark. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none`, `entry` | `effect` |

The `effect` record has one `change` per converted file with
`encoding_before`, `encoding_after`, `line_ending_before`,
`line_ending_after`, `bom_before`, `bom_after`, `size_before` and
`size_after`.

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |

Notable entries: `encoding_changed` and `line_ending_changed` with the values
before and after in `detail`, `bom_changed` with `added` or `removed`,
`unchanged` for files already in the requested form, `binary_skipped` and
`nothing_matched` for an empty input.

## Examples

Convert a Windows-1250 file with CRLF line endings to UTF-8 with LF.

```nurt example
convert "/srv/legacy/notes.txt" encoding: "utf-8" line_ending: lf
```

```text expected
OK convert · 1 file · 412b → 398b · undo 31
  /srv/legacy/notes.txt    412b → 398b  a1b2c3d4 → e5f6a7b8
notable
  ! encoding_changed  /srv/legacy/notes.txt  windows-1250 -> utf-8
  ! line_ending_changed  /srv/legacy/notes.txt  crlf -> lf
```

Convert the line endings of the listed scripts to CRLF.

```nurt example
find "/srv/app/scripts" glob: "*.cmd" type: file |> convert line_ending: crlf
```

```text expected
OK convert · 1 file · 96b → 102b · undo 32
  /srv/app/scripts/build.cmd    96b → 102b  0f1e2d3c → 4b5a6978
notable
  ! line_ending_changed  /srv/app/scripts/build.cmd  lf -> crlf
  - unchanged  /srv/app/scripts/test.cmd  the written content is identical to the existing content
```

Remove the byte order mark of a CSV file.

```nurt example
convert "/srv/app/data.csv" bom: false
```

```text expected
OK convert · 1 file · 2.4kib → 2.4kib · undo 33
  /srv/app/data.csv    2.4kib → 2.4kib  5c6d7e8f → 9a0b1c2d
notable
  ! bom_changed  /srv/app/data.csv  removed
```

Convert a file of the DOS code page 852, with `ibm852` in
`text.legacy_encodings`, to UTF-8.

```nurt example
convert "/srv/dos/menu.txt" encoding: "utf-8"
```

A character that Latin-2 cannot represent stops the conversion.

```nurt example
convert "/srv/app/notes.txt" encoding: "iso-8859-2"
```

```text expected
ERROR convert · E_ENCODING · character `→` (U+2192) at line 2, column 8 cannot be represented in `iso-8859-2` · fix: convert "/srv/app/notes.txt" encoding: "utf-8"
  location /srv/app/notes.txt:2:8
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | No `path` in the source form, or none of `encoding`, `line_ending` and `bom`. | Give the files and the form to convert to. |
| `E_PARAM_CONFLICT` | `path` is given in the stage form. | Remove `path`, or start the pipeline with `convert`. |
| `E_UNKNOWN_VALUE` | `encoding` or `line_ending` has an unknown value. | Use a listed encoding or line ending. |
| `E_INVALID_VALUE` | `bom: true` for an encoding without a byte order mark (`problem: bom_not_supported`), or a path that is not a regular file (`problem: not_a_file`). | Remove `bom`, or convert the files of a directory with `find ... type: file \|> convert`. |
| `E_ENCODING` | A file is not valid in its detected encoding, or a character cannot be represented in the target encoding; `details` give `character`, `line`, `column` and `byte`. | Convert to `utf-8`, or remove the character. |
| `E_BINARY` | A path of the source form has binary content. | Give text files only. |
| `E_LIMIT` | A file is larger than the limit of text files. | Convert smaller files. |
| `E_STALE` | A file changed after the plan. | Repeat the call. |
| `E_NOT_FOUND` | A file cannot be read or written. | Check the path and its permissions. |
| `E_PERMISSION` | A file cannot be read or written. | Check the path and its permissions. |
| `E_IO` | A file cannot be read or written. | Check the path and its permissions. |

## Related

`read ... encoding:` reads a file in a given encoding. `write`, `replace`,
`insert` and `edit` keep the encoding and line endings of a file; `convert`
is the explicit way to change them. `undo` restores the previous content.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
