---
command: test.run
group: verify
summary: Run the tests of a project and return typed results with a fingerprint of the code state.
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/test.run.md -->
<!-- Responsibility:   Documents test.run. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# test.run

## Synopsis

```text
test.run [<path>] [name: value]...
```

## Description

Runs the test framework of the project in `path` and returns one `test_run`
header and one `test_result` record per test. The framework is started as a
program without a shell. Its machine-readable report is written to the state
directory, not to the project.

Tests that fail are a result with the status `ok`. In a line that other lines
follow they stop the program with `E_ASSERT`, as a failed `run` does; a line that
ends with its own `assert` decides itself. The same holds for `test.failed`,
`project.check` and `task`.

With `framework: auto` the framework is detected from the files of the
project in this order: `bun` (`bunfig.toml`, `bun.lock`, a `test` script that
runs `bun test`), `vitest`, `jest`, `npm` (a `test` script other than the
placeholder written by `npm init`), `pytest`, `go` (`go.mod`) and `cargo`
(`Cargo.toml`). A directory that holds `*.test.*` or `*.spec.*` files and no
other marker is run with `bun`. `command` replaces the command of the
framework; without `framework` its output is read as TAP and as lines marked
`(pass)`, `(fail)`, `(skip)` or `(todo)`.

`targets` and `filter` are translated to the options of the framework and
`bail` to its fail-fast option. A target that starts with `-` is rejected;
options of the framework are given through `command`. The `npm` framework is
recorded as `custom` in the `test_run`.

The identifier of a test is stable between runs: the file, the suite and the
name joined by `::`. A repeated identifier receives the suffix `#2`, `#3`.
The run is compared with the earlier runs of the same directory. The header
then carries `baseline` (the run with the most shared tests), `regressions`
(tests that passed and now fail) and `fixed` (tests that failed and now
pass), each only when it applies. With `slowest: n` the header carries
`slowest`, the `n` slowest tests as `id: <time>ms`.

`failures` limits how many failed tests keep their `message`, `stack`,
`stdout` and `stderr` in the output; `message_lines` cuts each of them to
that number of lines. The stored run keeps the complete texts. When more tests
failed or ended with an error than `failures`, the header carries `causes`:
the causes of all of them, the most frequent first, each as `{cause, count,
example}` where `cause` is the first line of the message of the first test with
it, `count` the number of tests and `example` the identifier of the first test.
Tests whose first lines differ only in numbers, paths and addresses have one
cause. At most 20 causes are listed; `causes_more` is the number left out.

With `coverage: true` the framework measures coverage: `--coverage` for bun,
vitest and jest, `pytest-cov` for pytest, `-coverprofile` for go and
`cargo llvm-cov` instead of `cargo test` for cargo. `coverage_file` names a
report that the tests produce themselves; it is read after the run and its
format (LCOV, Cobertura, Istanbul, Go, LLVM) is detected from its content.
The result is the `coverage` field of the `test_run`.

With `affected: true` a `cargo` project runs only the tests of the packages
that the changed files affect. The changed files are those that differ from
`HEAD`, or from the revision `affected_since`, and the untracked files. A file
belongs to the package with the longest directory that holds it; the affected
packages are the packages that own changed files and every package of the
workspace that depends on them, directly or not, through any kind of
dependency. Files of documentation (`*.md`) and `LICENSE*` are not counted. A
changed file outside every package (`Cargo.lock`, the manifest of the
workspace, `catalog/`, `docs/`) can be read by any test, so all the tests run.
All the tests also run when the framework is not `cargo`, when `command` or
`coverage` is given, when the project is not in a repository, when `cargo
metadata --no-deps --offline` fails and when no changed file can be read by a
test. The command is `cargo test -p <package>` for each affected package. The
header carries `selection`: `mode` (`affected` or `all`), `packages` (the
packages that ran), `skipped_packages` (the number of packages that did not
run) and, for `all`, `reason`: `framework_unsupported`, `not_a_repository`,
`outside_package:<path>`, `metadata_failed` or `no_changes`. A preview shows
the choice and the command and starts no test. An `affected_since` that is not
a revision fails with `E_INVALID_VALUE`.

With `cache: true` a stored run answers the call without starting the tests
when it passed for the same code and the same command: its `fingerprint`, its
directory, its command, its `targets` and its `filter` equal those of the
call. The answer is the header of the stored run with the field `reused_from`
(the identifier of that run) and its results, shaped by `failures` and
`message_lines`; nothing is stored again and the history of times does not
change. A run that did not pass, a run with `coverage`, a rerun of failed
tests, a run repeated more than once and a run whose fingerprint covers only
part of the files are never reused. The environment and the versions of the
tools are not part of the key, so `cache` is for tests that depend on the
tracked files only. Without a match the tests run as without `cache`. A
preview shows `reused_from` and starts nothing when a run fits.

With `repetitions: n` (from 1 to 100) the command runs `n` times, one run after
another, to find the tests whose results differ. `timeout` limits each run and
`wait` the whole call; when `wait` is over, the run in progress continues as a
job, and the job runs the repetitions that are left and stores the result. The
runs are stored as one run. Its results are the results of the repetitions
merged by the identifier of the test, each from the first run in which the test
did not pass (from the first run when it always passed); `status` is the status
of the first run that did not pass. The header carries `repetitions` (the
number of runs) and, when a test passed in some runs and did not pass in
others, `unstable`, a list of `{id, passed, failed}` with the numbers of runs,
and `flaky`, the number of such tests. `coverage: true` cannot be combined with
`repetitions` above 1 (`E_PARAM_CONFLICT`), and a call with `repetitions` above
1 never reuses a stored run with `cache`.

The `fingerprint` of the header is `sha256:` and the digest of the sorted list
of file paths and content hashes. In a git repository the files are the
tracked files and the changed untracked files; otherwise they are the files
found under the ignore rules of the directory. Names in `run.preimage_exclude`
are skipped. At most 20 000 files are covered.

When the run is still going after `wait`, it continues as a job and the
command returns the `job` record. The test run is stored when the job ends.

### Progress and estimated time

A long run shows what it has done without a call to `jobs` and without the raw
output. While the framework runs, the command reads its output and counts the
tests that ended. The count goes out as a progress event, at most once every
2 seconds and only when the share done moved by 5 percent or more (or, when the
share is not known, when the count changed). The MCP server forwards the event
as a progress notification whose message is one line:

```text
41/118 tests · 2 failed · elapsed 12s · est. 30s
```

The parts that cannot be determined are left out, so the first run of a
project reads `41 tests · elapsed 12s`. The counts come from the output that
the framework writes while it runs:

| Framework | Source of the counts |
|---|---|
| `cargo` | the result lines `test name ... ok`, `FAILED` and `ignored` of the test harness |
| `go` | the event stream of `go test -json`; a test with subtests counts its subtests, not itself |
| `custom`, `npm` | the Test Anything Protocol points of the shallowest level and the lines marked `(pass)`, `(fail)`, `(skip)` and `(todo)` |
| `bun`, `vitest`, `jest`, `pytest` | none: the framework writes its report when it ends, so the line holds the elapsed time and the estimate only |

No runner announces the number of all tests before it starts. The total is the
number of tests of the last run of the same key that passed, and it is left out
when the run has already ended more tests than that.

The estimate `est.` is the expected total duration of the run, taken from the
history of earlier runs: the median of the durations of the last 5 runs that
passed with the same key. The key is the command (`test.run`), the framework,
the project directory and the scope: the whole suite, or a hash of `targets`
and `filter`, or `rerun` for `test.failed`, or a hash of the command of
`command`. The first run of a key has no estimate. A run that did not pass is
not added to the history. The history is the file `verify/progress.json` in
the state directory. It holds names, durations in milliseconds and the number
of tests of the last run, at most 64 keys with 5 durations each, and never any
output; the key that was used least recently is dropped first.

The `job` record that the command returns when `wait` elapses carries the
progress: `progress` (`done`, `total`, `passed`, `failed`, `percent`,
`estimate`) and `progress_line`, the same line with the state in front:

```text
running · 41/118 tests · elapsed 12s · est. 30s
```

`jobs "<id>"` shows the line of a job that still runs, with the elapsed time
of that moment and the counts of the last progress event. A job that ended
has no `progress_line`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `path` | none | Project directory. |
| `framework` | `enum(auto\|bun\|vitest\|jest\|npm\|pytest\|go\|cargo)` | `auto` | Test framework; auto detects it from the project. |
| `targets` | `list<text>` | none | Test files, packages or identifiers to run. |
| `filter` | `text` | none | Only tests whose name matches this filter. |
| `bail` | `bool` | `false` | Stop at the first failing test. |
| `command` | `list<text>` | none | Test command run instead of the detected framework command. |
| `coverage` | `bool` | `false` | Collect code coverage and return it with the run. |
| `coverage_file` | `path` | none | Coverage report in LCOV, Cobertura or Go format produced by the tests; detected from the framework when omitted. |
| `affected` | `bool` | `false` | Run only the tests of the Cargo packages that the files changed in the repository affect, and of the packages that depend on them; all the tests run when the choice is not certain. |
| `affected_since` | `text` | HEAD, with the untracked files | Revision the changed files are counted from, with affected. |
| `repetitions` | `int` | `1` | Number of runs of the same command, from 1 to 100, one after another; the tests with different results in the runs are reported as unstable. |
| `cache` | `bool` | `false` | Return a stored run that passed for the same code and command instead of running the tests again; for tests that depend on the tracked files only. |
| `timeout` | `duration` | `30m` | Time limit of the test run. |
| `wait` | `duration` | `3s` | Time to wait before the run continues in the background as a job. |
| `slowest` | `int` | `0` | Number of slowest tests reported. |
| `failures` | `int` | `10` | Maximum number of failed tests reported in detail. |
| `message_lines` | `int` | `5` | Maximum number of message lines per failed test. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `test_run`, `test_result`, `job` |

The command takes no input. It produces a `test_run` header followed by
`test_result` records, or a `job` record when the run continues in the
background.

The status of the run is `passed`, `failed`, `error` (the framework did not
start or the code did not compile), `timed_out` or `no_tests`. When the run
ends with an error and no test results, a result with the identifier `(run)`
carries the end of the output. A test file that cannot be loaded and a Go
package that does not build are reported as results with the status `error`.

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `process` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `user_program` |
| Reversibility conditions | Files changed by the test programs are reversible when their previous content was preserved; effects outside the file system are irreversible. |

## Examples

Run the tests of the current project and show only the failed ones.

```nurt example
test.run |> filter status == "failed"
```

Run one file with the first failure stopping the run.

```nurt example
test.run framework: bun targets: ["src/sum.test.ts"] bail: true
```

Run a Go project with coverage and show the coverage of the run.

```nurt example
test.run framework: go coverage: true |> select coverage
```

Run the tests of the Cargo packages that the changed files affect and show
which packages ran.

```nurt example
test.run affected: true |> select id selection
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_TEST_NO_FRAMEWORK` | No framework was recognised. | Name the framework or give `command:`. |
| `E_EXTERNAL_MISSING` | The test program is not installed. | Install it or give `command:`. |
| `E_OUTPUT_PARSE` | The report or the output cannot be read. | Run with `command:` to see the output; the error carries the execution record. |
| `E_INVALID_VALUE` | A target looks like an option, `affected_since` is not a revision of the repository, or `repetitions` is not from 1 to 100. | Pass options through `command:`; name an existing revision; give a count from 1 to 100. |
| `E_PARAM_CONFLICT` | `coverage` is combined with `repetitions` above 1. | Measure the coverage in a run of its own. |

## Related

`test.failed`, `test.show`, `test.list`, `project.check`, `run`, `jobs`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
