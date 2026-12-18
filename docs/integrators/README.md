<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/integrators/README.md -->
<!-- Responsibility:   Documents Integrator guide. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-18 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Integrator guide

Reference for hosts that give an AI agent the `nurt` tool: agent runtimes, SDK integrations, editors and services that run Danaco Nurt on behalf of a model.

| Page | Content |
|---|---|
| [Interfaces](#interfaces) | `nurt serve`, the C ABI and the MCP server |
| [Tool definition](tool-definition.md) | `nurt schema tool`, formats, rules per platform, command groups loaded on demand |
| [Tool calls](tool-calls.md) | arguments and requests, corrections and `accept`, pages and cursors |
| [Policy](policy.md) | host policy with `check` and `preview`: forbidden commands, allowed directories, HTTP targets |
| [Remote instances and events](remote-and-events.md) | sending syntax trees to another device, events of background jobs |
| [Versions and compatibility](versioning.md) | format versions, protocol negotiation, compatibility rules |

Examples for model SDKs and agent frameworks: `integrations/examples/`.

## Interfaces

| Interface | Transport | Use | Events | Isolation |
|---|---|---|---|---|
| `nurt serve --stdio` | JSON-RPC 2.0 (`nurt-rpc/1`) over standard input and output of a child process | agent runtimes and services; one process per session or workspace | notifications `nurt/event` in the same stream | separate process; a crash of the console does not stop the host |
| `nurt serve --socket <path>` | reserved for a transport over a Unix domain socket or a named pipe; the option is recognised and ends with exit code 3 in every build of release <!-- current-version -->0.1.13<!-- /current-version --> | none; connect with `nurt serve --stdio` | none | none |
| `libnurt` (`nurt.h`) | C ABI in the host process | short calls without effects: `nurt_check`, `nurt_describe`, `nurt_correct`; hosts without child processes | callback `nurt_event_cb` | none; a fault in the library stops the host |
| `nurt mcp --stdio` | Model Context Protocol over standard input and output | MCP clients: desktop and editor assistants, frameworks with MCP support | MCP notifications | separate process |
| `nurt mcp --http <address>` | Model Context Protocol, streamable HTTP | a server shared over the network | MCP notifications | separate process |

The `nurt mcp` subcommand is present in builds that link the feature `mcp`; a build without it reports the subcommand as unavailable. `nurt serve` is present in every build. Framing, methods, lifecycle, events and error codes of `nurt serve` are defined in [`docs/reference/serve-protocol.md`](../reference/serve-protocol.md); this guide does not repeat them.

Selection:

1. A host that runs its own agent loop uses `nurt serve --stdio`. It supervises the child process: it restarts the process after an exit and fails the requests in progress with a call error. The trash is on disk, so a restarted console recovers completed operations.
2. A host that only analyses programs (policy, highlighting, correction) can call `libnurt` in process.
3. A host that already speaks MCP starts `nurt mcp`; no code is needed.

The language bindings (`bindings/`) wrap `nurt serve` and `libnurt` with the same API in Python, TypeScript, Go, Java and .NET.

Every interface accepts the request envelope `nurt-request/1` and returns the response `nurt-response/1` with the effect report `nurt-report/1`. Errors of the language (an unknown command, a failed assertion) are part of the report; call errors (malformed JSON, an unknown method, a stopped process) are errors of the interface.

## Backends of the bindings

Every binding (Python, Node.js, Go, Java and .NET) reaches the engine by one of two backends. The process backend starts `nurt serve --stdio` as a child process and speaks `nurt-rpc/1` with it; it runs every command of the console, with the isolation of a separate process, and is present in all five bindings. The library backend calls `libnurt` in the process of the host through the C ABI; it has no child process and no start time, and a fault in the library stops the host.

Variants of the library. `crates/nurt-ffi` builds the library with the default feature `full`: the language front end and every command group of the console, as the releases ship it. A smaller variant is built with `--no-default-features` and the features that it keeps: `language` (parsing, binding and running of programs) and the groups `code`, `directory`, `documents`, `extensions`, `git`, `log`, `network`, `remote`, `schedule` and `verify`. A command of a group that a variant leaves out stays in the catalog and reports that it has no registered implementation; a variant without `language` answers every request that needs a program with `E_UNSUPPORTED`. The interface of the library (`nurt.h`) is the same in every variant.

| Binding | Default | Process backend | Library backend |
|---|---|---|---|
| Python | `auto`: the library when it is present and compatible, otherwise the process | `Nurt(backend="process")` | `Nurt(backend="library")` through `ctypes`; the platform wheels hold the library |
| Node.js | `auto`: the library when the addon is found and loads, otherwise the process | `backend: "process"` | `backend: "library"`: the Node-API addon `nurt.node` of the platform package |
| Go | `process` | pure Go, any target | `library` with the build tag `nurt_cgo` and `libnurt` registered with `pkg-config` |
| Java | `AUTO`: the library when `nurt-ffm` is present and compatible, otherwise the process | `BackendKind.PROCESS` | `BackendKind.LIBRARY` with the artifact `pl.danaco-group:nurt-ffm` (Java 22 or later) |
| .NET | `Auto`: the library when `libnurt` is found and implements interface version 1.x, otherwise the process | `Backend = Process` | `Backend = Library` |

Which backend to choose:

1. A host that runs commands that change files or run programs uses the process backend. Up to 0.1.9 the library of the engine had no frontend of the language in a production build, so a command that needs a program failed there with `E_UNSUPPORTED`; from 0.1.10 `libnurt` carries the frontend of the executable, and the process backend remains the one that keeps a fault of the engine out of the host.
2. A host that only analyses programs (`check`, `parse`, `correct`, `describe`, `print`) and cannot start a child process uses the library backend. Both backends report the language errors the same way, and the binding cases of `conformance/bindings` run on both.
3. With `auto` a binding takes the library when it is usable, so a host that needs the complete engine sets the process backend explicitly.
4. The library is looked up in `NURT_LIBRARY` and in the platform package; the executable in `NURT_EXECUTABLE`, in the platform package and in `PATH`.

The conditions under which a release offers the library backend as equal to the process backend, and the cases that the steps of the bindings run today, are in [library-acceptance.md](library-acceptance.md).

## Calls to `nurt serve`

A request is a JSON-RPC 2.0 message of `nurt-rpc/1`; `check` takes the same parameters as `run`. Methods, parameters and results are listed in the [protocol reference](../reference/serve-protocol.md):

<!-- schema: rpc -->
```json
{"jsonrpc": "2.0", "id": 1, "method": "check", "params": {"nurt": "1.0", "program": "list \"/home/user/app\""}}
```

A call error replaces the result with the `error` object; the codes and their mapping to the statuses of the C ABI (`-32000` minus the status) are defined in the protocol reference:

<!-- schema: rpc -->
```json
{"jsonrpc": "2.0", "id": 2, "error": {"code": -32002, "message": "the call was cancelled", "data": {"status": "NURT_E_CANCELLED"}}}
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
