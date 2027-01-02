<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/report.md -->
<!-- Responsibility:   Documents Effect report and request envelope. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Effect report and request envelope

| Format | Schema | Rust types |
|---|---|---|
| `nurt-report/1`, the effect report of one program | `schemas/nurt-report-1.schema.json` | `nurt_contracts::report` |
| `nurt-request/1`, the request envelope | `schemas/nurt-request-1.schema.json` | `nurt_contracts::envelope::Request` |
| `nurt-response/1`, the response to a request | `$defs/response` of the request schema | `nurt_contracts::envelope::Response` |

All three are JSON documents in UTF-8; CBOR is an equivalent encoding. Each
carries a version `"nurt": "MAJOR.MINOR"`, currently `"1.0"`. Within major
version 1 the formats only gain optional fields and new values of the code
enumerations; a reader ignores report fields it does not know. The product
name never appears in the output of a program.

## 1. Principles of the report

1. The report shows the effect, not the fact that something ran: targets,
   changed and deleted files with their number and total size, sizes and
   hashes before and after, a sample of differences, a summary of bulk
   operations, and unusual effects.
2. The report carries the operation number `op` and nothing else about the
   trash. No field, flag or sentence of the report states whether, how or
   until when an operation can be undone; there is no trash state and no
   expiry. The first line of the text names the number as `undo <op>`, the
   operand of the command `undo`, and says no more. The state of trash
   entries is shown only by an explicit `history` query. The report of `undo`
   and `redo` is an ordinary effect report.
3. `irreversible` is present only when an effect is irreversible. Its absence
   carries no information about undo.
4. `notable` describes unusual effects. It never blocks anything; policy
   belongs to the caller.
5. Lists are omitted when empty and optional fields when absent, so that the
   report of an ordinary effect stays short.

## 2. Report fields

| Field | Type | Meaning |
|---|---|---|
| `nurt` | text, required | format version `1.<minor>` |
| `status` | code, required | outcome, section 3 |
| `verdict` | `OK`, `ERROR`, `DECISION` | the verdict of the result, section 4.1; set when the report is reduced for a response, absent in a report as the executor builds it |
| `kind` | text, required | the changing command, or the source command of a reading program (`replace`, `remove`, `run`, `find`); `request` for envelope errors detected before any program is known |
| `op` | integer from 1 | trash entry of the operation; absent for reading programs, previews and changing programs without targets |
| `ran` | text | canonical text of the program that ran; present only when corrections were applied or another program ran in place of the written text: the reading of a sentence, an accepted candidate or a filled parameter |
| `elevated` | `true` | present only when the operation ran with elevated rights |
| `backend` | `self`, `broker`, `sudo`, `doas`, `run0` | elevation backend that ran the operation; present only with `elevated` |
| `as_user` | text | account the operation ran as, when the call gave `as_user` |
| `elevation_reason` | `permission_denied`, `elevated_entry`, `elevated_layer` | why the operation was elevated without being asked to: `privilege: auto` repeated the stage after a denial, `undo` or `redo` of an elevated entry was sent to a backend, or a call on a layer of an elevated run (`sandbox.show`, `sandbox.changes`, `sandbox.commit`, `sandbox.discard`, `run … sandbox: "sb<N>"`) was sent to the backend of the layer |
| `verified` | `true` | present only when a `verify` ran after the effect and passed; the first line of the result says `verified` |
| `ast_hash` | `sha256:<64 hex>` | hash of the syntax tree, see `syntax-tree.md` |
| `result_file` | path | file holding the full result (UTF-8) when the result was written to a file (`save_to` or `output.results_dir`) |
| `corrections` | list | corrections applied to the program text: `id`, `rule` (`L`, `T`, `V`, `B` or `P` and two digits), `class` (`C`, `S`, `F`, `P`), `at` (`line`, `column`, `length`), `from`, `to`, `kind`, `alternatives` |
| `targets` | object | `count` (required), `files`, `directories`, `bytes`, `listed` (number of entries of `changes` on this page) |
| `summary` | object | `files_created`, `files_modified`, `files_deleted`, `files_renamed`, `directories_created`, `directories_deleted`, `replacements`, `lines_added`, `lines_removed`, `bytes_before`, `bytes_after`, `bytes_freed`, `lsp_edits`, `syntax_edits` (the edits that each engine of `code.rename` made; the first line of the result says `engine lsp`, `engine syntax` or `engine lsp N + syntax M`) |
| `changes` | list | changed targets on this page, section 5 |
| `diff` | list | hunks of unified differences: `path`, `raw_path`, `old_start`, `old_len`, `new_start`, `new_len`, `lines` (prefix `+`, `-` or space, or the marker line `\ No newline at end of file`), `header` |
| `bulk` | object | summary of a bulk operation: `by_directory` and `by_extension` (largest first, with `count` and `bytes`; a directory that is not valid Unicode also has `raw_directory`), `sample_head`, `sample_tail` (and `raw_sample_head`, `raw_sample_tail` when a sampled target is not valid Unicode) |
| `exec` | record `exec` | a program that ran |
| `job` | record `job` | a program that continues in the background; present when the status is `running` |
| `sandbox` | record `sandbox` | the copy-on-write layer a program ran in (`run … sandbox: true`), with its first 20 changes as `change` records with `store: layer` in its field `changes`; the changes of a layer are not changes of the system and are never listed in `changes`, `@changed` or the log |
| `test` | record `test_run` | a test run |
| `analysis` | record `analysis` | an analysis verdict |
| `git` | record `git_effect` | the effect on a repository |
| `records` | object | result of a reading program: `type` (record type), `matched`, `header` (header record of a stream), `rows` |
| `notable` | list | unusual effects in descending order of severity, section 6 |
| `irreversible` | non-empty list | irreversible effects, section 7 |
| `error` | object | error of the language, section 8 |
| `exit` | integer 0 to 255 | code of the statement `exit` that ended the program; `nurt` ends with this code; absent when the program did not call `exit` |
| `trace` | non-empty list of text | the lines of the trace of the execution, section 2.3; present only when the call gave `trace: true` or the program holds `with trace: true` |
| `next_cursor` | text | cursor of the next page; absent on the last page |
| `continuation` | object | what a shortened response leaves out and how `next` reads it, section 2.1 |
| `timing` | object | `parse_ms`, `read_ms`, `plan_ms`, `apply_ms` (verbosity `detailed`) |
| `parts` | list | the parts of a control construct in order, section 2.1 |
| `parts_total` | integer | number of parts when `parts` is shortened to the first 200 |
| `background` | non-empty list | results of earlier calls of the session that ended in the background since the previous answer of the session, each given once, section 2.4 |

### 2.1 Parts of a control construct

A program that holds a control construct (`when`, `each`, `repeat`, `while`,
`steps`, a call of a function) is one operation and one trash entry; `op`
is the number of the entry and `kind` the word of the construct. The report
lists the parts in order in `parts`, each with:

| Member | Meaning |
|---|---|
| `at` | place of the part: `when`, `when.branch[2]`, `each.iteration[3]`, `steps.step[1]`, `call rotate.step[2]` |
| `kind` | `branch` (the chosen branch), `iteration`, `step`, `loop` (the totals of a loop) |
| `condition` | value of the condition of the chosen branch; `false` when no branch ran |
| `branch` | number of the chosen branch from 1; the `otherwise` branch is one past the last condition |
| `command` | command whose effect the step reports |
| `targets` | number of targets the part changed |
| `ok` | `false` for the part that failed |
| `rolled_back` | the effects of the part were rolled back (parts that failed or were undone by the failure of a later part) |
| `irreversible` | the effects of the part cannot be rolled back; they are listed in `irreversible` |
| `error` | code of the error that ended the part |
| `iterations` | number of iterations of a `loop` part |
| `op` | trash entry of a part that has an entry of its own; the iterations of a loop with `atomic: false` have none, they stay in the entry of the construct |
| `note` | remark: the limit ended the loop, a preview plans one iteration |

When a part fails the whole construct is rolled back: the status is
`rolled_back`, `error.details.restored` lists what was restored and
`error.details.not_rolled_back` lists the parts the catalog marks irreversible
and that reached their effect. A part that failed before its effect, or that
never ran, is not listed. A preview lists every such part of the plan.
`parallel: N` of `each` reads every iteration twice, once to find its targets and once to run it, and compares paths by components, both separators and without regard to case; only the reading and planning of the iterations run at the same time, their changes are applied one at a time inside the one transaction. It runs iterations at the same time only when their targets are disjoint and no iteration restores its own changes after a failure (a `try`, a chain with `&&` or `||` or a loop with `atomic: false`, also in a function that it calls), since the iterations share the savepoints of the one transaction, found by planning every iteration before the start; otherwise the iterations run in order and the `loop` part says so in `note`. With `preview: true` a `repeat` or a `while` plans one iteration (the number of iterations is known only by running, `note` says so) and an `each` plans every iteration; the status is `planned`, `changes` lists the effects of
every part and nothing is changed. A loop with `atomic: false` keeps the
iterations completed before a failure in the one entry of the construct: only
the changes of the failed iteration are restored, `changes` does not list
them, its `step` parts are `rolled_back`, and the report names the failed
iteration. Nothing after the loop in the construct runs then. A `repeat` with
`atomic: false` that reaches its limit keeps its iterations and ends with
`E_LIMIT`; a `repeat` whose changes are rolled back at its limit ends with
`E_ROLLED_BACK` whose cause is `E_LIMIT`. A `try` block that fails is restored
in the same way before its `on_error` block runs.

Records (`exec`, `job`, `test`, `analysis`, `git`, `records.header` and
`records.rows`) appear in their JSON form defined by the value and record
formats; the report schema does not restrict their fields. Domain results that
do not fit the common fields are carried by a record in a named optional
field; a new domain adds a new optional field of the same kind.

Fields marked `x-nurt-volatile` in the schema (`op`, `result_file`,
`next_cursor`, `timing`) differ between runs of the same program and are
ignored when reports are compared.

### 2.3 Trace of the execution

With the call option `trace: true`, or inside a block `with trace: true { … }`,
the executor writes one line to `trace` for every statement it starts and for
the decisions it makes, in the order of the execution. A line is `+`, repeated
once more for every enclosing block, a space, `L` and the line of the
statement in the program, two spaces and the text:

| Line | Text |
|---|---|
| statement | the first line of the statement as written, without its indentation |
| `when` | `when: branch N`, `when: otherwise` or `when: no branch holds`, after the statement |
| loop | `iteration N`, before the statements of the iteration |
| `let` | `let NAME = TEXT`, after the statement; `TEXT` is a scalar as text, `list of N` for a list and the name of the type for any other value, shortened to 80 characters |

The trace shows what ran, not what failed: an error is in the member `error`.
The probe that plans the iterations of `parallel` before they run is not
traced, and the cleanups of `on_exit` and `on_signal` are traced when they
run. The member is not part of the effect and is not recorded in the trash.
In a text result the lines follow the line `defaulted …` and are not
shortened.

### 2.1 Continuation of a shortened response

Every response that leaves out lines, records, bytes or the end of long lines
carries the field `continuation`:

| Field | Type | Meaning |
|---|---|---|
| `id` | text | short identifier, `c1`, `c2`, … within the session of the console |
| `unit` | `lines`, `records`, `bytes` | unit of the parts |
| `shown` | int | units in the responses given so far |
| `remaining` | int | units not yet given; `-1` when not known in advance (a query that continues after a cursor, such as `logs`) |
| `cut_lines` | int | lines of the shown part that were shortened by `max_line` or `max_chars` |

The first line of the text of the response ends with `more: next` when the
continuation is the latest one and with `more: next c3` otherwise. The
command `next` returns the next part and never computes the result again.
The notices `truncated_lines` and `limit_reached` stay and gain the optional
field `continuation`: the identifier (`c3`) of the continuation of the
response, absent when nothing continues. The sentence `read_hint` of
the record `exec` no longer exists: the spool file of a run stays, its path
stays in the record (`output_file`, `stdout_file`, `stderr_file`) and the
continuation reads the lines left out of that file. A result that is a
selection of lines (`show: errors`) is continued from the first line of the
file. Kept results are bound by the keys `continuation.max_age`,
`continuation.max_count` and `continuation.max_size`; a continuation that
expired ends with `E_CONTINUATION_EXPIRED`.

### 2.4 Results that end in the background

A host that serves agents (`nurt serve`, `nurt mcp`) does not hold a call longer than 3.5 s.
A call that has not ended by then answers at once with the status `running`
and a record `job` whose `id` names the call (`c1`) and whose `delivery` is
`next_answer`; the call goes on in the background, also when it holds a pipe,
a redirection, `steps` or `verify`. A program of `run` that continued as a job
(`j3`) after the `wait` of `run` is followed in the same way. When the call
or the job ends, its result is kept for the session, and the next answer of
the session lists it once in `background`, with:

| Member | Meaning |
|---|---|
| `id` | identifier of the call (`c1`) or of the job (`j3`) |
| `program` | program of the call |
| `kind`, `status` | kind and status of the report of the call that ended |
| `elapsed_ms` | milliseconds from the start of the call to its end |
| `op` | log entry of the change, for `undo` |
| `text` | the result in the text form, as the call would have answered |

The text forms write each result before the result of the answer, as a line
`finished in the background: c1 · 41.2s · <program>` followed by its text
indented by two spaces; these lines are not counted in `budget_chars`. A
preview and a cancelled call never continue in the background, and the
command line, whose process ends with its call, waits for the call.

## 3. Status

| Status | Meaning | Rules |
|---|---|---|
| `ok` | the program finished; a changing program applied its effect | may carry `error` for a check that failed after the effect was applied; the effect remains |
| `planned` | preview (`preview: true`): targets and effect computed, nothing changed; also a critical command or a run with elevated rights without an approval, which carries `error` `E_APPROVAL_REQUIRED` with the problem `approval_required` | no `op`; the verdict is `DECISION` |
| `running` | a program started in the background is still running | `job` required |
| `partial` | the effect was applied to part of the targets, for example the undo of a bulk entry whose preserved content was partly released to free disk space | `op` required; `irreversible` or `error` lists the rest |
| `rolled_back` | the effect was applied and reverted because a later check failed | `error` required (`E_ROLLED_BACK` with `cause`) |
| `failed` | the program stopped with an error | `error` required |

A program stopped by its time limit, by a resource limit or by cancellation
ends with `failed` and the error `E_TIMEOUT`, `E_LIMIT` or `E_CANCELLED`.

## 4. Verbosity

| Level | Content |
|---|---|
| `quiet` | the first line, section 4.1, and nothing else but the notes: a run (`exec`) is `OK run · exit_code 0 · 3.2s · cargo: 0 errors, 3 warnings · full: <file>`, a successful change is `OK replace · 2 repl · 1 file · undo 19775`; no `cwd` and `command` of a run, at most 3 notes of one code (the others are one note `+N`), an identical note once, no note `exit_nonzero` for a run (its line states the exit code), no entries of the severity `info`; no changes and no differences. A run that did not succeed adds below its line the first 3 errors of a known tool, or else the last 5 lines of the output |
| `normal` (default) | the first line, the cause or the content, changes up to `limit` (default 50), a sample of differences up to `report.diff_max_hunks` (20) hunks and `report.diff_max_lines` (200) lines, `bulk` for bulk operations, then the facts of the call, section 4.2 |
| `detailed` | all changes and differences, paged through the cursor, the line `targets`, every test of a test run, and `timing` |

An operation is a bulk operation from `report.mass_threshold` (200) targets.
At level `normal` it shows the totals, the ten largest directories and
extensions, five targets from the start and two from the end, and `notable`.
The full list of targets is always available through the cursor; nothing is
hidden.

### 4.1 First line and verdict

The first line of every text result (`text`, `markdown` and `compact`) is the
verdict, one of three words that exclude each other, followed by the command,
the effect in short and, when there is something to do, the next step as a
ready program or a call option. The parts are separated by ` · `. The words
`OK`, `ERROR` and `DECISION` are the same in every language of the text. The
JSON form carries the same word in the field `verdict`.

| Verdict | When |
|---|---|
| `ERROR` | the report carries an error that asks for no decision; a run that did not end with the exit code 0 (or ended by a signal, a time limit or a stall), except a search that found nothing (exit code 1 of `rg`, `grep`, `git grep` and the like), a test run that failed or did not run, an analysis that did not pass and a project check that failed, although the program itself finished (reading a job with `jobs` or a stored test run with `test.show` is not such a run: the verdict is `OK` and the first line states the state and the exit code of the job); a list of findings (`git.review`) that holds a finding of the severity `error` |
| `DECISION` | the result waits for an approval or a choice: the status `planned`; an error `E_CONFIRM`, `E_APPROVAL_REQUIRED` or `E_AMBIGUOUS`; `E_LIMIT` with the problem `approval_required`; a repository operation (`git.merge`, `git.rebase`, `git.pull`) that stopped with conflicts to resolve, error `E_GIT_CONFLICT` with the effect applied |
| `OK` | every other result |

A loop whose condition reads `exit_code` states which exit code it waits for.
When that condition ends the loop (`repeat until: exit_code == 1`, or a `while
exit_code == 0` whose condition stops holding), the last program is a row of
the records, the report has no `exec`, and the exit code of that program is
not the outcome of the program: the verdict is `OK` and the process `nurt`
ends with 0. This applies only when that exit code is not 0: a loop that ends
with a program that exited with 0 (`repeat until: exit_code == 0`) keeps the
program in `exec`. A loop that ends by another condition, by `break` or by its
limit keeps the rule above.

The rest of the line is, in this order, where the result has it:

- for an error: the code, the position in the program (`at 1:50`, line and
  column; the step of the execution is a field of the JSON report only), the
  message, then the first `fix` of the error, else its first next step, else
  its problem, the counters of a known tool in the evidence of a run, and
  `effect applied`. The lines below the first line hold only the other facts
  of the error (`found`, `expected`, `sample`, `candidate`, `detail`, the
  causes); there is no second line `error <code> ...` that repeats the code and
  the message. The error of a `DECISION` keeps its line `error <code> ...`,
  because the first line of a decision carries the amount and the way to
  decide, not the message;
- for a request for a decision: the code of the error, the amount at stake
  (targets, files, bytes), for an approval the reason that it is needed, and
  the way to decide: `confirm: "<token>"` for `E_CONFIRM`, `next: approve:
  true` for a refusal that waits for an approval, `accept: <ref>` for the
  candidates of `E_AMBIGUOUS`, `next: preview: false` for a plan. The text of
  an approval or a confirmation has no line of the error below the first line
  (the zone, the limits and the repeated message are facts of the verbosity
  `detailed`); a confirmation lists a sample of the paths that it would remove;
- for a change: the counts of the effect (`2 repl`, `1 file`, `lines +7 −7`,
  `41.2kib → 41.3kib`, `3.4gib freed`), or `nothing matched` when the program
  had no targets;
- for a run: `exit_code`, the time and the counters of a known tool; at the
  verbosity `quiet` also `full: <file>`; for a finished job (`jobs "<id>"`)
  the word `job` and its identifier come first;
- for a test run: the counters (`2 failed`, `116 passed`), the time and the
  identifier of the run; for an analysis the counters of its findings; for a
  repository operation the move of the head, the branch and the conflicts;
  a conflict is `E_GIT_CONFLICT · N conflicts · next: git.resolve "<repo>" action: list`, and
  the files with their hunk counts come below the line, not in a second copy
  of the same list; an operation that made a commit names it by the verb of
  the operation and its short hash (`merged 3f2a9c1`, `rebased 3f2a9c1`) and
  has no `nothing matched`;
- for an analysis that did not pass although it found no error: the checks
  that did not end with the status `ok`, each as its name and its status
  (`lint missing`);
- for a list of findings (`git.review`): the counts of the errors and the
  warnings (`2 errors · 1 warning`), or `no findings`; for a commit the short
  identifier, the subject, the branch and the counts of files and lines;
- for a read: `matched` and `shown`;
- `warn: <codes>`: the codes of the notes of the severity `warning` or `alert`,
  so that a warning does not wait for the block `notable`;
- `irreversible: <reasons>`: the reasons of the entries of `irreversible`;
- `undo <op>` for a result that has an operation number and is not a request
  for a decision; a run that changed no file has none, and neither has a
  result whose irreversible effect names no path (a stopped job, a changed
  remote) or names every target;
- the call that reads on: `more: next` (section 2.1), written only when a
  continuation exists; the cursor of a page (`next_cursor`) is a field of the
  JSON report and not part of the first line.

Examples:

```text
OK replace · 2 repl · 1 file · undo 19775
OK remove · nothing matched
OK git.push · irreversible: remote_ref_updated
DECISION erase · E_APPROVAL_REQUIRED · critical command `erase` · next: approve: true
DECISION git.push · E_APPROVAL_REQUIRED · critical command `git.push` · next: approve: true
ERROR git.review · 2 errors · 1 warning
OK git.commit · 4a2da36 "feat: add files" · master · 2 files · lines +6 −0 · undo 5
ERROR write · E_EXISTS · `/home/user/a.txt` already exists: add `mode: overwrite` or `mode: append` · fix: write "/home/user/a.txt" "x" mode: overwrite
ERROR test.run · 2 failed · 116 passed · 12.4s · run-7
```

### 4.2 Order of the text

The data that decides what to do next come directly below the first line; the
counters and the facts of the call come last:

1. the first line;
2. the cause of a failure: the facts of the error that the first line does
   not say, or the first errors of a known tool and the tail of the output of
   a run, or the tests of a test run that did not pass, each as
   `path:line:column test: assertion` (a panic) or `path:line:column E0308
   text` (a compiler error), the other lines of the message indented below;
3. the content: the records of a read, the changes, the differences, the bulk
   summary and the output of a run (`stdout`, then `stderr` when it is not
   empty), as the record holds it: the last 5 lines of a run that exited with
   0 and has `diagnostics` or the counters of a known tool in its `digest`,
   the first and the last 10 lines of an output longer than 20 lines
   otherwise, as the options `show`, `head`, `tail` and `filter` selected. A
   finished job shows its output in the same way, and no table of its
   metadata, which the verbosity `detailed` gives. A stream that is not cut
   and is the only one with output has no caption; a stream that is cut has
   the caption `stdout last N of M lines (full: <file>)`, with the file that
   holds the whole stream, and `next page: cursor <c>` only for a job that
   still runs, because the output of a run that ended has no page after its
   end;
4. the facts about the call: `corrected`, `ran`, `defaulted`, `targets` (at
   the verbosity `detailed`), `notable`, `irreversible`, `result file` and
   `timing`. At the verbosity `detailed` also `cwd`, `command`, `decoded`, `pid`
   and the sizes of the streams; at `normal` the sizes of the streams only when
   lines of the output are left out. The line `digest` is written only when
   lines are left out, and it replaces the sizes. The block `notable` does not
   repeat an entry that the first line says completely (the entry has no path,
   count or detail and the line names its code after `warn:` or says `nothing
   matched`), and the notes of the severity `info` that only tell the context of
   the run, `detection_scope` and `post_stages_deferred`, are written at
   `detailed` only; a `detection_scope` note that asks for action (the detection
   was skipped, with the severity `notice`, or the scan stopped, with the
   severity `warning`) is written at every verbosity. The verbosity `quiet`
   leaves out
   the notes of the severity `info`. The line `defaulted cwd=<directory>` is
   written at `detailed` only when the directory is `base`. The details of an
   error that repeat the fields of a run (`command`, `pid`, `exit_code`,
   `elapsed` and the like) are written at `detailed` only.

The counters of a run of a known program (`run` with `show: summary` or
`show: auto`) are the field `diagnostics` of the record: `tool`, `errors`,
`warnings`, and for a program that runs tests also `failed`, `passed` and
`skipped` (the tests that failed, passed and were skipped or ignored). The
verdict line writes them in this order: `cargo: 2 failed, 116 passed, 3
skipped, 0 warnings`; `passed` is written whenever the program reported the
tests, `skipped` only when it is more than 0. Each of the first errors has the
file, line, column, code and message, and a failed test has the place of its
panic or of its assertion. The `digest` of a run that exited with 0 holds the
same counters (`cargo: 0 errors, 116 passed, 0 warnings`). The whole output
stays in the files `stdout_file` and `stderr_file`. The formats that `run`
reads are those of `cargo` (build, `test`, `clippy`, `nextest`), `pytest`,
`go`, `npm` (also `jest`, `vitest`, `mocha`, `node --test`), `tsc`, `eslint`,
`ruff`, `mypy`, `make`, `gcc` and `clang`, and `git`; the new fields of the
record are `passed` and `skipped` of `diagnostics`. For the output of a
program that is none of these, `show: summary` of a run that failed returns the
first 10 error lines with 2 lines of context and then the last 5 lines; a run
that exited with 0 returns the last 5 lines, as before.

The header of a result of a test run, an analysis or a repository operation
(the counters in the first line) is not written again below it at `quiet` and
`normal`; a response that a recipe made has the line `recipe <name> (<scope>)`
directly below the first line. A table has these columns at `quiet` and
`normal`, and the other fields at `detailed` or when the call names `fields`:
`jobs` `id, state, exit_code, elapsed, label`; `processes` `pid, name, user,
memory`; `disks` `mount, total, free, type`; findings `path, line, severity,
rule, message`; conflicts `path, kind, markers, hunks` (the hunks as `1: 2-6`);
symbols `name, kind, path, line, end_line, container, signature, text`;
references `name, path, line, column, role, container, text`; notebook cells
`path, index, cell_type, source, outputs_summary` (the entity tag `etag` of the
records of `code.*` is left to the JSON form, to `fields` and to `detailed`);
`info` without `name`, `stem`, `extension`, `parent`, `created` and
`accessed`. The cells of a row of `parse` and `split` are columns of the
table.

The tests of a test run that passed or were skipped are counted in the first
line and listed only at the verbosity `detailed` or when the page holds some of
the tests of the run (a filter or a selection of fields).

### 4.3 Paths relative to `base`

When the call gives `base`, a path of the text that lies under it is written
relative to it (the directory itself is `.`), and the line `under <directory>`
that names the common prefix of a table is not written when the prefix lies
under `base`. A path outside `base` stays absolute. Without `base` the text
keeps the absolute paths and the line `under <directory>` for a table whose
paths share a directory. The JSON form keeps absolute paths.

## 5. Changes

| `action` | Meaning |
|---|---|
| `create` | target created |
| `modify` | content changed |
| `delete` | target deleted |
| `rename` | target renamed or moved; `path` is the path after the change, `from` is the previous path (required) and `to` repeats `path` |
| `attributes` | mode, ownership or access control changed |
| `link` | link created or changed |
| `truncate` | target truncated |
| `state` | state of a target outside the file system changed; `path` is `<provider>:<name>` (for example `service:nginx`), `before` and `after` hold the states |

`flags` carries additional markers of a change, for example `crlf` or
`keys_created`.

A path that is not valid Unicode is written with U+FFFD in `path`, `from` and
`to`; the change then also has the native bytes in `raw_path`, `raw_from` and
`raw_to` (standard base64), as described for paths in `records.md`.

## 6. Unusual effects (`notable`)

Each entry is `{code, severity, path?, raw_path?, count?, detail?}`; `raw_path`
holds the native bytes of `path` when it is not valid Unicode; entries are sorted
by severity, `alert` first. Severities in increasing order: `info`, `notice`,
`warning`, `alert`. The table gives the default severity; thresholds are
configured under `report.notable.*`. Codes with source "report" are derived by
the report builder from the changes; all other codes are emitted by the
command that observed the condition.

| Code | Default | Source | Condition |
|---|---|---|---|
| `outside_project` | alert | report | target outside every directory of `scope.project_roots` (when set) |
| `system_path` | alert | report | target in a system directory |
| `home_config` | warning | report | configuration in the home directory (`~/.ssh`, `~/.config`, shell profiles) |
| `mass_delete` | warning, alert at ten times the threshold | report | deleted files from `mass_files` (100), bytes from `mass_bytes` (1 GiB) or share from `mass_ratio` (80%) |
| `delete_tree` | notice | report | recursive deletion of a non-empty directory; `count` is the number of entries deleted in the tree, the directory itself included, as the counters of the summary count them |
| `overwrote_existing` | warning | report | existing files replaced by a write, move or copy |
| `file_emptied` | warning | report | a file with content became empty |
| `size_shrunk` | warning | report | size shrank by `shrink_ratio` (50%, files from 1 KiB) or more |
| `many_per_file` | notice | report | `per_file_repl` (100) or more replacements in one file |
| `target_count_high` | notice | report | `targets_high` (500) or more targets |
| `nothing_matched` | notice | report | a changing stage that selects targets (paths or records) received none; never for `run`, which has no targets to select, and never for a command whose effect is not a selection, such as `suspend`, `stop`, `trash.purge` or `git.fetch` |
| `unchanged` | info | command | a write produced identical content |
| `binary_target` | warning | command | a binary file was changed |
| `binary_skipped` | notice | command | binary files were skipped (`count`) |
| `special_file` | warning | command | a device, pipe, socket or pseudo file was written |
| `symlink_followed` | warning | command | a change went through a symbolic link to a target outside its directory |
| `hardlink_broken` | notice | command | a file with several hard links was replaced, separating the links |
| `hardlink_set_preserved` | info | command | a file with several hard links was written in place, keeping the links |
| `read_only_written` | warning | command | the content of a file that no account may write was replaced; `detail` gives its mode |
| `attributes_changed` | notice | command | mode, ownership or access control changed |
| `encoding_preserved`, `line_ending_preserved` | info | command | the file kept an encoding other than UTF-8 or line endings other than `lf` |
| `line_ending_mixed` | notice | command | mixed line endings |
| `encoding_changed`, `line_ending_changed`, `bom_changed` | notice | command | the encoding, the line endings or the byte order mark was converted |
| `truncated_lines` | notice | command | long lines were shortened in the output |
| `regex_backtracking` | warning | command | a regular expression hit the backtracking limit |
| `decompressed` | info | command | compressed content was decompressed transparently |
| `cross_device` | notice | command | a move between volumes, performed as copy and delete |
| `to_is_dir` | notice | command | the destination of a move or copy is an existing directory |
| `case_collision`, `case_alias`, `nfd_name` | notice | command | names differing in letter case collide; a name matched in another letter case or normalization form |
| `portability` | notice | command | a name not portable between systems |
| `external_volume` | notice | command | a target on a network or removable volume |
| `archive_path_escape` | warning | command | archive entries outside the destination were skipped |
| `permission_denied_skipped` | warning | command | files without read permission were skipped |
| `link_loop_skipped` | notice | command | a symbolic link leading back to one of its parent directories was not followed |
| `ignored` | info | command | changes in paths excluded from tracking (`run.track_ignore`) |
| `alias_shared` | warning | command | a node referenced by aliases was changed |
| `keys_created` | info | command | intermediate keys were created |
| `duplicate_key` | warning | command | a repeated key; the last occurrence was changed |
| `syntax_errors_added` | warning | command | a change kept with `validate: warn` adds syntax errors to a file of a known format; `count` gives their number |
| `semantic_fallback` | notice | command | a code operation fell back to syntax analysis |
| `references_left` | notice | command | textual references to the old name remain |
| `rename_incomplete` | warning | command | a rename did not reach every reference |
| `detection_scope` | info | command | after `run`: changes outside `watch` are not detected; with `track_changes: auto` the note also names the directories of other file systems that were not entered, or, when detection was skipped (file system root, more than 200 000 entries, a scan longer than 3 s), the reason and what to do; on Linux, with the capability `CAP_SYS_ADMIN`, a change that only processes outside the process tree of Nurt wrote is left out; otherwise the note does not attribute a change to a process: the tracker compares the watched directories, so the changes of other processes in them stay in the list (with `changes_scope: shared` the note says so); in the temporary directory of the system and in a directory of the mode `1777` only a change stays that the system assigns to a process of the run or whose path the command line or `watch` names, and only the changes that the trash records in an operation of another session are left out and counted in `other_sessions` |
| `exit_nonzero` | notice | command | a program exited with a code other than zero; `count` holds the code; for a run with `retry` that was not repeated because the attempt changed files or its changes are not detected, `detail` also gives the reason and the number of repeated attempts that were not made |
| `post_stages_deferred` | info | command | stages after the effect were skipped because the program moved to the background |
| `rollback_partial` | warning | command | a rollback restored only part of the changes |
| `output_binary` | notice | command | a program wrote binary output |
| `spool_limit` | warning | command | program output exceeded the spool limit |
| `stdin_closed_early` | info | command | a program closed its input early |
| `job_lost` | warning | command | a background job lost its supervisor |
| `tool_missing` | notice | command | a requested analysis tool is not installed |
| `tests_none` | notice | command | no tests were found or run |
| `trust_config_ignored` | warning | command | trust settings in a project configuration file were ignored; a project cannot make itself trusted |
| `project_config_ignored` | notice | command | keys of a project configuration file outside the keys allowed for projects were ignored |
| `trash_config_ignored` | notice | command | trash settings of an untrusted project were ignored |
| `unknown_config_key` | warning | command | a configuration file holds a key the format does not define (for example a typing error); the key is ignored; `detail` names the key and its file; given once for each session |
| `trash_oversize` | warning | command | the operation exceeds the trash size limit; shown by the preview before the change |
| `source_unavailable` | warning | command | a data source of the operating system was unavailable; results are incomplete |
| `settings_broadcast` | notice | command | a settings change was broadcast to running programs |
| `hooks_skipped` | notice | command | repository hooks were not run |
| `history_rewritten` | warning | command | repository history was rewritten |
| `force_push` | alert | command | a remote branch was overwritten |
| `detached_head` | notice | command | detached head state |
| `branch_deleted_unmerged` | warning | command | an unmerged branch was deleted |
| `fast_forward` | info | command | a branch was updated by fast-forward |
| `conflicts` | warning | command | the operation stopped with conflicts (`count`) |
| `untracked_removed` | warning | command | untracked files were removed |
| `local_changes_carried` | info | command | uncommitted changes were carried to another branch |
| `filter_not_applied` | warning | command | a content filter of the repository was not applied |
| `credential_helper_ignored`, `ssh_command_ignored`, `fsmonitor_ignored`, `signing_program_ignored` | notice | command | a program named by the repository configuration was not run |
| `submodules_not_updated` | notice | command | submodules were not updated |
| `sparse_checkout`, `shallow_repository` | info | command | the repository uses sparse checkout or shallow history |
| `line_endings_converted` | info | command | line endings converted by repository settings |
| `upstream_set` | info | command | an upstream branch was set |
| `stash_kept` | notice | command | a stash entry was kept after a conflict |
| `signed` | info | command | a commit or tag was signed |
| `amend_published` | alert | command | the amended commit is reachable from a remote-tracking branch |
| `amend_left_staged` | warning | command | an amend of the message left out staged changes (`count`, `detail` names the first files) |
| `commit_detached_head` | warning | command | a commit was created on a detached `HEAD` |
| `operation_in_progress` | warning | command | a commit was created while a rebase, cherry-pick, revert or bisection is in progress |
| `excluded` | info | command | files matched by `exclude` were skipped (`count`) |
| `review_skipped` | notice | command | files were not reviewed: untracked files over the size limit, binary files or files over the count limit |
| `checkpoint_without_index` | notice | command | a checkpoint was created without the index because the index has conflicts |
| `tls_verification_disabled` | warning | command | verification of TLS certificates is disabled by the repository configuration |
| `http_option_ignored` | notice | command | an unsupported HTTP setting of the repository configuration was ignored |
| `pack_without_deltas` | info | command | a push sent objects without new delta compression |
| `push_status_unknown` | warning | command | the remote did not report the outcome of a reference update |
| `host_key_unverified` | warning | command | the host key of a remote was accepted without verification |
| `match_exec_ignored` | notice | command | a `Match exec` condition of the SSH configuration was not run |
| `credentials_in_url` | warning | command | credentials written in the URL of a remote were used |
| `limit_reached` | info | command | the output stopped at the number of entries given by `limit` (`count` holds the number of entries left out) |
| `interactive_program` | notice | command | a program classified as interactive was run (editor, pager, terminal monitor, interpreter without a script); it can wait for terminal input |
| `opaque_script` | notice | command | a program ran a script given in its arguments (`bash -c`, `python -c`); the effects of the script are not classified |
| `low_space` | warning | command | a write leaves less free space on its volume than `space.warn_below` (`path` names the first target on the volume); the write is applied, and the note stays at the verbosity `quiet` |
| `native_fallback` | notice | command | an administration command ran the program of the system because the native interface (system call, netlink or D-Bus) is not available on this system (`path` names the target, `detail` is `fallback: program` with the reason) |
| `approval_needed` | info | command | a preview of a change that the call applies only with the call option `approve: true`: a critical command or a run with elevated rights; `detail` is the reason, and the first line of the text ends with `next: preview: false approve: true` |
| `session_conclusion` | info | command | a conclusion that joins the result with the facts of its session (`detail` is one sentence and, after `; next: `, the program of the next step): a run, a test run or a check that took at least 50% longer than the earlier one of the same kind in the session (and at least 2 s), with the program `session.changes diff: true` when files changed between the two; once in a session, after three calls in a row that wrote absolute paths under one directory, the offer of `session base` with that directory |
| `lock_skipped` | warning | command | a lock that excludes concurrent changes of the host was not taken, as the account may not create its file: `firewall.allow`, `firewall.deny` and `firewall.remove` without the right to write in `/run` (on Windows: an account that is not an administrator, which cannot enter the private namespace of the mutex `NurtFirewall\Changes`) run without the host lock; `path` names the lock file or the mutex and `detail` the reason |
| `log_state_not_recorded` | warning | command | the log did not record the state that the operation gave an entry: an `undo` by inverse programs that could not mark the entry `undone`, or an entry with nothing to restore that could not be expired as irreversible; `detail` names the entry and the error, and `history` keeps the entry `available` until the next undo or expiry pass |
| `sandbox_pending` | info | command | a run in a copy-on-write layer left changes that are not in the system; `count` is their number and `detail` gives the next steps (`sandbox.changes <id> diff: true`, `sandbox.discard <id>`) |
| `sandbox_limit` | warning | command | the layer reached `sandbox_limit`: the program met a full file system and its list of changes may be incomplete; or the layer kept `sandbox.max_events` events (the note `events_limit` of the layer): the events above the limit are only counted |
| `partial_isolation` | warning | command | a part of the system was not isolated by the layer: a mount left out (`mount_unreachable`), shown read-only (`fs_readonly`) or passed through (`fs_passthrough`), the `/proc` of the host (`proc_fallback`), a working directory of another group, or one below it, that the mode `rootless` cannot change (`foreign_owner`), or the network of the host with `sandbox_net: log` or `allow` (`net:log`, `net:allow`); `detail` names the first ones |
| `special_permission` | warning | command | an entry of a layer has the bit setuid or setgid, or is a special file; `count` is their number and `detail` names the first paths |
| `sandbox_conflict` | warning | command | `sandbox.commit … on_conflict: skip` left out entries of the layer that conflict with the system (`conflict:exists`, `conflict:missing`, `conflict:type_changed`, `conflict:changed_in_system`, `conflict:symlink_in_path`, `conflict:content_not_kept`); `count` is their number and `detail` names the first paths with their reasons; the entries stay pending in the layer |
| `network_attempt` | warning | command | programs of a layer tried to connect to addresses outside its loopback interface (`connect`, `sendto`): with `sandbox_net: block` the attempts failed (`blocked`), with `sandbox_net: log` they reached the network (`observed`); `count` is the number of attempts and `detail` names the first addresses with their verdicts; `sandbox.show <id> part: network` lists them all |
| `inverse_kept` | info | command | the engine kept an operation that undoes an effect outside the file system, so the entry is not irreversible: the inverse of a database change (`db.sql`, `db.restore`), a container change (`container`), a push to a remote repository, or the program that the caller gave in `inverse` of `run` or `http.request`; `detail` says what `undo` does and what it needs (`approve: true` for a push), and the first line of the text ends with `undo <entry>` |
| `deprecated_shell` | warning | command | a run used a shell: the parameter `shell`, or a call of `bash -c`, `sh -c`, `pwsh -Command` or `cmd /C`; the form stays for compatibility, and `detail` holds `deprecated: shell` and the replacement: when the line has a translation, the program of Nurt that replaces it when it fits in one line of at most 120 characters (a pointer to `help skill: "bash-migration"` otherwise), and when it has none, the general replacement `use: run ["program", "argument"] or a command of Nurt`; the note is given once for a session, in one line |

## 7. Irreversible effects (`irreversible`)

Each entry is `{reason, path?, raw_path?, count?, detail?}`; `raw_path` holds the
native bytes of `path` when it is not valid Unicode.

A failed operation that is known to have changed nothing has the detail
`started: false` in its error and no entry here. A failure with an unknown effect,
such as a time limit, a cancellation or a lost connection, keeps its entry.

| Reason | When |
|---|---|
| `external_effect` | a program with an effect outside the local file system was run (publishing, deployment, remote shells) |
| `remote_ref_updated` | references of a remote repository were updated (`git.push`) |
| `remote_refs_fetched` | references of a remote repository were fetched into the local repository that `path` names, with the address of the remote in `detail` (`git.clone`, `git.fetch`, `git.pull`) |
| `network` | a network request that changes remote state was sent |
| `database` | a database was changed without a preserved copy |
| `process_stopped` | a process or job was stopped |
| `service_changed` | a system service was started, restarted, enabled, disabled or stopped |
| `package_changed` | system packages were installed, removed or upgraded |
| `previous_content_not_kept` | a program changed a file whose previous content was not preserved; `detail` gives the cause, for example the time budget or a file system without block sharing |
| `no_space_for_copy` | no space for a copy of the previous content; the change was made directly |
| `trash_inactive` | the trash is disabled or its space service is not running |
| `network_volume`, `removable_volume` | the target is on such a volume, which has no trash by default |
| `purged` | trash entries were purged |
| `special_file` | a device, pipe, socket or pseudo file was written |
| `too_large_for_trash` | the operation is larger than the limit for one trash entry |
| `released_for_space` | preserved content of part of a bulk operation was released to free disk space |
| `job_output_removed` | reserved: no command of this version gives it; `remove` on job records deletes internal state of the console and is not marked irreversible |
| `process_state_changed` | the state of a running process was changed: suspended, resumed, signalled or given another priority |
| `trash_entries_expired` | trash entries of earlier operations expired because of this operation, for example when the trash limits were lowered |
| `trash_error` | the trash failed while recording the operation; the change was made without preserved previous content |

A target is listed once: an entry of a change and the entry of the log for
the same reason and path are merged into one, and the entry that gives only a
number of targets (as the plan of `erase` does) is left out when the entries
with a path already name that many targets. A file that the operation created
has no previous content to lose and has no entry. A change of a path below a
name of `run.preimage_exclude`, below a cache directory of a tool
(`__pycache__`, `.pytest_cache`, `.mypy_cache`, `.ruff_cache`, `.tox`,
`.hypothesis`) is not announced as irreversible when its previous content was
not kept; the change stays in `changes`. A path that only a `.gitignore` file
lists is announced like any other path, since such files also list
configuration and data (`.env`, `*.db`). The JSON form and the verbosity `detailed` list every entry
with its description. The other text and compact forms write one line per
reason: `irreversible  <reason>  <N> files  (first: <path>)`, with the path alone
when there is one file and `(under: <directory>)` when only the common
directory is known; an effect without a path keeps its description when it has
at most 80 characters.

## 8. Errors

`error` is `{code, message, at?, location?, found?, problem?, fix?, help?,
expected?, actual?, sample?, candidates?, next_steps?, effect_applied?,
details?, cause?}`. `at` is `{line?, column?, length?, stage?}`: `stage` is the
execution stage as text (`"0"` to `"7"`, `"5a"`), and `line`, `column` and
`length` give the place in the program text when the error has one. The list of
codes is part of the schema (`$defs/error_code`); every code defined by the
error contract is listed there, and a test keeps the two in step. The error
structure itself is specified together with the error codes; the report
schema allows additional error fields.

Errors before any effect leave the world unchanged and come with a ready fix.
A check that fails after the effect was applied, for example `assert
exit_code: 0` after `run`, is reported with status `ok` and the error; the
effect remains.

## 9. Request envelope (`nurt-request/1`)

```json
{
  "nurt": "1.0",
  "program": "find \"/srv/app/src\" glob: \"**/*.go\"",
  "variant": "a",
  "options": { "limit": 20, "verbosity": "normal" }
}
```

Exactly one input is given:

| Input | Meaning |
|---|---|
| `program`, with optional `variant` | program text in notation `a`, `b` or `c`; without `variant` the configured variant applies |
| `ast` | surface syntax tree `nurt-ast/1` |
| `cursor` | cursor of a further page of an earlier result; reading a page never runs a changing program again |
| `accept` | identifier of a candidate from an earlier `E_AMBIGUOUS` error |

The member `params` accompanies `program` or `ast`: an object with the values of the parameters declared by the program with `params { … }`. A value is typed JSON or, as the command line passes it, text that the declared type reads (`"7"` for `int`, `"10mb"` for `size`). A name that is not declared is `E_UNKNOWN_PARAM` with the nearest names, a missing required parameter is `E_MISSING_PARAM` and a value of the wrong type is `E_TYPE`; every error lists the declaration and nothing has run.

A condition of a construct is checked at binding against the types declared by the output record of the source command: a use of a field that no value of its type satisfies is `E_TYPE` with `effect_applied: false`. Fields typed `any` or `json` are the only exception and are checked when the condition is evaluated. A stage that may change the world (`may_affect`) and takes its action from a value that is not a literal is `E_TYPE` at binding in a condition.

Options (`options`) are shared by every command. An absent option takes its
value from the configuration, and without a configured value from the default
below. Options of the call override the configuration.

| Option | Type and default | Meaning |
|---|---|---|
| `preview` | bool, `false` | compute targets and effect only; change nothing |
| `base` | absolute path | directory against which relative paths are resolved; not a current directory |
| `limit` | 1 to 5000, `50` | records or changes per page |
| `fields` | list of text | fields of the result to keep |
| `format` | `text`, `json`, `markdown` or `compact`, `text` | form of the result |
| `verbosity` | `quiet`, `normal` or `detailed`, `normal` | level of detail of the report |
| `diff` | `none`, `stat` or `unified`, `unified` | form of differences |
| `diff_context` | int, `3` | context lines of differences |
| `max_chars` | int, `0` | largest number of characters of one text field; `0` means no limit; shortened fields are marked `truncated: true` |
| `budget_chars` | int, `0` | largest number of characters of the rendered text of the response; `0` means no limit. A longer text is cut after the last line that fits and ends with a line `[cut to N of M chars; full: <file>; more: next]`, which names the file with the full result (`result_file`, or the output file of the run or job) or, without one, tells to raise the budget; the format `json` is never cut |
| `save_to` | absolute path | file that receives the full result; the report gives `result_file` |
| `timeout` | duration, `120s` | time limit of the whole program, for example `250ms`, `30s`, `5m`, `1h30m` or `7d`; it is longer than 0, and `0s` is rejected with `E_ARG` (`zero_timeout`), because a call always has a limit |
| `session` | text | session identifier recorded in the trash |
| `language` | `en` or `pl`, `en` | language of messages and help; codes, fields and keywords are always English |
| `script` | bool, `true` | several pipelines in one program, one per line, each its own operation with its own `undo`; `false` accepts one change |
| `trace` | bool, `false` | write the trace of the execution into the report member `trace` (the option `--trace` of the command line) |
| `answer` | bool, absent | open the text of the result with a short answer in sentences, in the language of the call, at most 300 characters; absent means `true` for a command written as a sentence in natural language and `false` for any other program |

Unknown fields are rejected in the envelope and in `options`: a misspelt
option is never ignored. Paths are absolute in canonical notation: `/srv/app`,
`C:/proj`, `//server/share` or a provider path such as `registry:/HKCU`.

An envelope that is not valid JSON or does not match the schema is a call
error of the interface (`NURT_E_ARG` of the C interface). An envelope that
matches the schema but breaks a rule of the envelope, for example two inputs
at once, is answered with a report of status `failed` and the error `E_ARG`.

## 10. Response (`nurt-response/1`)

```json
{
  "nurt": "1.0",
  "report": { "nurt": "1.0", "status": "ok", "verdict": "OK", "kind": "remove", "op": 21 },
  "rendered": { "format": "text", "text": "OK remove · undo 21" }
}
```

The report is always present. `rendered` holds the text in the requested
format for `text`, `markdown` and `compact`; it is absent for `json`, where
the report is the result, except for a script (10.1). A further page exists when `report.next_cursor` is
present. `nurt_run_json`, the `run` and `page` methods of `nurt serve` and the
`nurt` tool of the integrations return this document.

### 10.1 Script with several pipelines

A script (option `script`) whose execution ran more than one operation keeps
the result of every pipeline. The response then holds `reports`, an array
with one report per executed pipeline, in program order:

```json
{
  "nurt": "1.0",
  "report": { "nurt": "1.0", "status": "ok", "kind": "remove",
              "targets": { "count": 1 } },
  "reports": [
    { "nurt": "1.0", "status": "ok", "kind": "find",
      "records": { "type": "row", "rows": [ { "value": 3 } ] } },
    { "nurt": "1.0", "status": "ok", "kind": "remove", "op": 21,
      "targets": { "count": 1 },
      "changes": [ { "path": "/srv/build/a.tmp", "action": "delete" } ] }
  ]
}
```

- Each report of `reports` carries the `kind` of its own pipeline (the last
  effect command of the pipeline, else its source command), the status and the
  error of its own operation, and its own changes, notable and irreversible
  effects, `op` and records.
- `report` is the report of the whole program. Its `kind` is the last effect
  command of the program, else the source command of the first pipeline. It
  carries the notable and irreversible effects and the error of every
  operation, and in `targets.count` the number of their targets, so it says
  `nothing_matched` only when no operation selected a target; it has no
  changes, no `op` and no records, because they belong to the report of their
  pipeline.
- A script stops at the first operation that ends with an error; `reports`
  then ends with the report of that operation.
- `rendered` holds the text of every report of `reports`, each starting on a
  new line, followed by the lines of `report` that concern the program as a
  whole (its corrections, the program that ran, the defaulted parameters and
  the timing); the verdict line and the notable and irreversible effects of
  `report` are not repeated, since every pipeline gives its own. For the
  format `json` its text is the document with `nurt`, `report` and `reports`,
  so that a host that shows the text, or else `report`, loses no result.
- The reports of `reports` are not paged and carry no `next_cursor`; the
  paging applies to `report`. The result file (`save_to`) holds the document
  with `nurt`, `report` and `reports`.
- A program with a single operation has no `reports`; its `report` carries the
  records as before.

## 11. Conformance

The directory `golden/report/` holds reports for every status, for every group
of error codes, for a bulk operation and for reports with unusual and
irreversible effects; `golden/request/` holds envelopes for every input and
`golden/request/response/` holds responses. Every golden file validates
against the published schema and against the schema generated from the Rust
types, and survives JSON and CBOR round trips unchanged. The generated schemas
are kept as approved snapshots in `golden/report/schema/` and
`golden/request/schema/`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
