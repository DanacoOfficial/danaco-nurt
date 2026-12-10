---
name: session-context
description: What a session remembers (the last result, the files changed, the calls that failed) and the parameter that it fills in a call that omits it.
commands: [context, session.changes, session.summary, info, read, find, summarize]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/session-context.md -->
<!-- Responsibility:   Guide: the facts of a session, the conclusions Nurt draws from them and the answer in sentences of a natural-language command. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.9, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session-context

A session that has a state directory remembers what its calls produced. The
facts are kept in `<state>/context`, one file for each session, and survive
between calls and between processes.

## The facts

| Reference | Records |
|---|---|
| `@last` | the records of the last call that returned records, at most 200 |
| `@changed` | the files the session changed, the latest last, at most 500 |
| `@failed` | the calls that ended with an error, the latest first, at most 20 |

Any program reads them without a `let`, and `context` summarizes them in one
record: the number of calls, the last result, the number of changed files and
failed calls, the latest failure and the jobs that run.

```nurt
context
```

```nurt
@changed |> sort path
```

## A parameter that the session fills

A call of one stage that omits only the parameter `path` runs with the file
that the session changed last, and the text of the result starts with the line
`ran: info path: "/src/a.rs"`, so the filled value is never hidden (the field
`ran` of the report is kept for corrections). A call without a session, or a
session that changed no file, keeps the error `E_MISSING_PARAM`. The base
directory of the session is the one that `session` set.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
