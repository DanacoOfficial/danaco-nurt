---
name: session-context
description: What a session remembers (the last result, the files changed, the calls that failed) and the parameter that it fills in a call that omits it.
commands: [context, session.changes, session.summary, info, read, find, summarize]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/session-context.md -->
<!-- Responsibility:   Guide: the facts of a session, the conclusions Nurt draws from them and the answer in sentences of a natural-language command. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session-context

A session that has a state directory remembers what its calls produced. The
facts are kept in `<state>/context`, one file for each session, and survive
between calls and between processes.

## The facts

| Reference | Records |
|---|---|
| `@last` | the records of the last call that returned records, at most 200 |
| `@changed` | the files the session changed, the latest last, at most 500; only changes that took effect: a preview, a change that waits for `approve`, an error before the effect and a rollback add nothing |
| `@failed` | the calls that ended with an error, the latest first, at most 20 |

Any program reads them without a `let`, for example the files that the session
changed, sorted by their path:

```nurt
@changed |> sort path
```

## The summary of a session

`context` summarizes the facts in one record: the number of calls, the last
result, the number of changed files and failed calls, the latest failure and
the jobs that run.

```nurt
context
```

## A parameter that the session fills

A call of one stage that only reads and omits only the parameter `path` runs
with the file that the session changed last, and the text of the result starts
with the line `ran: info path: "/src/a.rs"`, so the filled value is never
hidden (the field `ran` of the report is kept for corrections). A call that
changes files or runs a program (`remove`, `rename`, `write`, `run` and the
other changes) never runs with a path it did not name: it keeps the error
`E_MISSING_PARAM`, and the program with the file changed last is its next
step, to send after checking it. A call without a session, or a session that
changed no file, keeps the error `E_MISSING_PARAM` without a next step. The
base directory of the session is the one that `session` set.

## Conclusions from the facts

A call joins its result with the facts that the session kept before it, by
rules and without a model of language:

- A failed call names the same error as an earlier call (`@failed |> first 5`),
  a file of the error that the session changed (`session.changes path: "…"
  diff: true`), and, for a run, a test run or a check, the change that
  precedes the failure. The files of the error are the files in its text and
  the files that a known tool names in `exec.diagnostics.first[].file`, so a
  failed test is tied to the file that the session changed in call N. The
  sentences are the detail `conclusions` of the error and the programs are its
  `next_steps`.
- A run, a test run or a check that took at least 50% longer than the earlier
  one of the same kind in the session, and at least 2 s, gets the entry
  `session_conclusion` of `notable`: `detail` is the sentence, and after
  `; next: ` it holds the program of the next step, `session.changes diff:
  true` when files changed between the two runs and `context` otherwise. The
  facts keep the durations of the last 20 runs (`timings`).

## The base of the session

A session that gave no `base` and wrote absolute paths under one directory in
three calls in a row is offered that directory once, as the entry
`session_conclusion` of `notable`: `detail` is the sentence, and after `; next: `
it holds the program `session base: "/srv/app/api"`. The offer is made for a
directory with at least three components, so that `/srv` or `/home/user` is
never proposed, and once for each session. After that program the later calls
of the session write the paths relative to the base, and the results show the
paths relative to it.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
