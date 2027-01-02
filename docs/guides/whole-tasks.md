---
name: whole-tasks
description: Carrying a whole task of a project in one call with task: the changes, the steps, the repairs, the final check and the commit.
commands: [task, project.check, git.commit, undo]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/whole-tasks.md -->
<!-- Responsibility:   Guide: carrying a whole task of a project in one call with task and reading its short result. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-31 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# whole-tasks

## One call instead of ten

After a change of code an agent used to install the dependencies, build, test, read the error, repair, repeat, look at `git status` and `git diff`, add the files and commit, each as a call of its own. `task` does all of it in one call and returns one short result. The agent starts the task and reads the result; Nurt carries out everything in between.

```nurt
task "/home/user/app" goal: checked
```

The goal is the state that the project must reach: `installed`, `built`, `tested` (the default) or `checked`. For `tested` Nurt runs the tests that the changed files can affect, and when it cannot tell which, every test; the result says which of the two it was.

## Changes and commit in the same task

`changes` is a program of the language that runs first and belongs to the task. `commit` is the message of a commit that is made only when the goal is reached.

```nurt
task "/home/user/app" goal: tested changes: r#"replace /oldName/ "newName" in: ["/home/user/app/src/main.go"]"# commit: "refactor: rename oldName to newName"
```

The commit holds only the files that the task changed. A file that was already changed before the task and that the task changed again is not committed, because the two changes cannot be told apart in one file; the result names the file. The commit is also refused when the index holds a file that is not one of the files of the task.

## Repairs

A step that fails is diagnosed. A repair that is known to be safe is applied and the step runs again: it stays inside the project, can be taken back and does not change what the code means or weaken a check. The same repair is not applied twice in a task, a failure that comes back unchanged after a repair ends the loop, and `rounds` limits the number of repairs. A repair that the caller must decide, for example the rewriting of a snapshot, is never applied: it comes back as a ready program in `decisions`, and `next` holds the first of them.

After a repair the steps that it could have changed run again, and the task reports success only when the last run of every step succeeded. A step that did not run is not a success.

## When the goal is not reached

The result says which step failed, why, in which file and line, and which lines of the output show it. The complete output is in the files that `output_files` names. `on_failure: undo` takes the operations of the task back, newest first, and lists what could not be taken back.

```text
ERROR task failed  tested  /home/user/app  9.4s
install ok · build ok · test failed
failed at test: an assertion of the test failed  src/a.test.ts:18
  expected 3 but got 2
decision: update-snapshot  rewrite the snapshot  run ["npm", "test", "--", "-u"] cwd: "/home/user/app"
full: /state/task/tk-3-1.txt
next: run ["npm", "test", "--", "-u"] cwd: "/home/user/app"
```

## Long tasks

When the task does not end within `wait`, the answer says that it runs and the task goes on in the background. Its complete result is written to a file of the state directory and given once by the next answer of the session, whichever process serves it; the agent does not ask for the state. A process that ends while the task runs stops it.

## Undoing

Every change of the task is an operation of the log: the program of the changes, the formatters and the repairs, and the commit. The line `undo` of the result is the one command that takes all of them back, for example `undo 57 && undo 55`; `undo` of one number takes back one of them.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
