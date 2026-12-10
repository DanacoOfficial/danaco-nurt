---
command: context
group: core
summary: Summarize the facts of the session: the last result, the files changed, the calls that failed and the jobs that run.
since: 0.1.10
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/context.md -->
<!-- Responsibility:   Reference of the `context` command: the summary of the facts of the session of the call. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# context

## Synopsis

```text
context
```

## Description

`context` gives the short summary of the session of the call that a caller reads
before it decides the next call. The engine records, for every session that has
a state directory, the records of the last call that returned records, the
files the session changed and the calls that ended with an error. `context`
counts them and names the latest failure; the lists themselves are the
references `@last`, `@changed` and `@failed`, which any program reads without a
`let`.

The result is one record of the kind `map`. A field that the session has no
value for is absent. The fields are:

| Field | Meaning |
|---|---|
| `session` | identifier of the session of the call |
| `base` | base directory of the call |
| `project` | kind of the project of the base directory, named by its manifest (`rust` for `Cargo.toml`, `node`, `go`, `python`, `java`); `code.profile` gives the full profile |
| `last` | program of the last call that returned records |
| `last_failure` | code and message of the latest failed call, as `E_NOT_FOUND: message` |
| `calls` | number of calls the session recorded |
| `last_records` | number of records of the last result, also when `@last` holds fewer |
| `changed` | number of files the session changed |
| `failed` | number of calls that failed |
| `jobs` | number of background jobs that run |

The facts are bounded: `@last` holds at most 200 records, `@changed` at most 500
files and `@failed` the latest 20 calls. They are one file for each session in
the state directory (`<state>/context/<hash>.json`), so they survive between
calls and between processes. A call without a session, or an engine without a
state directory, has no facts: the counts are zero and the references are empty
lists. The call of `context` is not recorded, so that it does not replace the
facts it shows.

## Parameters

`context` has no parameters.

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `map` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Summarize the session:

```nurt example
context
```

List the calls that failed:

```nurt example
@failed |> first 5
```

List the files the session changed, by path:

```nurt example
@changed |> sort path |> first 20
```

## Errors

`context` fails with no error of its own: a fact the engine cannot read is
absent from the result.

## Related

`session`, `session.changes`, `session.summary`, `jobs`, `history`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
