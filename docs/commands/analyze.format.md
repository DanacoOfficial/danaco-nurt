---
command: analyze.format
group: verify
summary: Format source files with the formatter configured for each language.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/analyze.format.md -->
<!-- Responsibility:   Documents analyze.format. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.5, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# analyze.format

## Synopsis

```text
analyze.format <path>... [name: value]...
```

## Description

Finds the files that the configured formatters would change, then runs the
formatters on exactly those files. The formatters are Prettier, Biome, Ruff,
`gofmt` and `rustfmt`. The set of files is determined before any formatter
starts: each formatter is first run in its check mode on the requested files.
The formatter programs are looked up as `analyze.check` looks up its tools.
When the project has formatters for the files in scope and none of them can be
started, the command fails with `E_EXTERNAL_MISSING` and the message
`no tool found for <language>`; the note `nothing_matched` means that the
formatters ran and no file needs formatting.

The result lists the files, each with its absolute path as the other commands
that change files do, and shows up to `sample_lines` changed lines per file as
`-old` and `+new` lines. The previous content of each file is kept in the
journal, so `undo` brings the files back as they were before the formatting.
The samples are made by formatting a copy of the file in a scratch directory;
the copy is not watched and the journal has no operation for it.

Files changed outside the determined set are detected as for `run`.

Each formatter that ends is reported as a progress event, for example
`prettier 1/2 formatters · elapsed 3s · est. 8s`, which the MCP server forwards
as a progress notification. The estimate is the median of the durations of the
last 5 formatting passes of the directory that ended without an error; the
first pass has no estimate (see `analyze.check`).

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `list<path>` | none | Files or directories to format. |
| `changed_only` | `bool` | `false` | Only files changed in the repository. |
| `sample_lines` | `int` | `12` | Maximum number of changed lines shown per file, from 1 to 200. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

No input. Output: an effect report with one change per formatted file.

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `process` |
| Reversibility | `reversible` |
| Implementation | `user_program` |
| Reversibility conditions | The previous content of every file passed to the formatter is kept in the journal. |

## Examples

Format files changed in the repository.

```nurt example
analyze.format changed_only: true
```

Format one directory and show more changed lines.

```nurt example
analyze.format "/home/user/app/src" sample_lines: 40
```

Format two directories.

```nurt example
analyze.format "/home/user/app/src" "/home/user/app/tests"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_SPAWN` | A formatter ended with a failure. | Run `analyze.check checks: [format]` and fix the reported syntax errors. |
| `E_EXTERNAL_MISSING` | No formatter of the project, for the files in scope, was found (`no tool found for <language>`). | Install the formatter or add its directory to `PATH`; `analyze.tools` lists the tools of the project. |
| `E_PROGRAM_NOT_FOUND` | A formatter program could not be started. | Install the formatter or fix its path. |

## Related

`analyze.check`, `analyze.tools`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
