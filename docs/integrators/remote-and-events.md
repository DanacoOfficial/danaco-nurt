<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/integrators/remote-and-events.md -->
<!-- Responsibility:   Documents Remote instances and events. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Remote instances and events

## Syntax trees for another device

A host that runs programs on another machine (a server, a container, a device) parses the program locally and sends the syntax tree:

1. `parse` on the local console returns the tree `nurt-ast/1` after correction.
2. The host applies its policy with `check` on the same program.
3. The host sends a request with `ast` to the remote instance over its own transport (SSH, a socket, a message queue) to `nurt serve` running there:

<!-- schema: request -->
```json
{
  "nurt": "1.0",
  "ast": {
    "nurt": "1.0",
    "program": {
      "statements": [
        {
          "t": "pipeline",
          "head": {
            "t": "stage",
            "name": "list",
            "args": [{"value": {"t": "text", "v": "/srv/app"}}]
          },
          "stages": []
        }
      ]
    }
  },
  "options": {"base": "/srv/app", "session": "s-17"}
}
```

The remote instance does not correct the tree again, so the program that runs is the one the policy checked. A tree with a newer version than the instance supports is rejected with `E_AST_VERSION`, which lists the unknown nodes. The connection, authentication and the choice of the device belong to the host.

## Events

`nurt serve` sends notifications `nurt/event` without an `id`; the parameters are the document `nurt-event/1`, which `libnurt` also passes to `nurt_event_cb`. Each event has `t` (type), `seq` (from 1, within the execution), `time` and, when the request has an identifier, `request`.

| Type | Content |
|---|---|
| `exec.started` | `ast_hash`, `effect` |
| `exec.finished` | `status`, `error` |
| `progress` | `command`, `phase`, `done`, `total`, `bytes`, `message` |
| `job.started` | `id`, `label`, `command` (list of strings), `cwd`, `pid`, `started` |
| `job.output` | `id`, `stream` (`stdout`, `stderr`), `cursor`, `lines`, `bytes` |
| `job.progress` | `id`, `percent`, `line` |
| `job.finished` | `id`, `state` (`exited`, `failed`, `stopped`, `timed_out`), `exit_code`, `signal`, `elapsed`, `output_file`, `changes`, `summary`, `stdout_tail`, `stderr_tail`, `op` |
| `log` | `level`, `message`, `source` |

`summary` of `job.finished` is optional and holds the verdict of the job in one line: the identifier, the final job state (`exited`, `failed`, `stopped`, `timed_out`, `stalled`, `limit` or `lost`), the exit code (`exit 101`) or, for a job ended by a signal, the signal (`signal kill`), and, when the output of a recognised tool was found, the tool with its numbers of errors and warnings. The parts are separated by ` · `, for example `j3 failed · exit 101 · cargo 3 errors, 1 warnings` or `j4 exited · exit 0`. A client that shows the end of a background job shows this line instead of reading the job; `id` and `output_file` locate the job and its output file. The field is absent from events of earlier versions, so a client must accept events without it.

`stdout_tail` and `stderr_tail` of `job.finished` hold the last lines of the standard output and of the standard error of the job (at most 20 lines each, at most 8192 bytes of text together); `op` is the number of the operation of the log that holds the file changes of the job, which `undo` takes. The three fields are absent when empty, so a client must accept events without them.

### Notifications about jobs in the MCP server

The MCP server of the crate `nurt-mcp` sends the events of a job to the client that started it, so that an agent that started a background job learns that it ended without polling. The setting `mcp.notify_jobs` (boolean, default `true`, not a key of a project file) turns it on; `false` turns it off. With the setting on:

- `job.started` and `job.finished` of a job that is still running when the call that started it returns are sent as `notifications/message` with the logger `nurt.job` and the level `notice`, also after the call has ended. A job that ends before its call returns is part of the result of the call and is not announced.
- The `data` of `job.started` and of `job.finished` is an object of one shape. The common fields are `text` (one line of at most 200 characters: `<id> started`, with ` · <label>` when the program has a label, for the start; for the end the verdict, `summary` of `job.finished`, for example `j3 failed · exit 101 · cargo 3 errors, 1 warnings`, or, when the event has none, the identifier, the final state and the exit code or signal), `job` (the job identifier of Nurt, for example `j3`), `state` (`running` for the start; `exited`, `failed`, `stopped`, `timed_out` or `ended` for the end), `program` (the name of the program without its directory and arguments), `label` (`null` without a label) and `started` (the time of the start). The end adds the result of the job, so that the agent needs no further call: `elapsed_ms`, `exit_code`, `signal`, `stdout_tail` and `stderr_tail` (the last lines of the streams: at most 20 lines each and at most 300 characters in a line; a longer line ends with `…`), `changes` (the number of detected file changes), `op` (the number of the operation that `undo` takes; `null` when the run recorded no change) and `output_file`. `jobs "j3" view: result` returns the full result.
- A connection receives only the jobs started through it: one stdio connection, or one HTTP session. On the HTTP transport the notifications are sent on the stream opened by `GET /mcp`; a session without that stream does not receive them.
- The notifications are sent until the client chooses a level with `logging/setLevel`; a level above `notice` then stops them. A job that ends after the client disconnected or the session was closed causes no error and no delay.
- The notification is queued without waiting: a client that does not read its notifications loses the surplus ones, never the result of a call.

Whether a notification reaches the model depends on the MCP client: many clients log `notifications/message` for the user and do not add it to the context of the model. A flow that must not depend on the client reads the job with `jobs`.

A notification in the stream of `nurt serve`:

<!-- schema: rpc -->
```json
{
  "jsonrpc": "2.0",
  "method": "nurt/event",
  "params": {
    "seq": 3,
    "time": "2026-11-22T10:15:02Z",
    "request": "7",
    "t": "job.output",
    "id": "j-4",
    "stream": "stdout",
    "cursor": "o-120",
    "lines": ["compiling", "linking"],
    "bytes": 17
  }
}
```

The same event as the parameter of `nurt_event_cb`:

<!-- schema: event -->
```json
{"seq": 4, "time": "2026-11-22T10:15:09Z", "request": "7", "t": "exec.finished", "status": "ok", "error": null}
```

A program started with `run ... background: true` returns a `job` record at once. The host follows the job through the events or reads its output incrementally with `jobs <id> since: <cursor>`; `stop`, `retry` and `remove` act on the job. Subscriptions, filtering of output lines and delivery of events to the context of the model belong to the host.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
