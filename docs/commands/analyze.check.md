---
command: analyze.check
group: verify
summary: Check code with type checkers, linters, format checks, complexity and duplication analysis, and return a verdict.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/analyze.check.md -->
<!-- Responsibility:   Documents analyze.check. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.2, 2026-11-28 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# analyze.check

## Synopsis

```text
analyze.check <path>... [name: value]...
```

## Description

Runs the analyzers configured in the project and the built-in analyses, merges
their findings and returns the verdict as an `analysis` header followed by
`finding` records. The analysis is stored and can be read again with
`analyze.show`.

Analyzers are detected from configuration files (`tsconfig.json`, ESLint,
Biome, Prettier, `pyproject.toml`, `ruff.toml`, `mypy.ini`, `go.mod`,
`Cargo.toml`) and run with machine-readable output. A program installed in
`node_modules/.bin` is used before the program on the search path. A check
whose tool is not installed, or that the project does not configure, has the
status `missing` and produces the note `tool_missing`; the command does not
fail, but the verdict is not `passed` (see below).

Complexity and duplication are computed from the data of the code service.
Without the service both checks have the status `missing`.

The verdict has three states in the field `status` of the `analysis` header:

| `status` | `passed` | Meaning |
|---|---|---|
| `passed` | `true` | Every requested check ran and no finding has the severity of `fail_on` or a higher one. |
| `failed` | `false` | A check that ran found a finding of that severity. |
| `incomplete` | `false` | A requested check did not run: its tool is missing, it is not configured, or it was skipped. Nothing is known about it. |

A check that did not run never gives `passed: true`, so a quality gate that
reads `passed` does not let code through unchecked. With `status: incomplete`
the header lists the checks in `not_run`, each as `check (tool): reason`, and
`hint` says what to do: install the tool or put it on the search path,
configure it in the project, run `analyze.tools` to see what the project has,
or provide the code service for complexity and duplication. When no check ran
at all, `not_run` starts with `no check ran`. `failed` takes precedence over
`incomplete`. `min_severity` and `max_findings` limit the returned findings
only; the counts and the verdict cover all findings.

### Progress and estimated time

Every check that ends is reported as a progress event, so that a long
analysis shows its place without a call to `jobs`: one event for each external
tool and each built-in check, with the name of the check, the number of checks
that ended and the number of checks planned, the elapsed time and the
estimate. The MCP server forwards each event as a progress notification:

```text
lint 2/4 checks · elapsed 9s · est. 24s
```

The estimate `est.` is the median of the durations of the last 5 analyses that
passed with the same key: the command, the checks asked for (`all` when
`checks` is omitted) and the project directory. The first analysis of a key
has no estimate, and an analysis that failed or did not run completely is not
added to the history. The history is the file `verify/progress.json` in the
state directory; it holds names and durations and never any output. The
checks of one call run in parallel, so the order of the lines follows the order
in which the checks end.

`analyze.format` returns the effect of the formatting and `analyze.tools` the
list of the tools of the project with `found`; neither returns a verdict, so
they cannot be taken for a pass: a formatter that is not installed gives the
note `nothing_matched` and no change, and a tool that is not installed has
`found: false`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `list<path>` | none | Files or directories to check. |
| `changed_only` | `bool` | `false` | Only files changed in the repository. |
| `checks` | `list<enum(types\|lint\|format\|complexity\|duplication)>` | none | Checks to run; all available checks when omitted. |
| `include_tests` | `bool` | `true` | Include test files. |
| `complexity_max` | `int` | `15` | Highest cyclomatic complexity accepted. |
| `fail_on` | `enum(error\|warning)` | `error` | Lowest severity that fails the verdict. |
| `min_severity` | `enum(error\|warning\|info)` | `info` | Lowest severity of findings returned. |
| `max_findings` | `int` | `100` | Maximum number of findings returned. |
| `sample_lines` | `int` | `5` | Maximum number of source lines shown with each finding. |
| `wait` | `duration` | `3s` | Time to wait before the analysis continues in the background as a job. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `analysis`, `finding`, `job` |

No input. Output: one `analysis` record, then `finding` records ordered by
severity, check, file and line. A job record is returned when the analysis
continues in the background.

The field `duplication_percent` of the `analysis` record holds the share of
lines of code in the analysed files that belong to a duplicated block, in
both copies, in percent with one decimal. A line counts once however many
blocks cover it. The field is empty when the duplication check did not run.

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `process` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `user_program` |
| Reversibility conditions | Files changed by the analysis programs are reversible when their previous content was preserved; effects outside the file system are irreversible. |

## Examples

Check the whole project.

```nurt example
analyze.check
```

Check changed files for errors and warnings.

```nurt example
analyze.check changed_only: true fail_on: warning
```

Run only the complexity check with a lower threshold.

```nurt example
analyze.check checks: [complexity] complexity_max: 10
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_ARG` | Unknown check or `fail_on` value. | Use a value from the parameter table. |
| `E_EXTERNAL_MISSING` | `changed_only` without a repository query service. | Run with `changed_only: false`. |
| `E_PROGRAM_NOT_FOUND` | An analyzer program could not be started. | Install the tool or fix its path. |

## Related

`analyze.show`, `analyze.format`, `analyze.tools`, `project.check`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
