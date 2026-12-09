---
command: verify
group: core
summary: Check a change with a pipeline and roll the change back when the check fails.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/verify.md -->
<!-- Responsibility:   Reference of the `verify` command: check a change with a pipeline and roll the change back when the check fails. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.9, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# verify

## Synopsis

```text
effect |> verify [<check>] [name: value]...
```

## Description

`verify` runs a check after a change and keeps the change only when the check
passes. It stands in two places: at the end of one pipeline, where it checks
that pipeline, and as the last statement of a `steps` block or of a script,
where it checks all the steps of the block as one transaction.

### One pipeline

`effect |> verify (<check>)` runs the pipeline `check` after the effect of the
program, with the `effect` records as its input, and reads its whole output.
When the check succeeds, the `effect` records pass on unchanged. When any stage
of the check fails, for example an `assert` inside it, the change is rolled
back from the trash and the program ends with `E_ROLLED_BACK`, which carries
the error of the check; when the rollback cannot restore every file, the error
is `E_ROLLBACK_FAILED` with the files concerned.

A program that the check runs and that does not succeed fails the check by
itself: an exit code other than 0, an end by a signal, the time limit, a stall
or a job that did not finish. `... |> verify (run ["pytest"])` is the same as
`... |> verify (run ["pytest"] |> assert exit_code: 0)`, and the error is the
`E_ASSERT` of the first such program, with its command, its exit code and the
end of its output. A check that has an `assert` of its own is judged by that
`assert`: `run [...] |> assert exit_code: 1` expects the program to fail.

The error of the check is passed on in `cause` whole, not shortened. A check
that runs a program and asserts its exit code (`run … |> assert exit_code: 0`)
thus gives the cause of the failure without a second call: the `cause` is the
`E_ASSERT` with `details.exec` (the command, the exit code, the errors of a
known tool such as `cargo` with `file:line:col`, the last lines of the output
and the file with the whole output). The text of the error writes the cause
below the line of `E_ROLLED_BACK`, for example:

```text
ERROR verify · E_ROLLED_BACK · stage 6 · the verification failed and the effect was rolled back
  cause E_ASSERT  stage 5a  expected exit code 0, found 101
    exec cargo: 3 errors, 1 warning
    exec error src/a.rs:12:5  E0308  mismatched types
    exec full /spool/j7-stderr.txt
```

The check usually runs a build or a test (`run … |> assert exit_code: 0`) or
reads the changed files again. It runs in stage `6`, after the stages that
read the records of the effect.

### Several steps in one transaction

A `verify` that is the last statement of a `steps` block checks the result of
every step before it. The block is one trash entry, as without `verify`: the
steps change any number of files with any of the changing commands (`edit`,
`write`, `replace`, `insert`, `rename`, `remove`, `move`, `copy`, `code.rename`
and the others), and they stand or fall together.

```text
steps {
    <step>
    <step>
    verify [<check>] [allow_incomplete: true]
}
```

A script, a program of several statements, that ends with a `verify` statement
is the same block: the statements after the leading `params` and `define`
statements are its steps, so that a script of several pipelines needs no
`steps` and no `script: true`. `verify` ends only a block or a script at the
top of the program; it is an error (`E_ARG`) in a block inside another
construct and in a block that has no step before it.

The whole block ends in one of three ways.

| Outcome | Files | Result |
|---|---|---|
| The check passes | all steps are kept | one record with the number of steps, files and changes, the digest of the check and `op`, the number of the one trash entry; `undo <op>` reverts every file of the block |
| A step fails | the steps already done are rolled back, the rest does not run | `E_ROLLED_BACK` whose `cause` is the error of the step, with `details.step` (the number of the step) and `details.command` |
| The check fails | every step is rolled back | `E_ROLLED_BACK` whose `cause` is the error of the check, with `details.diff` |

The `details.diff` of a rollback after a failed check holds `text`, the
difference of the changes that were rolled back as unified text and cut at the
end of a line within `budget_chars` (at most 3000 characters), `files`, the
number of files concerned, and `file`, the file in the state directory that
holds the whole difference when the text was cut. The agent reads from it what
the change was and does not rebuild it. `details.restored` lists the files that
the rollback restored.

A preview of the block plans every step, writes nothing, does not run the check
and returns one record that names the check that would run.

### The check

`check` is a program in parentheses, as in the form for one pipeline. When it
is not given, the check is `project.check` for the directory of every project
that holds a changed file, with `wait: forever`, because the result of a
background job has no field `passed`. The project of a file is the nearest
directory above it that has a project file: `Cargo.toml`, `go.mod`,
`package.json`, `tsconfig.json`, `pyproject.toml` or `pytest.ini`. The default
check runs the steps `build`, `lint` and `test`; `format` is left out, because
a formatter would rewrite files after the entry was committed and `undo` of the
entry would meet files that changed since.

The verdict of the default check has the states of `project.check`:

| State | Meaning | Result |
|---|---|---|
| `passed` | every step ran and none failed | the change stays |
| `failed` | a step failed or ended in an error | the change is rolled back; the cause lists the failed step, its first diagnostics as `file:line:column  code  message`, the failed tests, the file with the whole output and the program that runs the step again |
| `incomplete` | no step failed, but a step did not run: the tool is missing, the project has no test framework or the tests found no tests | the change is rolled back; the cause names each step with the reason and says what to do |

An `incomplete` check is not a pass. A step that the project does not have
(a `node` project without a `build` script, a step that no rule plans) is not
counted as missing. `allow_incomplete: true` accepts an incomplete check and
keeps the change; a failed check is never accepted.

When no project holds a changed file, a `verify` without `check` ends with
`E_MISSING_PARAM` before anything is changed, and the error carries a program
with the check to write. The steps are planned before they are applied to find
the files; when planning fails because a step needs the effect of an earlier
one, the check is chosen at the end of the run instead.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `check` | `pipeline` | none | Pipeline that checks the result of the change; project.check of the project of the changed files when omitted. |
| `allow_incomplete` | `bool` | `false` | Keep the change when the default check did not run every step. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `effect` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `check` |
| Effect | `read` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | A failed check rolls back the preceding change from the trash. |

## Examples

Replace a call and keep the change only when the project still builds:

```nurt example
search /oldName\(/ "/home/user/project/src" |> replace "newName(" |> verify (run ["go", "build", "./..."] cwd: "/home/user/project" |> assert exit_code: 0)
```

Roll a write back when the file no longer contains a required key:

```nurt example
write "/home/user/project/config.toml" text: "name = 1" mode: overwrite |> verify (lines "/home/user/project/config.toml" |> assert contains: "version")
```

Keep a version change only when the tests pass:

```nurt example
write "/home/user/project/VERSION" text: "1.4.0" mode: overwrite |> verify (run ["make", "test"] cwd: "/home/user/project" |> assert exit_code: 0)
```

Change two source files and the version in one transaction and keep all three
only when the project check of their project passes. One `undo` with the number
of the entry reverts the three files:

```nurt example
steps {
    replace /oldName\(/ "newName(" in: ["/home/user/app/src/main.go", "/home/user/app/src/util.go"]
    write "/home/user/app/VERSION" text: "1.4.0" mode: overwrite
    verify
}
```

Check the block with a program of its own:

```nurt example
steps {
    write "/home/user/app/a.txt" text: "alpha" mode: overwrite
    write "/home/user/app/b.txt" text: "beta" mode: overwrite
    verify (run ["make", "test"] cwd: "/home/user/app" |> assert exit_code: 0)
}
```

End a script with `verify`, and accept a check that could not run every step:

```nurt example
write "/home/user/app/a.txt" text: "alpha" mode: overwrite
write "/home/user/app/b.txt" text: "beta" mode: overwrite
verify allow_incomplete: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_ROLLED_BACK` | the check failed, or a step of a block failed, and the change was rolled back; the cause holds the whole error of the check or of the step, for a failed run with `details.exec`, for a block with `details.diff` and `details.step` | fix the change or the check (the listed errors, the difference) and run the program again |
| `E_ROLLBACK_FAILED` | the rollback could not restore every file; the files are listed | restore the listed files with `undo` or by hand |
| `E_MISSING_PARAM` | no check was given and no project holds a changed file; nothing was changed | write the check in parentheses after `verify`, for example `project.check "<directory>" wait: forever` with an `assert all: passed` |
| `E_ARG` | `verify` ends a block that has no step, or a block inside another construct | put `verify` last in a `steps` block or a script at the top of the program |
| `E_TYPE` | `check` is not a pipeline | enclose the check pipeline in parentheses |

## Related

`assert`, `project.check`, `undo`, `history`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
