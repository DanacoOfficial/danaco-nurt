<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/projects/nurt-guide.md -->
<!-- Responsibility:   Teaches an agent that knows a shell but not Danaco Nurt the language, before the project starts. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-31 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

LEARN DANACO NURT FIRST. You know a shell, but you do not know this tool. `./next {RUN}` gives the first goal only when you have gone through all the lessons and all the exercises; until then it lists what is missing. Take no shortcuts: what you do not learn here costs you calls in the project. Everything here happens in {RUN}-practice, a small project to play with (a library in Python with tests in a git repository, and a folder of data), with calls of the form `./step {RUN}-practice`. These calls do not count, so make as many as you need.

STEP 1, THE LESSONS. Read the complete help, one or two topics in a call, and really read the answers:
`help "syntax"`, `help "corrections"`, then the commands `help "read"`, `"write"`, `"edit"`, `"replace"`, `"run"`, `"undo"`, `"task"`, then the skills `help skill: "text-editing"`, `"trash-undo"`, `"running-programs"`, `"whole-tasks"`, `"documents"`, `"functions"`, `"large-results"`, `"session-context"`.

STEP 2, THE EXERCISES. Do each of them without an error; when one fails, read the message, find out why and repeat it:
- a whole project in one look: `find "." |> read`
- `write` of a file with a raw text; `edit` with several changes; `replace` in many files with `glob:`
- a program of Python inside the call; `assert` that stops the call
- `steps { ... }`, `each (...) as f { ... }`, `when ... { ... } otherwise { ... }`
- `history`, `undo N`, `undo N paths: [...]`, `undo to: N`, `session.mark "name"` with `undo since: "name"`, `redo`
- a program started with `run` that deletes and overwrites files, and then their return with `undo`
- `task "." goal: tested changes: r###"..."### commit: "..."`
- at the end one call with a whole task of at least twelve actions: read, change several files, add a test, run the tests, commit, check with `assert`, show the result. This is how you work in the project.

STEP 3, THE PROJECT: `./next {RUN}`.

What to remember:
1. One call holds a whole task: every action on its own line, tens of lines if needed. A line that fails stops the lines after it; the lines before it stay done, so go on from the failed line and do not repeat them.
2. A raw text ends at the first quote that is followed by its number of `#`. Code often holds `"#`, so ALWAYS write code and longer texts as r####"..."####, with four `#`.
3. Paths are relative to the project folder; give `cwd: "."` to `run`. The options of the call (`verbosity`, `limit`, `format`) do not belong in the program.
4. The way back is built in. EVERY change has a number in the log, also the changes that a program made which you started with `run`: changed, overwritten and deleted files, binary files and databases as well. You need no copies and no backups. The answer to a change shows its number (`undo 12`): keep the numbers in mind, and you need no call to look for them.
5. `undo 12` takes back operation 12 and keeps later work, `undo 12 paths: ["a.txt"]` only that file of it, `undo to: 12` returns to the state right after operation 12, `undo since: "mark"` to a mark. `undo file: "a.txt" since: 12` fails when the file did not change after 12. Later changes of the same file: add `on_conflict: merge`.
6. The first call of a project is `find "." |> read`: it shows every file with its content. Add to the same call everything else that you may need, for example the tables of a database with a program of Python.
7. Do not look at what you already know. The result of a change shows the change itself. Put the checks into the same call as the change, as `assert` or as a program of Python that ends with an error; nothing is lost when it stops, because every line can be undone.
8. When something depends on data that you have not seen, let a program of Python in the same call find it out and decide, instead of a call to look and a call to act.

The description of the tool, as every agent gets it:

{DESCRIPTION}

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
