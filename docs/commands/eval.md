---
command: eval
group: text
summary: Run text as a Nurt program that only reads and return its records.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/eval.md -->
<!-- Responsibility:   Reference of the `eval` command: run text as a Nurt program that only reads and return its records. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# eval

## Synopsis

```text
eval <program>
```

## Description

`eval` runs a text as a Nurt program and returns the records of the program.
It starts a pipeline, so the records can be passed to later stages. It is the
Nurt form of `eval` of a shell and of `Invoke-Expression`, for the case in
which a program builds the text of a query: the path, the filter or the
command of a reading program comes from a value.

The text is not trusted more than the text of a request. It goes through the
same parser, corrections, binder, planner and executor, with the same
catalog, the same configuration and the same limits, so every check that
applies to a program applies to it. `eval` adds three rules:

- The program only reads. A text that changes the world, that is a program
  with an effect on files, programs, services, the registry or a repository,
  is refused with `E_ARG` before anything runs; such a program is run by a
  call of its own, which has its own trash entry and its own approval.
- The text does not call `eval`. A program that builds a program that builds a
  program is refused with `E_ARG`.
- The text does not see the names of the program around it. A value reaches
  the text by being joined into it with `+`; the value is then part of the
  program, parsed by the same rules as the rest of the text, so a value that
  holds a quote or a line break changes the program, as it does in a shell.

The relative paths of the text are resolved against the call parameter `base`
of the program around it. A parse, bind or execution error of the text is the
error of the `eval` stage, with its own code and position in the text.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `program` | `text` | required | Text of the program to run. |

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

Run a text that holds a reading program.

```nurt example
eval "evaluate 6 * 7"
```

```text expected
42
```

Run a text with quotes in it.

```nurt example
eval "evaluate \"Release \" + \"1.0\""
```

```text expected
Release 1.0
```

Run a text that holds a size and pass its records on.

```nurt example
eval "evaluate 1.5gib / 3" |> count
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_ARG` | the text changes the world, or it calls `eval` | run the program that changes with a call of its own; write the inner program without `eval` |
| `E_SYNTAX` | the text is not a Nurt program | correct the text; the position is a position in the text |
| `E_TYPE` | the value is not text | give a text, or build it with `+` |
| `E_MISSING_PARAM` | the text is missing | give the text as the first argument |

## Related

`evaluate`, `next`, `help`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
