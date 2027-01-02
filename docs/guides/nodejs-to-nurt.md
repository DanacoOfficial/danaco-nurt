---
name: nodejs-to-nurt
description: The forms of Nurt for what a Node.js script does with files, data, programs, time, the network, events and the standard input, and what has no counterpart.
commands: [read, write, list, find, info, create, remove, copy, move, hash, set, query, run, jobs, stop, sleep, environment, host, processes, schedule.create, http.request, http.download, http.serve, ws.connect, network.resolve, watch, stdin, assert]
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/nodejs-to-nurt.md -->
<!-- Responsibility:   Guide: the forms of Nurt for what a Node.js script does with files, data, programs, time, the network, events and the standard input, and what has no counterpart. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# nodejs-to-nurt

This sheet states, for what a Node.js script does, the form of Nurt that does the same. The paths are those of a Linux host. A Nurt program is a pipeline of typed records, so a form returns records that the next stage reads, and a change to the files goes through the trash and can be undone with `undo`.

## Files and directories

Nurt reads and changes files with commands, not with functions of a module. A path is always written as text in quotation marks, absolute, with `/` as the separator, and a relative path needs the call parameter `base`.

| Node.js | Nurt |
|---|---|
| `fs.readFileSync(p, 'utf8')` | `read "/home/user/a.txt"` |
| `fs.writeFileSync(p, text)` | `write "/home/user/a.txt" "text"` |
| `fs.appendFileSync(p, text)` | `write "/home/user/a.log" "line\n" mode: append` |
| `fs.readdirSync(d)`, `fs.statSync(p)` | `list "/home/user/app"`, `info "/home/user/a.txt"` |
| `fs.mkdirSync(d, { recursive: true })` | `create "/home/user/out" type: directory` |
| `fs.cpSync(a, b)`, `fs.renameSync(a, b)` | `copy "/home/user/a" to: "/home/user/b"`, `move "/home/user/a" to: "/home/user/b"` |
| `fs.rmSync(p, { recursive: true })` | `remove "/home/user/build"` |
| `glob('**/*.js')` | `find "/home/user/app" glob: "**/*.js" type: file` |
| `crypto.createHash('sha256')` over a file | `hash "/home/user/a.tar.gz"` |

## Data in JSON and other formats

Structured files are read by key path and changed in place, with the layout and the comments of the file kept. `query` runs an expression in the syntax of `jq` on a document and works on JSON, YAML, TOML and CSV alike.

```nurt
read "/home/user/app/package.json" key: "scripts.test"
set "/home/user/app/package.json" key: "version" value: "1.2.0"
query ".dependencies | keys" path: "/home/user/app/package.json"
```

| Node.js | Nurt |
|---|---|
| `JSON.parse(fs.readFileSync(p))` | `read "/home/user/a.json"` |
| `obj.a.b` | `read "/home/user/a.json" key: "a.b"` |
| write a changed object back | `set "/home/user/a.json" key: "a.b" value: 1` |
| `JSON.stringify(obj)` to a file | `write "/home/user/a.json" format: json` with the records of a pipeline |

## Programs and processes

`run` starts a program with a list of arguments and never through a shell, so no argument is split or expanded. The result is one record with the exit code and the output, and a non-zero exit code is data; it stops the lines after the `run`, unless its line ends with `|> assert exit_code: ..`.

```nurt
run ["npm", "test"] cwd: "/home/user/app" env: {"CI": "1"} timeout: 10m |> assert exit_code: 0
```

| Node.js | Nurt |
|---|---|
| `child_process.spawnSync(cmd, args)` | `run ["cmd", "arg"]` |
| `{ cwd, env, timeout }` | `cwd:`, `env:`, `timeout:` |
| `spawn(...)` that is not awaited | `run [...] background: true`, then `jobs` |
| `child.kill()` | `jobs state: running \|> stop` |
| `process.env.HOME` | `environment "HOME"` |
| `os.hostname()`, `os.platform()` | `host` |
| `ps`, `process.pid` | `processes "node"` |

## Concurrency, time and cancellation

There is no `async` and no `await`: a task is a program in the background, and one pipeline runs its stages in order. `jobs` collects the results of several tasks in one step, and `each ... parallel:` runs a block for several records at once. The guide `parallel-tasks` has the whole table.

| Node.js | Nurt |
|---|---|
| `await Promise.all(tasks)` | `jobs ["j1", "j2"] until: all_finished wait: 10m` |
| `Promise.race(tasks)` | `jobs ["j1", "j2"] until: any_finished wait: 10m` |
| `setTimeout(f, 5000)` | `sleep 5s` |
| `setInterval(f, 60000)` | `schedule.create "tick" every: 1m action: (...)` |
| `AbortSignal.timeout(ms)` | `timeout:` of `run`, `wait:` of `jobs` |

## HTTP, WebSocket and names

The client and the server are commands of the group `network`. A status of 404 or 500 is a record, not an error. The server answers with files of a directory and with pipelines that receive each request as a record.

```nurt
http.request "https://api.example.com/items" method: post json: {name: "demo"}
http.serve 8080 root: "/home/user/www" handler: (filter path == "/health" |> select status: 200 body: "ok")
ws.connect "ws://localhost:8080/ws" send: "hello" receive: 1
```

| Node.js | Nurt |
|---|---|
| `fetch(url)` | `http.request "https://example.com"` |
| `fetch(url).then(save)` | `http.download "https://example.com/a.zip" "/home/user/a.zip"` |
| `http.createServer(handler)` | `http.serve 8080 handler: (...)` |
| `new WebSocket(url)` | `ws.connect "wss://example.com/ws"` |
| `dns.resolve(name)` | `network.resolve "example.com"` |

## Events and the standard input

A file that changes is an event that Nurt reads from `watch`, and the data that a pipe sends to the program is the records of `stdin`. Both are lazy streams: a stage after them sees each record when it arrives, and `count`, `duration` and `timeout` bound the wait.

```nurt
watch "/home/user/incoming" events: [create] glob: "*.csv" count: 1 duration: 1h |> select path
stdin as: json |> filter status != "ok" |> select id status
```

| Node.js | Nurt |
|---|---|
| `fs.watch(dir)`, `chokidar.watch(dir)` | `watch "/home/user/dir"` |
| `process.stdin` read to the end | `stdin as: text` |
| `readline` over `process.stdin` | `stdin` (one record for each line) |
| `process.stdin` as a JSON array | `stdin as: json` |

## Packages, tests and native code

A package of Nurt is an extension: a directory, an archive, an address or a registry entry, verified by digest and signature and recorded in a lock file. A test is a function whose name starts with `test_` in a file `NAME.test.nurt`. A function of a native library is declared in the manifest of an extension, and every call of it is reported as an irreversible external effect.

| Node.js | Nurt |
|---|---|
| `npm install pkg` | `nurt ext install NAME` |
| `npm ci` | `nurt ext install` with the lock file |
| `npm update` | `nurt ext update` |
| `node --test` | `nurt test` |
| `ffi-napi`, a native add-on | a native extension with `[stage.call]` |

## What has no counterpart

Nurt is not a general language for programs of any size, and the forms below do not exist. Where JavaScript is needed, a program of the language runs it as a program with `run ["node", "script.js"]`.

| Node.js | In Nurt |
|---|---|
| `async`, `await`, `Promise`, the event loop | background jobs and `jobs`; the loop of `http.serve` runs one pipeline at a time |
| `EventEmitter`, streams of bytes | records and stages; `watch` and `stdin` are the sources of events and of input |
| modules of npm in a program | extensions; the packages of npm run as programs with `run` |
| objects with methods, classes | records and the functions `define` |
| `require`, `import` of JavaScript | `run` of the program, or a recipe |

Every example above is a form of the catalog, and `nurt migrate` and the correction of the command line translate the forms of bash and PowerShell, not those of JavaScript.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
