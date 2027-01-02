---
name: running-programs
description: Running external programs, waiting for them, reading their output and recording their changes.
commands: [run, jobs, stop, retry, assert, sleep, project.check]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/running-programs.md -->
<!-- Responsibility:   Guide: running external programs, waiting for them, reading their output and recording their changes. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# running-programs

## Starting a program

`run` starts a program without a shell. The first argument is a list: the program followed by its arguments, so no quoting rules of a shell apply. `cwd` sets the working directory, `env` adds variables and `inherit_env: none` starts the program with an empty environment. A program that does not exist fails with `E_PROGRAM_NOT_FOUND`.

```nurt
run ["go", "test", "./..."] cwd: "/srv/app" |> assert exit_code: 0
```

## Waiting, limits and background jobs

By default `run` waits for the program. `timeout` stops a program that runs longer, and `idle_timeout` stops a program that writes nothing for the given time. With `background: true` the call returns a job at once, and `jobs` reads its state, output or result later. `stop` ends a job and `retry` runs it again with the same directory and environment.

```nurt
run ["make", "all"] cwd: "/srv/app" background: true
jobs state: running
```

## Output

`show` selects what the result contains: `stdout`, `stderr`, `both`, `errors`, `summary` or `none`. `head` and `tail` keep the first or last lines, `filter` keeps the lines that match a pattern and `dedupe` collapses consecutive identical lines (`identical`, the default); `dedupe: numbers` also collapses lines that differ only in numbers and keeps the first and the last line of each group. Without `head` and `tail` every line is kept, and the budget of the response (`output.budget_chars`, 4000 characters by default) is the only limit of the text; the record keeps at most `max_bytes` bytes of all streams together (1048576 by default, `0` is no limit) and a line longer than 4000 characters is cut. `show: summary` returns the last 5 lines of each stream and the field `digest`; after a failure of `cargo` or `pytest` the field `diagnostics` lists the first errors with file and line, and the first line of a response that leaves lines out ends with the hint "more: next": `next` returns the lines left out from the output file without running the program again. The `exec` record carries `exit_code`, `signal` and `timed_out`.

```nurt
run ["npm", "run", "build"] cwd: "/srv/app" show: errors tail: 40
```

## Long calls of an agent

`nurt serve` (the server of the libraries and of the Nurt tool of Danaco Code CLI) and `nurt mcp` do not hold a call of an agent longer than 3.5 s; a preview and a cancelled call are waited for. A call that has not ended by then, a `run` with a pipe or a redirection, a `steps` block or a `verify` as well, answers at once with the status `running` and the identifier of the call (`c1`), and goes on in the background. A plain `run` becomes a job (`j3`) after its `wait` (3 s by default) and is followed the same way. The result of the call or of the job comes once with the next answer of the same session, before the result of that answer:

```text
finished in the background: c1 · 41.2s · run ["cargo", "test"] cwd: "/srv/app" show: errors
  OK run · exit_code 0 · 41.2s
OK read · matched 1
```

The agent therefore goes on with other work and does not poll `jobs`; the JSON report carries the same result in `background`. Only the answer given to the client carries such results, so the result of a call that itself went on in the background never holds another one. The results are kept in the memory of the server: a server that ends loses those not yet given.

## Exit codes

A program that exits with a non-zero code in the last or only line of a program is not an error of `run`: the code is a field of the result. In a line that other lines follow it stops the program, unless the line ends with `|> assert exit_code: ..` or a later line reads `exit_code`. `assert exit_code: 0` turns an unexpected code into `E_ASSERT`, and `E_TIMEOUT` reports a program stopped by its limit.

## A chain of dependent tasks

A goal made of dependent steps (build, then test, then the first cause of a failure) is one command that runs in the background and returns one result; the steps after a failed step do not run.

`project.check` is the chain of a project. It formats, builds, lints and tests in this order and stops at the first failed step (`stop_on: first_failure`, the default). The result is one `check_run` verdict: the outcome of every step, the first diagnostics of the failed step with file, line and message, the program that repeats that step (`rerun`) and, in `not_run`, the steps that did not run with the reason (`tool_missing`, `no_framework`, `after_failure`). `commands` replaces a step with a command of the call. When the steps do not end within `wait` (120 s by default), the rest of the check continues as one background job: the MCP server announces its end with the notification of the job (`mcp.notify_jobs`), and `jobs "<id>" view: result` returns the same verdict.

```nurt
project.check path: "/srv/app" steps: [build, test]
```

## A chain of any programs

`steps` is the chain of any programs. It runs the steps in order and stops at the first step that fails; the earlier changes of the files are undone and the error names the failed step and carries the command, the exit code, the first errors that a known tool wrote (`diagnostics`) and the last lines of the output. A program of several lines also stops at the first pipeline that fails and names the pipelines that did not run.

```nurt
steps {
  run ["cargo", "build"] cwd: "/srv/app" |> assert exit_code: 0
  run ["cargo", "test"] cwd: "/srv/app" |> assert exit_code: 0
}
```

## Detecting changes

Files that a program changes are detected only in the paths named by `watch`; the default is the working directory of the program. `track_changes` selects `scan`, `events`, `auto` or `none`. A change made by a program is recorded in the trash, and when its previous state could not be kept it is marked irreversible.

```nurt
run ["./build.sh"] cwd: "/srv/app" watch: ["/srv/app/dist"] track_changes: scan
```

## The processes that wrote the files

`watch` observes directories: the change tracker compares the watched directories before and after the program. When the call may use the system facility for it, the tracker also learns which process wrote each file, and leaves out a change that only processes outside the process tree of the program wrote. The facility is fanotify on Linux (the capability `CAP_SYS_ADMIN`), an event trace of the file and process providers on Windows (administrator rights) and `fs_usage` on macOS (root). A write by a process that cannot be recognised stays attributed to the program. Without the rights, no process is attributed: a file that another process changes in a watched directory while the program runs, for example a build started elsewhere, is reported as a change of the run, and the note `detection_scope` says so. Only a change that the trash records with an operation committed while the program ran, of another session or of another call of the same session, is left out and counted in `other_sessions`.

## Directories shared with other processes

In the temporary directory of the system, and in a directory that every account may write to, a change that nothing gives to the program is left out of the list and of the log. When the system does not name the writer of a file (see the section above), the automatic detection does not scan such a directory at all, because the result could not be used; the paths that the call names in `watch` or in its command are still tracked. Give the program a directory of its own in `cwd` to have its changes recorded. When the watched directory is shared (the temporary directory of the system or a directory in which other sessions changed files), the report carries `changes_scope: shared` and the note `detection_scope`; narrow `watch` to the directory that the program changes.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
