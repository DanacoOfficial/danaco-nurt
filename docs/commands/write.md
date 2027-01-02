---
command: write
group: core
summary: Write text, bytes or records to a file.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/write.md -->
<!-- Responsibility:   Reference of the `write` command: write text, bytes or records to a file. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# write

## Synopsis

```text
write [<path>] [<text>] (path: <path> | files: <list<map<any>>>) [name: value]...
```

## Description

`write` writes one file, or a batch of files given in `files` in one
transaction: all files are written or none. The content is `text`, the
content named by `from`, the bytes of `data`, or the input records. `size`
truncates or extends the file without content; `data` with `offset` writes
bytes in place. `data` takes a bytes literal, `b"MZ\x90\x00"`: printable ASCII
characters and the escapes `\\`, `\"`, `\n`, `\r`, `\t`, `\0` and `\xNN` (two
hexadecimal digits), one byte each. A text given for `data` fails with
`E_TYPE`, and its `fix` is the same text written as `b"…"`.

`on_conflict: overwrite`, the parameter of `copy` and `move`, is read as
`mode: overwrite`.

`mode` is `auto` when it is not given: a missing file is created and an
existing one is replaced, and the result carries the warning
`overwrote_existing` with the size of the content that was replaced; the
previous content is kept in the trash as with `overwrite`. `create` fails
with `E_EXISTS` when the file exists; `overwrite` replaces the content;
`append` adds the text at the end; `prepend` adds it at the start. Every mode
creates a missing file. `append` adds the text as it is, without a separator: when
the last line of the file has no line ending, the first line of the text joins
it (`a\nb` and `c\n` give `a\nbc\n`; `ensure_newline` ends the text with a line
ending), and the report counts that line as changed (`lines +1 −1`), not as
a new one.

A new file is UTF-8 without a byte order mark, with the line endings of the
configuration key `text.new_file_line_ending` (`lf` by default). An existing
file keeps its encoding, its byte order mark and its line endings, unless
`encoding`, `bom` or `line_ending` give other values; text is appended in the
encoding and line endings of the file. Text that holds a carriage return (`\r`,
as in `"a\r\nb"`) is written exactly as given, with the line endings it has:
neither the configuration nor the line endings of the file change it. `line_ending`
converts every line ending of the text in any case. A character the encoding
cannot represent fails with `E_ENCODING` at its line and column before anything
is written, with a `convert` call as the fix.

A link in the last component of `path` is followed: the file it names is
written and the link stays a link. A directory is never written. Missing
parent directories are created unless `parents` is `false`; each one is a
target of its own. Content identical to the file is not written and is
reported as `unchanged`.

Before the first change, every target is checked once and all problems are
reported together: a path with a name longer than 255 bytes (on Windows
longer than 255 UTF-16 code units, or a path longer than 32767 code units, or
a character Windows does not allow in a name), a target that exists or is
missing, a directory where a file is expected, a parent directory that is
missing or not writable, a read-only file, a file in use by another process
(Windows) and a file that changed. The error carries the code of the most
serious problem and lists every problem in its detail `problems`; nothing is
changed. `mode: overwrite` does not overwrite a file that another process
changed after the plan: the call fails with `E_STALE` and names the files.
Calls that append to the same file at the same time take turns, so every
`mode: append` without `if_match` succeeds and undo knows what each one added.
The environment variable `NURT_CONFLICT` set to `force` overwrites such
files; `if_match` still compares with the etag it names.

Input records are written in `format`; `auto` follows the extension of the
file (`.json`, `.yaml`, `.yml`, `.toml`, `.csv`, `.tsv`), otherwise `text`.
`json` writes an indented array of objects; `csv` and `tsv` write a header
row with every field name followed by one row per record; `text` writes one
line per record, the `text` field when the record has one, otherwise the
record as compact JSON. `yaml` and `toml` need the documents group.

A `registry:/` path writes a registry value on Windows, of the type
`value_type` (`string` by default); `mode` is `auto` (the default, which acts
as `overwrite`), `create` or `overwrite`.

Text written to a file of a known format is checked after the write: a
document format of the documents group, otherwise a language of the code
group. Only syntax errors that the previous content did not have count.
With `validate: reject` such an error rolls the whole write back with
`E_ROLLED_BACK`; with `warn` it is reported as a warning and the write is
kept; `off` skips the check. Bytes, sizes and registry values are not
checked, and without the documents and code groups nothing is checked.

**Privilege.** Files that the account may not change (`/etc/hosts`, files of other accounts) are written with `privilege: elevated`. The entry is in the trash of the account with the owner, group, mode and access control of the previous content, the account has access to the copy, and `undo` restores them through the same backend.

```nurt
write "/etc/hosts" "127.0.0.1 localhost\n" mode: append privilege: elevated
```

With `privilege: auto` the stage runs with the account and is repeated once with `elevated` when a target fails with `E_PERMISSION` or `E_PRIVILEGE`.

A write over the text of an existing file shows the difference in the `change`
record as `edit` does: `diff` holds the hunks, at most `report.diff_max_hunks`
of them, and `added` and `removed` count the lines of the whole difference.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `path` | one of `target` | File to write. |
| `text` | `text` | none | Text to write. |
| `mode` | `enum(auto\|create\|overwrite\|append\|prepend)` | `auto` | Write mode; auto creates a missing file and replaces an existing one with a warning, create fails when the file exists. |
| `from` | `pipeline \| stream<any> \| path` | none | Pipeline, named result or file whose content is written. |
| `encoding` | `text` | `"auto"` | Text encoding; auto keeps the encoding of an existing file. |
| `line_ending` | `enum(lf\|crlf\|cr\|keep)` | `keep` | Line endings of the written text. |
| `bom` | `bool` | as in the existing file | Write a byte order mark. |
| `parents` | `bool` | `true` | Create missing parent directories. |
| `ensure_newline` | `bool` | `false` | End the file with a line ending. |
| `format` | `enum(auto\|json\|yaml\|toml\|csv\|tsv\|text)` | `auto` | Serialization of written records; auto follows the file extension. |
| `files` | `list<map<any>>` | one of `target` | Batch of files written in one transaction, each with path, text and optional mode. |
| `value_type` | `enum(string\|dword\|qword\|multi_string\|expand_string\|binary)` | none | Type of a registry value; only for registry: paths. |
| `file_mode` | `text` | none | Permissions of a new file, such as "0644"; a read-only mode such as "0444" is applied after the content is written, so the file is created with that mode. |
| `size` | `size` | none | Truncate or extend the file to this size. |
| `data` | `bytes` | none | Bytes to write. |
| `offset` | `int` | none | Byte offset at which data is written. |
| `validate` | `enum(off\|warn\|reject)` | `reject` | Roll back a write that adds a new syntax error to a known format. |
| `if_match` | `text \| map<text>` | none | Expected etag of the file, or a map from path to etag for files. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none`, `any` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |

## Examples

Create a file with three lines:

```nurt example
write "/home/user/app/Dockerfile" "FROM alpine:3.20\nRUN apk add --no-cache curl\nCMD [\"sh\"]\n" mode: create
```

```text expected
+ /home/user/app/Dockerfile
```

Append a line to an existing file of 120 bytes:

```nurt example
write "/home/user/app/.gitignore" "dist/\n" mode: append
```

```text expected
120b → 126b
```

Replace a file that uses CRLF line endings; the new text keeps them:

```nurt example
write "/home/user/app/config.ini" "[main]\nport = 8080\n" mode: overwrite
```

Write text that contains quotation marks without escaping them, as raw text
(`r#"…"#`), and let the default mode `auto` apply:

```nurt example
write "/home/user/app/settings.json" r#"{"debug": false}"#
```

```text expected
+ /home/user/app/settings.json
```

Write bytes, not text, with a bytes literal; `\x90` and `\x00` are single bytes:

```nurt example
write "/home/user/app/header.bin" data: b"MZ\x90\x00" mode: create
```

```text expected
+ /home/user/app/header.bin
```

Write two files in one transaction; the missing directory `docs` is created:

```nurt example
write files: [{path: "/home/user/app/a.txt", text: "a\n"}, {path: "/home/user/app/docs/b.txt", text: "b\n"}] mode: create
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | both `path` and `files` are missing, or no text is given for a file that has content | give the file to write; `""` as the text empties a file |
| `E_EXISTS` | `mode: create` and the file exists | add `mode: overwrite` or `mode: append`, or leave `mode` out |
| `E_PARAM_CONFLICT` | two sources of content, `path` with `files`, or `offset` without `data` | give one source of content |
| `E_TYPE` | a text given for `data` | write the text as a bytes literal, `b"…"` |
| `E_ENCODING` | a character the encoding of the file cannot represent | `convert` the file to UTF-8 first, or give `encoding` |
| `E_STALE` | the file changed after its etag was read, or after the plan, also when it is overwritten with `mode: overwrite` | read the file again and use the new etag, or overwrite deliberately with `NURT_CONFLICT=force` |
| `E_NOT_FOUND` | a parent directory is missing and `parents` is `false`, or a link names a missing entry | set `parents: true` or create the target |
| `E_INVALID_VALUE` | the path is a directory, `file_mode` is not octal, or `value_type` is given for a file | correct the value |
| `E_ROLLED_BACK` | the written text adds a syntax error and `validate` is `reject` | correct the text or pass `validate: warn` |
| `E_UNSUPPORTED` | `format: yaml` or `toml` without the documents group | load the group or use `format: json` |
| `E_OS_ONLY` | a `registry:/` path outside Windows | write files instead |
| `E_LIMIT` | a file read for the change is larger than the text limit | write with `data` and `offset`, or `size` |

## Related

`create`, `replace`, `insert`, `edit`, `convert`, `read`, `undo`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
