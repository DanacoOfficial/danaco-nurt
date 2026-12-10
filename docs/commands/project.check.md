---
command: project.check
group: verify
summary: Format, build, lint and test a project in one procedure and return one verdict.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/project.check.md -->
<!-- Responsibility:   Documents project.check. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# project.check

## Synopsis

```text
project.check [<path>] [name: value]...
```

## Description

Checks a project after a change with one command instead of four. The command
formats the sources, builds the project, runs the type checks and linters and
runs the tests, and returns one verdict: a `check_run` header with the outcome
of every step and one `check_step` record per step.

The project is detected from the files of the directory in the order of
`test.run`: a script project (`package.json`, `tsconfig.json`), a Python
project (`pyproject.toml`, or signs of pytest tests), a Go module (`go.mod`)
and a Cargo package (`Cargo.toml`). The first one found is the project. Its
steps come from a table of rules that ships with the program; the same
directory always gives the same plan.

| Project | `format` | `build` | `lint` | `test` |
|---|---|---|---|---|
| `cargo` | formatters of `analyze.format` | `cargo build --workspace --message-format=short` | `analyze.check checks: [types, lint]` | `test.run` |
| `go` | formatters of `analyze.format` | `go build ./...` | `analyze.check checks: [types, lint]` | `test.run` |
| `node` | formatters of `analyze.format` | `npm run build --silent`, when `package.json` has a `build` script | `analyze.check checks: [types, lint]` | `test.run` |
| `python` | formatters of `analyze.format` | none | `analyze.check checks: [types, lint]` | `test.run` |

The steps run in the order `format`, `build`, `lint`, `test`, whatever the
order of `steps`. `format` rewrites the files that the available formatters
would change; the previous content is kept in the trash. `changed_only`
narrows `format` and `lint` to the files changed in the repository.

`commands` replaces a step with a command of the call, by step name. A command
of `test` runs through `test.run command:`; a command of any other step runs as
a program, and its output is read for diagnostics with the reader of the
project (the Go, Rust and TypeScript forms `file:line:column: message`) or,
for a directory without a recognised project, with all of them. A directory
without a recognised project is checked with the commands given, and only with
them.

A name in `commands` that is none of the four steps defines a step of the
call, so that a chain of any programs is one check: build, then the step of the
call, then test. Such a step runs after the steps of the table, in the order in
which the call writes the names, as a program whose output is read with the
readers of diagnostics. It stops the check at its failure like every other step,
and `rerun` of a failed step of the call is the program `project.check commands:
{name: [...]}` with its command. `steps` names only the four steps of the
table; a step of the call runs whenever `commands` names it.

Each step has its own time limit, `timeout`. A step whose program is not
installed is skipped with the reason `tool_missing`; a test step of a project
without a test framework is skipped with the reason `no_framework`. A step
that cannot be carried out or that ends by its limit has the status `error`
and does not prevent the verdict.

With `stop_on: first_failure` the steps after a failed step are skipped with
the reason `after_failure`; with `never` every step runs.

The verdict has three states in the field `status` of `check_run`: `passed`
(every planned step ran and none failed), `failed` (a step failed or ended in
an error) and `incomplete` (no step failed, but a step did not run). A step
that did not run is not a step that passed: its `check_step` has `passed:
false`, so `project.check |> assert all: passed` fails, and the check has
`passed: false`. The steps that did not run are listed in `not_run`, each as
`step: reason`, with the reasons `tool_missing` (the program of the step, or a
tool of the lint step, is not installed), `no_framework` (the project has no
test framework), `no_tests` (the test run found no tests), `not_planned` (the
step was asked for in `steps` and the project has no rule or command for it),
`no_script` (a `node` project without a `build` script) and `after_failure`.
`hint` says how to make them run: install the program or put it on the search
path, or give the step a command with `commands:`. A check in which a step
failed has the status `failed` whatever else was skipped.

In the `lint` step a kind of check for which the project has no tool at all
does not apply to it and is not counted (a Go project has no type checker of
its own, so `types` is left out); a tool that the project configures and that
is not installed is a check that did not run, and the step is skipped with the
reason `tool_missing`.

`since: last` compares the diagnostics of the steps `build` and `lint` with the
previous check of the same directory. The key of a diagnostic is the file, the
code and the message, without the line and the column, so that a diagnostic
that only moved is not new. `new` counts the diagnostics that the previous
check did not report and `fixed` those that are gone. The test step reports
the regressions and the fixed tests of `test.run` in the same fields. The
check that was compared is the `baseline` of the header.

The complete output of a `build` step is written to a file in the state
directory and named in `output_file`.

When the steps do not end within `wait`, the program that is running goes on
as a background job, and the job carries the rest of the check: when that
program ends, the following steps run, the check is stored and the final record
of the job is the same `check_run` verdict. Read it with `jobs "<id>" view:
result`. A step of `format` or `lint` that is running when `wait` ends is not
interrupted; the waiting time is checked before each step that runs a program.

The verdict is stored in the state directory with its steps and the keys of
its diagnostics.

### Progress and estimated time

A check shows which step it is in without a call to `jobs`. Each step that
starts is reported as a progress event with its place in the plan, and the
program of a step that runs for more than 2 seconds adds an event at most once
every 2 seconds (see `test.run`). The MCP server forwards the events as
progress notifications; the time is the time since the start of the check:

```text
project.check step 2/4 build · elapsed 14s · est. 41s
project.check step 4/4 test · 41/118 tests · elapsed 31s · est. 41s
```

The test step adds the counts of `test.run`. The estimate `est.` is the median
of the durations of the last 5 checks that passed with the same key: the
command, the kind of project and the directory. The first check of a key has no
estimate, and a check that failed or did not run completely is not added to the
history. The history is the file `verify/progress.json` in the state directory;
it holds names and durations and never any output.

When the steps do not end within `wait`, the `job` record carries the same
line as `progress_line`, with the state in front, and `jobs "<id>"` shows it
while the program runs:

```text
running · project.check step 4/4 test · 41/118 tests · elapsed 31s · est. 41s
```

In the line of a job `step 4/4` is the number of the step that runs as the job;
the steps that follow it run when its program ends.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `path` | none | Project directory. |
| `steps` | `list<enum(format\|build\|lint\|test)>` | none | Steps to run, always in the order format, build, lint, test; all steps of the project when omitted. |
| `changed_only` | `bool` | `false` | Format and lint only the files changed in the repository. |
| `stop_on` | `enum(first_failure\|never)` | `first_failure` | first_failure skips the steps after a failed step; never runs every step. |
| `since` | `enum(none\|last)` | `last` | last compares the diagnostics with the previous check of the directory and reports the new and the fixed ones. |
| `commands` | `map<list<text>>` | none | Command of a step that replaces the step of the project, by step name; the only plan of a directory without a recognised project. |
| `timeout` | `duration` | `30m` | Time limit of each step. |
| `wait` | `duration \| enum(forever)` | `120s` | Time to wait before the rest of the check continues as one job; forever waits until every step ends. |
| `failures` | `int` | `10` | Maximum number of diagnostics of the failed step listed in the verdict. |
| `message_lines` | `int` | `5` | Maximum number of message lines per failed test. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `check_run`, `check_step`, `job` |

The command takes no input. It produces a `check_run` header followed by one
`check_step` record per planned step, or a `job` record when the check
continues in the background.

`check_run` holds `passed`, the `project`, the outcome of every step in
`steps`, the `duration`, and, for a failed check, `failed_step`, its first
diagnostics in `first` as `file:line:column  code  message`, `more` (the
diagnostics that `failures` left out) and `rerun`, the program that runs only
that step again. `check_step` holds `name`, `status` (`passed`, `failed`,
`skipped` or `error`), `passed` (true unless the status is `failed` or
`error`), `duration`, `errors`, `warnings`, `new`, `fixed`, `detail`, `reason`,
`first`, `command` and `output_file`. `passed` makes
`project.check |> assert all: passed` a check of every step.

The text form of a check that passed is two lines:

```text
project.check passed  cargo  14.2s
format ok · build ok 6.1s · lint ok (2 warnings) · test ok 118 passed
```

The text form of a check that failed gives the failed step with its counts,
the first diagnostics, the skipped steps, the file with the complete output and
the program that runs the step again:

```text
project.check failed at build  cargo  6.2s
build: 3 errors (2 new, 1 unchanged since ck-4)
  src/a.rs:12:5  E0308  mismatched types
  src/b.rs:40:9  E0425  cannot find value `x`
skipped: lint, test   full: /state/verify/checks/ck-5-build.txt   rerun: project.check steps: [build]
```

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `process` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `user_program` |
| Reversibility conditions | Files changed by the formatters and by the programs of the steps are reversible when their previous content was preserved; effects outside the file system are irreversible. |

## Examples

Check the project of the current directory.

```nurt example
project.check
```

Check only the build and the tests, and run the tests even when the build fails.

```nurt example
project.check steps: [build, test] stop_on: never
```

Check a directory without a recognised project with the commands of its makefile.

```nurt example
project.check "/home/user/app" commands: {build: ["make", "all"], test: ["make", "test"]}
```

Change the files and keep the change only when the whole check passes. The
check waits for its steps (`wait: forever`), because a check that continued as
a job would return a `job` record, which has no field `passed`.

```nurt example
replace /oldName/ "newName" in: ["/home/user/app/src/main.go"] |> verify (project.check wait: forever |> assert all: passed)
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | No project was recognised in the directory and no command was given. | Give `commands: {build: ["<program>", "<argument>"]}`. |
| `E_UNKNOWN_VALUE` | A step name in `steps` or `commands`, or a value of `stop_on` or `since`, is unknown. | Use `format`, `build`, `lint` or `test`. |
| `E_INVALID_VALUE` | A command in `commands` is empty. | Give the program and its arguments. |
| `E_TIMEOUT` | Not raised: a step that ends by `timeout` has the status `error` and the reason `timeout`. | Raise `timeout` or run the step alone with `steps:`. |

## Related

`test.run`, `analyze.check`, `analyze.format`, `verify`, `jobs`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
