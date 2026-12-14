---
command: analyze.tools
group: verify
summary: List the analysis tools detected for a project and whether they are installed.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/analyze.tools.md -->
<!-- Responsibility:   Documents analyze.tools. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# analyze.tools

## Synopsis

```text
analyze.tools <path>... [name: value]...
```

## Description

Lists one `analyze_tool` record for every analyzer and formatter that the
project configuration selects: TypeScript (`tsc`, ESLint, Biome, Prettier),
Python (Ruff, mypy), Go (`go vet`, `gofmt`) and Rust (Clippy, `rustfmt`).
Detection uses configuration files and the extensions of the files in scope.
A program installed in `node_modules/.bin` (or in `.venv/bin` or `venv/bin` of
a Python project) is preferred to the program on the search path. The search
path is the `PATH` of the process, followed by `$GOBIN`, `$GOROOT/bin`, the
`bin` directory of each entry of `$GOPATH`, `$CARGO_HOME/bin`, and `go/bin`,
`.cargo/bin` and `.local/bin` in the home directory. Versions are read with
`--version`, in parallel.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `list<path>` | none | Files or directories to inspect. |
| `changed_only` | `bool` | `false` | Only languages of files changed in the repository. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `analyze_tool` |

No input. Output: `analyze_tool` records with `tool`, `language`, `check`,
`found`, `version`, `config` and `command`.

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

List the tools of the project.

```nurt example
analyze.tools
```

List the tools for changed files.

```nurt example
analyze.tools changed_only: true
```

List the tools for one directory.

```nurt example
analyze.tools "/home/user/app/services/api"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_EXTERNAL_MISSING` | `changed_only` without a repository query service. | Run with `changed_only: false`. |

## Related

`analyze.check`, `analyze.format`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
