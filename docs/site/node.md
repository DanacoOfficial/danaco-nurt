---
title: Node.js programs
order: 13
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/node.md -->
<!-- Responsibility:   Documents Node.js programs. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-24 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Node.js programs

The `node` personality of the executable runs JavaScript with the API of
Node.js on an embedded engine (QuickJS-ng), without an installed `node`. The
personality is selected by the name under which the executable starts (`node`
or `nodejs`), by the environment variable `NURT_PERSONALITY=node`, or by the
subcommand `nurt node`.

This page describes starting a program, the reported version, the exit
codes, the behavior of the event loop and the state of the modules of the
Node library.

## Running a program

| Form | Effect |
|---|---|
| `node` | Starts the interactive session on a terminal, with previews, completion and the commands `.load`, `.save` and `.editor` |
| `node file.js [arguments]` | Runs the file as a script. `process.argv` holds the executable, the absolute path of the file and the arguments |
| `node -e "code"` | Runs the code; `process.argv` holds the executable and the arguments |
| `node -p "expression"` | Runs the code and prints the completion value |
| `node -` | Reads the code from the standard input |
| `node -c file.js` | Checks the syntax of the file and exits with code 0 or 1 |
| `node -v`, `node --version` | Prints the version |
| `node -h`, `node --help` | Prints the options |

A first line that starts with `#!` is ignored. The code of `-e`, `-p` and the
standard input is CommonJS unless `--input-type=module` is given.

## Options

| Option | Value | Default | Effect |
|---|---|---|---|
| `--stack-size=n` | KiB | 984 | Limit of the stack of the script |
| `--max-old-space-size=n` | MiB | 2048 | Limit of the memory of the engine |
| `--unhandled-rejections=mode` | `throw`, `strict`, `warn`, `none`, `warn-with-error-code` | `throw` | Handling of a promise that is rejected without a handler |
| `--env-file=file` | path | none | Sets the variables of the file that the environment does not define; repeatable |
| `--input-type=type` | `commonjs`, `module` | `commonjs` | Type of the code of `-e` and of the standard input |
| `--no-warnings`, `--no-deprecation`, `--trace-warnings`, `--trace-deprecation`, `--throw-deprecation` | none | off | Control of process warnings |
| `--title=text` | text | `node` | Initial value of `process.title` |
| `--inspect`, `--inspect-brk`, `--inspect-wait` | address | `127.0.0.1:9229` | Starts the server of the debugger; `--inspect-brk` stops at the first line of the program |
| `--cpu-prof`, `--heap-prof` | none | off | Writes the CPU profile or the heap profile when the program ends |

The variable `NODE_V8_COVERAGE` names the directory into which the program writes
its code coverage.

An option that Node does not define ends the program with the message
`node: bad option: --name` and the exit code 9. An option that needs a value and
has none ends it with code 9 as well.

## Version

`process.version` is `v26.14.0`, the newest release line with long-term support
at the time of the release. `process.versions` lists `node`, `nurt`, `quickjs`,
`modules` and `uv`. `process.platform` is `linux`, `darwin` or `win32`, and
`process.arch` is `x64` or `arm64`. `process.release.name` is `node`.

## Exit codes

| Code | Cause |
|---|---|
| 0 | The program ended normally and `process.exitCode` is not set |
| 1 | An uncaught exception, or a promise that was rejected without a handler in the mode `throw` |
| 7 | A listener of `uncaughtException` threw an exception |
| 9 | An invalid option or option value |
| `n` | `process.exit(n)`, or `process.exitCode = n` when the program ends by itself |

An exit code is reduced to eight bits on Linux and macOS.

## Event loop

The program runs on one thread with an event loop. Work is processed in this
order in every iteration:

1. Timers (`setTimeout`, `setInterval`) whose time has come.
2. Pending callbacks of operations that finished synchronously.
3. Idle and prepare handles.
4. Poll: input and output readiness, finished work of the thread pool, tasks
   from other threads and signals. The poll waits no longer than until the next
   timer.
5. Check: callbacks of `setImmediate`.
6. Close callbacks.

After every callback, and before the next one, the queue of `process.nextTick`
runs, then the microtasks of promises, and then the rejection check. A tick
callback therefore runs before a promise reaction that was queued at the same
time.

The loop ends when no referenced handle and no outstanding request remains.
`timer.unref()` and `immediate.unref()` remove a timer or an immediate from that
count, and `ref()` restores it. The thread pool has 4 threads; the environment
variable `UV_THREADPOOL_SIZE` sets another number from 1 to 1024.

When the loop ends, `process` emits `beforeExit`. A handler that starts new
work, for example a timer, keeps the program running, and the event repeats
after that work. When nothing is left, `process` emits `exit` and the program
ends with `process.exitCode`, or 0. `process.exit(n)` emits `exit` once and ends
the program at once; the loop does not run again.

### Uncaught exceptions and rejected promises

An exception that no code catches runs the listeners of `uncaughtException`.
Without a listener, the program prints the stack of the error to the standard
error stream, emits `exit` with code 1 and ends with code 1.

A promise that is rejected without a handler, and still has none after the
microtasks ran, emits `unhandledRejection`. Without a listener the mode `throw`
raises the reason as an uncaught exception. In the mode `strict` the reason is
raised even when a listener exists. In the mode `warn` a warning is printed,
in `warn-with-error-code` the exit code becomes 1 as well, and in `none` the
rejection is ignored.

### Signals

`process.on('SIGINT', handler)` and the same call for `SIGTERM`, `SIGHUP` and
the other signals of the system install a handler that runs on the loop. A
handler that is installed does not keep the program running. On Windows only
`SIGINT` can be watched.

## Undo

A program run by `nurt node`, or by the link `node` that the installation
creates, is by default one operation of the log on Linux and macOS, and one
`nurt undo` restores the files it changed. On Windows a program is not recorded.

| Change | Undo |
|---|---|
| The program itself, through `fs`, `node:sqlite` or WASI, also from a worker | Restored exactly: the previous state is kept before every change |
| A program that the script waits for (`execSync`, `execFileSync`, `spawnSync`) | Restored in its working directory, which is compared before and after that program, with the bounds of `nurt bash`; the comparisons of one script take 10 s at most in all |
| A program that runs beside the script (`spawn`, `exec`, `execFile`, `fork`) | Restored only for files given to `rm`, `mv`, `cp`, `sed -i`, `touch`, `mkdir`, `chmod` and the like; the entry says that other changes are not recorded |
| Another program in the same directory | Left alone, also when the script runs for days |

`NURT_NODE_UNDO=off` or the key `run.shell_undo = false` runs the program without
the log.

## Modules of the library

The modules of the Node library run from the JavaScript of Node.js 26.14.0 on
native bindings of Nurt:

| Module | State |
|---|---|
| `path`, `events`, `util`, `assert`, `querystring`, `punycode`, `string_decoder`, `timers`, `stream`, `readline`, `console` | available |
| `buffer`, `url` (WHATWG `URL`, `URLSearchParams`, `url.parse`), `TextEncoder`, `TextDecoder`, `atob`, `btoa` | available |
| `fs`, `fs/promises` | available |
| `os` | available |
| `process`, `process.stdin`, `process.stdout`, `process.stderr`, `tty` | available; terminals, pipes and files |
| `child_process` | `spawn`, `exec`, `execFile`, `spawnSync`, `execSync`, `execFileSync`; `node` starts this executable and a missing `/bin/sh` or `cmd.exe` starts the interpreters of Nurt |
| `net` | TCP clients and servers |
| `http`, `https`, `http2` | clients and servers |
| `tls` | TLS 1.2 and 1.3 with session resumption, tickets, revocation lists and PKCS#12 |
| `sqlite` | databases, statements, sessions, backups and user-defined functions |
| `repl` | the interactive session |
| `inspector` | `Session`, `open`, `url`; breakpoints, stepping, evaluation in a frame, the CPU and heap profiles and the heap snapshot |
| `trace_events` | the trace file and `createTracing` |
| `dns` | `lookup` and `lookupService` through the resolver of the system |
| `zlib` | deflate, inflate, raw deflate, gzip, gunzip, unzip, `crc32` |
| `crypto` | `createHash`, `hash`, `createHmac` (MD5, SHA-1, SHA-2), `pbkdf2`, `randomBytes`, `randomFill`, `randomUUID`, `getRandomValues`, `timingSafeEqual`, `createSecretKey`; ML-DSA, SLH-DSA, ML-KEM, Argon2, SPKAC and encrypted keys |

Reads of streams run on a thread per handle and writes complete
synchronously.

## Conformance

The tool `nurt-js-test262` runs the conformance suite test262 on the engine;
the file `tests/js/test262-baseline.toml` records the count of passed tests.
The script `tools/node-tests/run_node_tests.py` runs the selected tests of
Node.js with `nurt node` and writes `tests/node/status.toml`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
