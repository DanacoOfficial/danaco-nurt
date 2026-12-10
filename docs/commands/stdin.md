---
command: stdin
group: system
summary: Read the standard input of the process as lines, text, JSON or bytes.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/stdin.md -->
<!-- Responsibility:   Reference of the `stdin` command: read the standard input of the process as lines, text, JSON or bytes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# stdin

## Synopsis

```text
stdin [name: value]...
```

## Description

`stdin` reads what the program receives on the standard input of the process
and returns it as records. It is what `process.stdin` and
`fs.readFileSync(0)` give a Node.js script, what `cat` and `read` give a shell
script, and what `$input` gives a PowerShell script, so that a program of the
language can be a filter: `echo data | nurt run program.nurt`.

The form `as` selects the records:

| `as` | Records |
|---|---|
| `lines` (default) | One `map` record for each line, with `no` (from 1) and `text` without its line ending (`\n` or `\r\n`); the last line may lack the line ending, and empty input gives no record. |
| `text` | One record with `text`, the whole input, and its `size` in bytes. |
| `json` | The items of a JSON document: one record for each element of an array and one record for an object; an element that is not an object is the field `value` of its record. |
| `bytes` | One record with `bytes` and its `size`, for input that is not text. |

The read ends at the end of the input. It is bounded by `max_bytes`, which ends
the command with `E_LIMIT` when the input is longer, and by `timeout`, which
ends it with `E_TIMEOUT` when the sender does not close the input in time; a
cancelled execution ends the wait at once. Input that is not UTF-8 text is
refused with `E_BINARY` for `lines`, `text` and `json`, and invalid JSON with
`E_DOC_PARSE`.

**A terminal.** When the standard input is a terminal, `stdin` ends with
`E_INTERACTIVE`, because a program that waits for a keyboard it did not
announce would hang. `terminal: true` reads from the terminal until the end of
input (Ctrl-D on Unix systems, Ctrl-Z and Enter on Windows).

**A protocol.** In `nurt serve`, `nurt mcp` and `nurt lsp` the standard input
carries the protocol, and `stdin` ends with `E_UNSUPPORTED` instead of reading
bytes that are not for the program.

The input is consumed: a second call finds the end of the input, so a program
reads the standard input once and keeps the records with `let`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `as` | `enum(lines\|text\|json\|bytes)` | `lines` | Form of the records: one record for each line, one record with the text, the items of a JSON document, or one record with the bytes. |
| `max_bytes` | `size` | `16mib` | Largest input; a longer one ends the command with E_LIMIT. |
| `timeout` | `duration` | `30s` | Time in which the input must end. |
| `terminal` | `bool` | `false` | Read from a terminal until its end of input; without it a terminal is refused. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `map` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Waits | always blocks the call |

The command only reads. It opens no log operation, and its static check
reports that it waits and raises the time limit of the program to `timeout`, as
`sleep` does.

## Examples

Count the lines that arrive on the standard input:

```nurt example
stdin |> count
```

Keep the lines that contain an error:

```nurt example
stdin |> filter text ~ /error/i |> select no text
```

Read a JSON array from a pipe and keep the failed items:

```nurt example
stdin as: json |> filter status != "ok" |> select id status
```

Save the whole input to a file:

```nurt example
stdin as: text |> select text |> write "/home/user/input.txt" mode: overwrite
```

Read at most 1 MiB and wait at most five seconds for the sender:

```nurt example
stdin as: lines max_bytes: 1mib timeout: 5s |> first 10
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | `as` is not one of the four forms, `max_bytes` is negative or `timeout` is not longer than zero. | Correct the value as described in the message. |
| `E_TYPE` | A parameter has a value of another type. | Give a value of the type in the table. |
| `E_INTERACTIVE` | The standard input is a terminal. | Pipe data into the program, or give `terminal: true`. |
| `E_UNSUPPORTED` | The standard input carries the protocol of `serve`, `mcp` or `lsp`. | Pass the data as a parameter or in a file. |
| `E_LIMIT` | The input is longer than `max_bytes`. | Raise `max_bytes`. |
| `E_TIMEOUT` | The input did not end within `timeout`. | Close the input in the sender or raise `timeout`. |
| `E_BINARY` | The input is not UTF-8 text. | Read it with `as: bytes`. |
| `E_DOC_PARSE` | `as: json` and the input is not valid JSON. | Check the sender. |
| `E_IO` | The read of the standard input failed. | Run the program again. |
| `E_CANCELLED` | The execution was cancelled. | Run the command again. |

## Related

`lines`, `read`, `watch`, `filter`, `select`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
