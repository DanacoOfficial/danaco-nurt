---
command: task
group: verify
summary: Carry a whole task of a project in one call: the changes, the plan, the steps, the repairs, the final check and the commit, and return one short result.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/task.md -->
<!-- Responsibility:   Documents the command task: its parameters, the flow of a whole task and the record task_run that it returns. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-31 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# task

## Synopsis

```text
task [<path>] [name: value]...
```

## Description

Carries a whole task of a project with one call. An agent that changes code
no longer installs the dependencies, builds, tests, reads the error, repairs,
repeats, looks at `git status` and `git diff`, adds the files and commits as
separate calls: it starts the task and reads one short result.

The survey visits at most 50000 directories, without those of installed
dependencies and of build output. In a larger project the result names in
`unread` the first directory that was not read: the parts from there on are
missing from the steps, and every test of the parts that were read runs.

The task runs in this order.

1. **Survey.** The command reads the project from its files and remembers the
   state of the repository: the commit it is at and the files that are already
   changed, so that the changes of the user are told from the changes of the
   task.
2. **Changes.** The program in `changes` runs first and belongs to the same
   task. It is a program of the language, so every change in it is an operation
   of the log with the guards of its own command.
3. **Plan.** The steps that bring the project to the `goal` are chosen from what
   Nurt knows about the project. For the goal `tested` the tests are those that
   the files changed by the task can affect; when the effect is not limited, all
   the tests run, and the result says why. That is also the case for a part with
   more than 20000 source files.
4. **Steps.** The steps run in order. A failed step is diagnosed. A repair that
   is known to be safe (a repair that stays inside the project, can be taken back
   and does not change what the code means or weaken a check) is applied, and the
   step runs again. The same repair is never applied twice in a task, and a step
   that fails in the same way after a repair ends the loop. A repair that the
   caller must decide is not applied: it is returned as a ready program.
5. **Final check.** After a repair, the steps whose result it could change run
   again. The task reports success only when the last run of every step
   succeeded and every check of `until` is true. A step that was skipped is not a
   step that succeeded.
6. **Commit or failure.** With `commit`, the files of the task are committed when
   the goal is reached. Without success the result gives the cause and the next
   command, and with `on_failure: undo` the changes of the task are taken back.

The commit holds only the changes of this task. A file that was already changed
before the task and that the task changed again is not committed, because the
earlier change of the user cannot be told from the change of the task inside
one file; the result names such a file and the commit is not made.

The repairs and the steps run with the same locks, rights and approvals as the
commands that make them. The command approves nothing on behalf of the user.

When the task does not end within `wait`, the call answers with a `task_run`
whose `state` is `running`, and the task goes on in the background in the same
process. When it ends, its result is written to a file of the state directory
under `background/`, together with the session, and the next answer of the
session, whichever process serves it, gives the complete result once, before
its own result, without a question about the state. A call that was cancelled
stops the task. A process that ends while the task runs stops it, and the task
is not resumed.

The call answers before its own time limit: the waiting time is shortened to end
two seconds before the limit of the call. The command line ends with its call,
so it waits until the task ends and does not leave it in the background. `wait: forever` waits until the task
ends or until the limit of the call.

`preview: true` shows the plan, the steps and the program of the changes, and
changes nothing.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `path` | none | Project directory. |
| `goal` | `enum(installed\|built\|tested\|checked)` | `tested` | State to reach: installed (the dependencies), built (the project builds), tested (the tests that the changes can affect pass), checked (format, build, lint and every test pass). |
| `changes` | `text` | none | Program of the language that makes the changes; it runs first and belongs to the same task. |
| `commit` | `text` | none | Message of the commit, made only when the goal is reached and only from the changes of this task, not from earlier changes of the user. |
| `until` | `list<text>` | none | Further checks, each a program of the language that ends with success or fails an assertion, for example a find followed by assert count: 1; every one must succeed at the end. |
| `rounds` | `int` | `5` | Largest number of repairs applied in the task. |
| `timeout` | `duration` | `30m` | Time limit of each step. |
| `wait` | `duration \| enum(forever)` | `120s` | Time to wait before the task goes on in the background; the answer then says that it runs, and the result comes in full with the next answer of the session, also after the process ended; forever waits until the task ends. |
| `on_failure` | `enum(keep\|undo)` | `keep` | keep leaves the changes of the task in place when the goal is not reached; undo takes them back and lists what could not be taken back. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `task_run` |

The command takes no input. It produces one `task_run` record; its `state` is
`running` when the task continues in the background.

`task_run` holds `reached`, the `state` (`reached`, `failed`, `undone`,
`planned` or `running`), the `goal`, the `steps` in one line, the number of
`rounds`, the applied `remedies`, the `files` that the task changed with the
lines added and removed, and the `commit`. For a task that did not reach the
goal it holds `failure` (the step, the cause in one sentence, the file and the
line, and the lines of the output that show the cause), `decisions` (the
repairs that the caller decides, each with its program), `next` (one ready
command) and `not_undone` (what `on_failure: undo` could not take back, with the
reason). `unread` names the first directory that the survey did not read. The
complete output of the steps is never in the record: `output_files`
names the files that hold it, and `undo` is the one command that takes back
every change of the task. The text form of a task that reached its goal is
under 1500 characters.

```text
OK task reached  tested  /home/user/app  42.1s
install ok · build ok · test ok 118 passed
remedies: install-lockfile
files: src/a.ts +4 -1 · src/b.ts +2 -0
commit: 3f9a1c2 fix: keep the order of rows
undo: undo 57 && undo 55
```

```text
ERROR task failed  tested  /home/user/app  9.4s
install ok · build ok · test failed
failed at test: an assertion of the test failed  src/a.test.ts:18
  expected 3 but got 2
decision: update-snapshot  rewrite the snapshot  run ["npm", "test", "--", "-u"] cwd: "/home/user/app"
full: /state/task/tk-3-1.txt
next: run ["npm", "test", "--", "-u"] cwd: "/home/user/app"
```

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `process` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `user_program` |
| Reversibility conditions | The changes of the task and the files written by its steps are reversible when their previous content was preserved; the result names the one command that undoes every operation of the task, the commit included; effects outside the file system are irreversible. |

## Examples

Bring the project to a state in which everything passes.

```nurt example
task "/home/user/app" goal: checked
```

Change a file, run the tests that the change can affect and commit when they pass.

```nurt example
task "/home/user/app" goal: tested changes: r#"replace /oldName/ "newName" in: ["/home/user/app/src/main.go"]"# commit: "refactor: rename oldName to newName"
```

Show the plan without running anything.

```nurt example
task "/home/user/app" goal: built preview: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_UNSUPPORTED` | This build has no knowledge of projects, or the directory holds no project that Nurt knows. | Use `project.check` with `commands:`. |
| `E_MISSING_PARAM` | Neither `path` nor `base` names the project. | Give `path`. |
| `E_UNKNOWN_VALUE` | A value of `goal` or `on_failure` is unknown. | Use a value from the table of parameters. |
| `E_INVALID_VALUE` | `rounds` is out of the range from 0 to 50. | Give a number in the range. |

## Related

`project.check`, `test.run`, `git.commit`, `undo`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
