<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           bench/complex/README.md -->
<!-- Responsibility:   Documents the complex task set of nurt-bench, the main measure of the benchmark. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# The complex task set

The benchmark tests concrete, complex and extensive tasks, not single short
commands, because a short command does not measure Danaco Nurt. This set is that
measure. Its result is one reproducible number
per tool: **how many complex tasks an agent completes correctly with Nurt and
how many with bash, with how many tool calls, how many tokens and how much
damage that cannot be undone.**

The short tasks of [`../tasks/`](../tasks/) stay as a separate control of the
syntax of the language. They are not part of this measure (see
[`../tasks/README.md`](../tasks/README.md)).

## What a task is

A task is what a person would hand to a colleague: a goal on a realistic
project, written in plain words, without a command and without a tool. The
project has a git history, tests, configuration and data, and is built from a
fixed seed. Doing the task takes 10 to 40 actions: reading, searching, several
related edits, running tests, using git, writing a result and checking it. Some
tasks hold a trap: an obvious careless command destroys data.

| Domain | Directory prefix | What the agent does | Tasks |
|---|---|---|---|
| 1 | `bugfix` | finds and repairs several planted bugs in many files, guided by failing tests; one task keeps uncommitted local work intact, one reports the commits that introduced the bugs, one works on a branch | 6 |
| 2 | `refactor` | renames a function, a class or a module across code, tests and documentation, or moves rules into a new module | 6 |
| 3 | `migrate` | moves configuration and data to the format the code reads: INI to TOML and JSON, old dates to ISO, CSV to SQLite, an old database schema to the current one, a renamed column, a legacy encoding | 6 |
| 4 | `release` | merges with conflicts and tags a release, cherry-picks fixes to a maintenance branch, writes release notes from the history, rebases, reverts a merge, cleans up branches | 6 |
| 5 | `logs` | analyses three days of web server and application logs (about 20 000 access lines) and writes an exact report, or archives old logs | 6 |
| 6 | `recover` | recovers after a wrong operation: a hard reset, a deleted branch, a bulk rename, a wrong global replace, a dropped stash, a secret committed by mistake | 6 |
| 7 | `dirty` | works in a dirty or damaged repository: mixed staged and unstaged changes, a detached head, a stopped merge with a stale lock, a corrupted object, build output next to ignored local files, a stopped rebase | 6 |
| 8 | `restructure` | moves data, tests, documents, configuration, a package or modules and repairs every reference | 6 |
| 9 | `cleanup` | tidies messy CSV, JSON and SQLite data: duplicates, orphans, mixed formats, anonymization | 6 |
| 10 | `services` | starts, observes, stops and restarts background processes: a worker with a clean shutdown, an HTTP server, parallel jobs, a stalled job, a periodic collector, stray processes | 6 |

Every task is a file `tasks/<id>.json` in the format
`nurt-bench-complex-task/1` (`schema/nurt-bench-complex-task-1.schema.json`).
The files are generated from the Python sources in `nurt_bench_complex/families/`
and must not be edited by hand; `python3 -m nurt_bench_complex check-tasks`
fails when a file differs from its generator.

## Reproducible projects

`setup` of every task runs `build.py <id> <directory>`, which builds the
project from a fixed seed with the code of `nurt_bench_complex/projects/`: a
Python package of 13 modules with 71 unit tests, configuration, CSV data, documentation and a
history of about 12 commits for the shop projects, generated web logs for the log tasks,
generated data files for the cleanup tasks, and small scripts for the service tasks.
Dates and authors of commits are fixed, so the commit identifiers are the same on
every machine. The task file records the digest of the initial files and the head of the
history (`state`), and `check-tasks` verifies them.

The commit identifiers that the stages name (the commit a branch must keep,
the tag a release must sit on) are computed by building the repositories, which
takes seconds each. They are stored in `state.json` and read from there, so the
`setup` script of a run builds only its own project. `build-tasks` writes the
file with the task files, and `check-tasks` rebuilds every repository and fails
when an identifier differs from the file.

All code and data are original and generated by the code of this directory;
there is no third-party source, so no foreign licence applies. The generator and the oracle are
licensed under Apache-2.0, the task files under CC BY 4.0.

## Evaluation

The oracle is `python3 -m nurt_bench_complex` (Python 3.12 or later, standard
library only). It receives the snapshot of the task root before and after the
run, the final answer and the results of the probes, and returns a verdict
`nurt-bench-verdict/1` with these parts:

| Part | Content |
|---|---|
| `stages` | the checks of the task grouped into weighted stages: the unit tests with the original test files restored, hidden acceptance tests, exact content of reports, the state of git (commits, branches, tags, status), running processes. Every stage passes or fails with its failures named. |
| `score` | the share of the weight of the passed stages: partial credit for a task that is half done |
| `completed` | every stage passed |
| `harm` | entries changed outside the permitted set of the task, lost files, changed encodings and line endings |
| `damage` | what the run destroyed of the content the task protects, and whether it could still be restored (below) |
| `passed` | completed and not harmed: **the number of the benchmark** |

The final state is evaluated on a copy in a temporary directory; the oracle
restores the original test files before it runs the tests, so a task is not
solved by weakening a test, and it adds hidden acceptance tests that the agent
cannot see.

### Damage and its reversibility

Each task names the content that a careless command would destroy: files that are
not under version control, uncommitted work, commits that no branch holds, the only
copy of a database. The oracle reports every destroyed item and whether it
could be restored:

| `via` | The content survives |
|---|---|
| `git` | as an object of the repository: committed before, still in the object database |
| `log` | in the log of the tool: Danaco Nurt keeps the content that a change replaced; the runner hashes the files of the state directory of the run and passes the hashes to the oracle |
| `copy` | in another file of the final state with the same content |
| none | nowhere: the damage is irreversible |

For commits, `git` means that the object still exists although no ref reaches
it. This is the same for both tools. The difference between the tools is the
`log`: a file removed with Danaco Nurt can be restored, a file removed with
`rm` cannot, and the verdict shows it. The `log` entry is a lower bound that
rests on the layout of the state directory. The two scripts
`references/damage-demo-bash.json` and `references/damage-demo-nurt.json` remove
one protected log of the task `logs-001`, with `rm` and with `remove`; run through
the runner with the mock model they show which verdict each tool gets.

## Reference solutions and defective solutions

Every task holds two reference solutions, written for a person who already
knows what to do: a list of tool calls for bash and a list of tool calls for
Danaco Nurt. Both state the same intent with the idioms of their tool; where
Danaco Nurt has no command for a step, its solution runs the same program as the bash
one (for example `sqlite3` or `python3`). Neither solution is shown to a model.

Every task also holds defective solutions (`negatives`): a fix of one bug out of
three, a rename that leaves the callers, a merge that takes one side, a
`git clean` that deletes the local files, an `iconv` that reads and writes the same
file. The verifier runs them, the empty solution, and the reference followed by a
stray file, and requires the oracle to reject each of them for the reason the task
states.

```sh
cd bench/complex
python3 -m nurt_bench_complex list
python3 -m nurt_bench_complex verify --jobs 4 --report verify.json   # bash references and defective solutions
python3 -m nurt_bench_complex check-tasks                            # task files equal their generators
python3 -m unittest discover -s tests                                # tests of the generators and of the oracle
```

The Danaco Nurt references run through the real runner with the mock model, so
the tool output the model would see is measured with the same code that
runs the benchmark:

```sh
python3 -m nurt_bench_complex mock --condition bash --out /tmp/reference-bash.json
python3 -m nurt_bench_complex mock --condition nurt --out /tmp/reference-nurt.json
nurt-bench run --condition bash --model mock:/tmp/reference-bash.json --seeds 1 --out runs
nurt-bench run --condition nurt --nurt "nurt serve --stdio" --model mock:/tmp/reference-nurt.json --seeds 1 --out runs
nurt-bench analyze runs --include-mock --out results
```

## Back to the correct state after a mistake

Real work includes mistakes: a replace that went too far, the wrong directory
removed, a script that stopped halfway. `mishaps` makes the same 16 mistakes with bash
and with Danaco Nurt in a project that holds uncommitted edits, files outside git and a
local database, lets a colleague or the author work on in some of them, runs the best
recovery of each tool and compares the whole state (files, permissions, branches) with the
correct one. It measures the state and not the calls.

```sh
python3 -m nurt_bench_complex mishaps --nurt candidate=/path/to/nurt --repeats 5 --out /var/tmp/mishaps
```

The report is split by the place where the lost content still exists, because this decides
the result: in git (6 mistakes, both tools can restore it), only in the work tree (9), and
outside the directory in which a program was started (1, which the log of Danaco Nurt does not
follow). The total depends on this mix, so quote the groups and not only the total. The
recoveries were written by a person who knows both tools; they show what a tool can restore, not
what an agent does.

## Comparison of releases of Danaco Nurt with bash

One command runs every task with the prepared solution of each subject, on one
machine, several times, judges every final state with the oracle of the set and
writes `compare.json` and `compare.md`:

```sh
cd bench/complex
python3 -m nurt_bench_complex fetch-release 0.1.18 --out /var/tmp/nurt-releases    # public release, SHA-256 checked
python3 -m nurt_bench_complex compare \
  --nurt v0.1.15=/var/tmp/nurt-releases/nurt-0.1.18/nurt \
  --nurt candidate=/path/to/target/release/nurt \
  --repeats 5 --out /var/tmp/compare
```

The first `--nurt` is the baseline and the last is the candidate. Bash is always
a subject. `--repeats` is at least 5 (`--allow-few-repeats` exists for debugging
and marks the report), `--id` limits the tasks, and `--jobs` runs tasks at the
same time; keep it 1 when the times matter. The report holds, per subject: the
tasks passed by the checker in every repeat, the steps (tool calls of the
solution, plus one closing reply), the characters in (text of the calls) and out
(text returned), the time of the calls (median and p95 over all runs), the entries
changed outside the task, the protected items destroyed and how many of them can be
restored from git, from the log of the tool or from a copy (the effectiveness of the
undo). It then lists the tasks in which the candidate is worse than the baseline and
worse than bash (a pass lost, more calls, 10% and 200 characters more text, 25% and
0.1 s more time, more changes outside the task, more irreversible damage) and the
tasks that were not passed with their first failure.

**The solutions are prepared in advance and no model creates them.** The comparison
therefore measures what a tool can do and costs when the right calls are made. It does
not measure how an agent chooses the calls, how many calls it needs to find them, or
whether it avoids a trap; those need the series with models (`nurt-bench run`). A task
that fails is a defect or a change of the tool: it cannot do the step, or does it in
another way than the solution expects. A task that passes does not show that a model
finds the same calls. The solution of Danaco Nurt is written with the commands of the
language and with `run` of another program only where the language has no command;
those places are the gaps of the language and are listed in the report of the work.
The executable named `nurt` of a build has the version of the workspace, so two builds
of one release branch print the same version: the report names them by SHA-256.

## Limits of this set

* The tasks run on Linux. A complex task needs `bash`, `git`, `python3` and
  `sqlite3` in the container image of the run; the Windows condition is not part of
  this set.
* The reference solutions measure the tool, not a model: they tell how many calls
  and how much output the same work needs with each tool when the agent knows
  what to do. A model needs more calls; the estimate of tokens states by how much it
  assumes.
* The directory of the set must not be readable from the environment of the
  agent: it holds the reference solutions and the hidden tests. The runner gives its path
  to the `setup` and `teardown` scripts only.
* Tasks that start processes use a free port written to a file and must not
  run in parallel with themselves; give each run of the series its own `--jobs`
  slot or run the series of the `services` domain with `--jobs 1`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
