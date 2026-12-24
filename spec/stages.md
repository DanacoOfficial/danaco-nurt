<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/stages.md -->
<!-- Responsibility:   Documents Stage interface. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Stage interface

This document specifies how a command of the Nurt language is implemented
and executed. The Rust form of the contract is the module `stage` of the crate
`nurt-contracts`; clock and host facts are in the module `env`. An
implementation of the language in another programming language follows the
same steps and the same rules.

## 1. Execution steps

A pipeline is executed in fixed steps. Steps 0 to 4 have no effect in the
world. The step number appears in error positions as text.

| Step | Name | What happens | Effect in the world |
|---|---|---|---|
| `0` | parse | text is corrected and parsed into the surface tree | none |
| `1` | bind | the surface tree is bound to the catalog; static checks of every stage | none |
| `2` | read | sources and transforms produce records; file records carry `etag` | reads only |
| `3` | check | checks before the effect (`assert`) | none; failure changes nothing |
| `4` | plan | the effect stage computes its targets and the planned effect; `preview` ends here | reads only |
| `5` | apply | the effect stage changes the world through a trash transaction | change |
| `5a` | after | stages after the effect read the records of the effect | none |
| `6` | verify | the `verify` pipeline runs; failure rolls the effect back | rollback |
| `7` | report | the effect report is built | none |

## 2. Dispatch by phase

The binder assigns every bound stage a phase. The phase selects the interface
the executor calls:

| Phase | Step | Interface |
|---|---|---|
| `source`, `transform` | 2 | `ReadStage::execute` |
| `check` | 3 | `ReadStage::execute` |
| `mutate`, `run` | 4 | `EffectStage::plan` |
| `mutate`, `run` | 5 | `EffectStage::apply` |
| `after` | 5a | `ReadStage::execute` |
| `verify` | 6 | executor |

A command implementation (`StageImpl`) provides the read interface, the
effect interface or both. A command whose effect depends on an argument (one
action reads, another changes) provides both; the binder assigns the phase
from the arguments.

`StageImpl::check` runs in step 1, after binding, with access to the catalog
specification, the host facts and the configuration only. It may reject
arguments that the catalog types cannot express and reports static facts
(`StaticInfo`): whether the stage waits, network endpoints it will contact,
external programs it will start, paths it names, and command-specific
details. These facts are returned by the check of a program without executing
it, so that an embedding application can apply its own rules before
execution.

## 3. Registry

One command may have several implementations, for example `remove` for file
entries, for document items and for jobs, supplied by different crates. Each
implementation describes itself with a `StageDescriptor`: the command name,
whether it can start a pipeline, and the record kinds it accepts. The registry
selects the implementation by command name and by the record kind declared by
the catalog for the output of the previous stage. When no implementation
accepts that kind, binding fails with `E_TYPE` and the list of accepted kinds.
A stream whose records have kinds handled by different implementations fails
with `E_TYPE` when the first record of another kind reaches the stage; the
program is split by the caller.

## 4. Records and streams

Records flow between stages in a `RecordStream`, a lazy iterator of
`Result<Record>`:

* A stage pulls records from its input only as needed. A pipeline therefore
  holds the whole input in memory only when a stage must (for example `sort`,
  `last`, `group`); such a stage collects with a bound, and exceeding
  `limits.max_records` fails with `E_LIMIT`. Records are never dropped
  silently.
* An error item ends the program. A stream yields nothing after its first
  error.
* Items skipped without an error (an unreadable entry during a listing, an
  unavailable log channel) are recorded as notable entries of the report
  through the context; they do not end the program.
* The output of a stage is records, a single value (for example the result of
  `count`) or nothing. It may carry a header record describing the whole
  stream (for example `test_run` in front of `test_result` records), the order
  of the stream known to its producer (so that a following `sort` by the same
  keys does not collect the stream) and a presentation hint for the text
  renderer (`tree`, `sizes`). Pass-through stages keep the header, order and
  hint.

## 5. Arguments

A stage receives its bound arguments in signature order. Every parameter of
the signature is present; defaults inserted by the binder are marked.
Literal values, defaults and references to named results are evaluated before
the stage runs. Per-record expressions are evaluated by the stage for each
input record through the evaluator of the context. Pipeline arguments (the
check of `verify`, `write from:`) are run through the pipeline runner of the
context.

## 6. Effect stages

An effect stage (a change, an external action or a launched program) has two
steps.

### Plan (step 4)

The stage consumes its input, records the entity tag of
every target as read, and returns an effect plan: the planned changes with
differences, notable effects and irreversible effects known in advance,
records describing an effect without file targets (for example the command
line and directory of a program), whether the operation is bulk, and private
state of the implementation. The plan step may read the world, including
read-only network requests needed to compute the plan; it creates, changes,
sends and starts nothing. A preview reports the plan and stops. The same plan
is used by the apply step, so a preview shows exactly the targets that an
execution changes. The private state holds what is needed to produce new
content, not the content itself.

### Apply (step 5)

The executor admits the operation and opens a trash
transaction. The stage receives the plan and the transaction; every change of
user data goes through the transaction: all targets are declared and their
previous state is preserved before the first change, then the changes are
applied and the trash checks entity tags (`E_STALE` on mismatch). Effects
outside the file system are marked irreversible on the transaction. The stage
never commits; the executor commits on success and rolls back on failure or
cancellation. The stage returns the records of the effect (`effect`, `exec`,
`job`, …), the changes as applied and the notable and irreversible effects
observed. The returned records do not borrow the transaction.

When a launched program continues in the background after its `wait`, the
outcome is marked detached and holds a `job` record; the stages after the
effect are not run.

## 7. Stages after the effect

The stages allowed after the effect (`assert`, `filter`, `select`, `first`,
`last`, `skip`, `count`, `sort`, `group`, `lines`, `parse`, `split`, `join`) are read
stages executed in step 5a on the records of the effect. They never change the
world. A failed `assert` in step 5a reports `E_ASSERT` with step `5a` next to
the full effect report; the effect is not rolled back. Only `verify` (step 6)
rolls back. A change gives one record `effect` whatever the number of its
targets; when that record states `targets` and holds no run of a program
(`exec`, `job`, `test`), the conditions `count` and `paths` of `assert` check
the number of targets and the distinct paths of its changes, so a change
without targets does not meet `count: 1`. The stage `count` returns the number
of records. `lines` accepts the record `exec` of a finished run and reads the
file of its standard output (`stdout_file`, or `output_file` when the streams
are merged).

A pipe of programs is one effect stage. Its plan step resolves every program
and the redirections; its apply step starts all programs before it waits for
the first one. The standard output of each program reaches the standard input
of the next through a bounded channel, so a slow reader stops the writer and
the memory of the console does not depend on the size of the stream; no file
holds the stream. The files of `stdout`, `stderr` and `tee` are targets of the
change detection of the run: their previous content is preserved before the
first program starts and the entry of the trash restores it. The record of
the effect is one `exec` that lists every program in `stages` and their
statuses in `pipe_status`.

A `verify` that ends a `steps` block or a script is the step 6 of the whole
block. The executor commits the one entry of the block, runs the check on its
effect and, when the check fails, rolls the committed entry back from the
trash exactly as it does for the `verify` of one pipeline; the error is
`E_ROLLED_BACK` with the cause of the check and the difference of the changes
that were rolled back. Without a `check` the check is `project.check` of the
project of every changed file; before the first change the executor plans the
steps to learn their targets and ends with `E_MISSING_PARAM` when no project
holds any of them.

## 8. Execution context

A stage reaches the world only through its execution context:

| Facility | Purpose |
|---|---|
| file system | read-only access to files; writes go through the transaction only |
| trash store | the trash commands (`history`, `undo`, `redo`, `trash.*`) |
| clock | wall time, monotonic time, waiting |
| host | host facts and the environment of the engine process |
| configuration, request options | effective settings and options of the call |
| cancellation, deadline | cooperative cancellation and the time limit of the program |
| limits | records held in memory, size of text files, threads |
| state directory | spool, jobs and caches of the engine |
| evaluator, pipeline runner | per-record expressions and pipeline arguments |
| services | registry of the services of other command groups (documents, source code, programs, file listing, repository queries, text codecs, file holders, review rules); a service is absent when its group is not loaded |
| extensions | further shared objects registered by type |
| frame | index, command and step of the running stage, and the demand of the rest of the pipeline |
| events | progress and output of launched programs |
| notes | notable entries of the report |

### Demand

The context tells a stage what the rest of the pipeline needs:
the fields used later (expensive fields that are not used may be left out),
whether records of files must carry `etag` (an effect stage or an entity-tag
check follows), and how many records are used later (the stage may stop
early). The output must be correct for any demand.

### Services

When a service is absent, the stage degrades as its command
documentation describes (for example a plain view instead of an outline) and
records a notable entry; it does not fail.

### Environment

Stages read environment variables only through the host of
the context, never from the process directly, so that an embedding
application can give each execution its own environment and tests can
substitute it.

## 9. Cancellation and limits

Cancellation is cooperative. The context holds a cancellation token shared by
all stages of one execution; child tokens are cancelled with their parent and
can also be cancelled on their own (for example one background job). The first
reason wins:

| Reason | Error |
|---|---|
| requested by the caller | `E_CANCELLED` |
| time limit of the program | `E_TIMEOUT` |
| resource limit | `E_LIMIT` |
| engine shutdown | `E_CANCELLED` |

A stage calls the checkpoint of the context in long loops and before blocking
work; the checkpoint fails when the token is cancelled or the deadline has
passed (and then cancels the token with the time-limit reason). Wrapping a
stream with the checked adapter performs the checkpoint before every pull.
Waiting uses the clock of the context and never extends past the deadline. A
virtual clock completes waits immediately, which makes time limits testable
without waiting.

Cancellation during step 5 rolls the transaction back. Cancellation before
step 5 has no effect in the world.

## 10. Events

Events are delivered while a program executes. Every event has its type in
the member `t`:

| `t` | Content |
|---|---|
| `progress` | `command`, `phase`, `done`, `total`, `bytes`, `message` |
| `job.started` | `id`, `label`, `command`, `cwd`, `pid`, `started` |
| `job.output` | `id`, `stream` (`stdout`, `stderr`), `cursor`, `lines`, `bytes` |
| `job.progress` | `id`, `percent`, `line` |
| `job.finished` | `id`, `state` (`exited`, `failed`, `stopped`, `timed_out`), `exit_code`, `signal`, `elapsed`, `output_file`, `changes`, `stdout_tail`, `stderr_tail`, `op` |
| `log` | `level`, `message`, `source` |

The event `progress` of the verification commands reports what a long check
has done, so that the caller needs neither to poll nor to read the output:

| `command` | `phase` | `done` and `total` | `message` (examples) |
|---|---|---|---|
| `test.run`, `test.failed` | `tests` | tests that ended; tests in all, from the history of earlier runs, when known | `41/118 tests · 2 failed · elapsed 12s · est. 30s` |
| `analyze.check` | `checks` | checks that ended; checks planned | `lint 2/4 checks · elapsed 9s · est. 24s` |
| `analyze.format` | `formatters` | formatters that ended; formatters planned | `prettier 1/2 formatters · elapsed 3s` |
| `project.check` | `step` | steps that ended before the step that runs; steps of the plan | `project.check step 2/4 build · elapsed 14s · est. 41s` |

`message` is the counts, the time since the start (of the check, for
`project.check`) and, when the history of earlier runs of the same key has
passed runs, the estimated total time. When the counts are not known (a test
framework that writes its report when it ends), `done` and `total` are the
elapsed and the estimated time in seconds. The program of a test run or of a
step of `project.check` emits the event at most once every 2 seconds and only
when the share done moved by 5 percent or more (when the share is not known,
when the counts changed); `analyze.check`, `analyze.format` and the start of a
step of `project.check` emit one event for each unit. The same line, with the
state of the job in front, is `progress_line` of the `job` record.

Every launched program has a job identifier from its start, so the same
events describe a program that finishes in the foreground and one that
continues in the background. The engine adds a sequence number, the time and
the request identifier when it delivers an event to the embedding
application. Emitting an event never blocks the execution for long; event
sinks buffer and deliver events in order.

## 11. Clock and host

The clock provides wall time (nanoseconds since the Unix epoch, UTC), a
monotonic time that includes suspend and never decreases, the readings of all
clocks at one moment (wall time, boot identifier, monotonic time with and
without suspend, used by the trash to measure the age of entries) and
cancellable waiting.

The host provides stable facts (operating system, version, architecture, host
name, account, home and temporary directories, path notation, local time
rules, locale, number of processors) and the environment variables of the
engine process. Values that change while the program runs are read by the
commands that report them.

## 12. Concurrency

The interface is synchronous. Every interface is safe to share between
threads; record streams can be moved between threads. A stage may use up to
`limits.threads` threads for parallel work and must produce its records in a
deterministic order regardless of scheduling.

## 13. Server stages

A server stage is an effect stage that does not return until it is stopped:
`http.serve` binds an address, accepts connections and answers requests, with
`waits` set in its static information and an irreversible effect of kind
`network` in its plan. It follows these rules.

**Event model.** The stage runs a request-handling loop on the thread that
applies it. The loop takes one unit of work at a time from a queue: an HTTP
request, or a WebSocket event (`open`, `text`, `binary`, `close`). For each unit
it runs the pipeline argument of the call that is named for it (`handler` for
requests, `websocket` for the events of the WebSocket endpoint) with the unit as
the only input record, through `ExecCtx::pipelines`, and turns the records that
the pipeline returns into the answer. The pipelines of one call therefore never
run at the same time and always see the context of the execution. `on_listen`
runs once, before the first unit, with the record of the bound address.

**Connections.** Reading, writing and file transfer happen on connection
threads, which only parse and write bytes and hand work to the loop. The number
of connection threads is bounded by the parameter `max_connections` and not by
`limits.threads`, because they wait for the network and do not compute. A
connection thread never runs a pipeline.

**Limits.** Every wait and every size has a limit that the call can set: the
head of a request (32 kilobytes and 100 headers), the body (`max_body`), a
response held in memory (`max_response`), a WebSocket message (`max_message`),
the connections served at once (`max_connections`), the requests of one address
per minute (`rate_limit`), the time to read a request and write a response
(`request_timeout`) and the time a pipeline may run for one unit
(`handler_timeout`). A request over a limit is answered with the status of the
limit (413, 429, 431, 503 or 504) and never reaches a pipeline.

**Stop.** The stage stops when the execution is cancelled (it ends with the
error of the cancellation), when `duration` has passed or when `max_requests`
responses were written. It then refuses new connections, finishes the queued
units for at most five seconds, closes the remaining connections and returns one
`map` record with the counters of what it did and the reason of the stop. No
thread outlives the call.

**Failure of a pipeline.** A pipeline that fails answers its unit with the status
500, or 504 when it ran out of time, and the message of the error goes to a log
event of the call, never to the client. The server keeps serving.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
