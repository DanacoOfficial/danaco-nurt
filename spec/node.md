<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/node.md -->
<!-- Responsibility:   Documents Node compatibility. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Node compatibility

This specification defines how `nurt` runs JavaScript and TypeScript programs
under the names `node`, `npx` and `npm`, so that scripts, packages and tools
written for Node.js work on a machine where Node.js is not installed. It fixes
the engine, the target version of Node.js, the supported programming
interface, the package manager, the loading of native add-ons, the handling of
TypeScript files and the criteria by which the result is accepted.

The document is binding for the crates `nurt-js`, `nurt-node-lib`,
`nurt-node-bindings`, `nurt-node-resolve`, `nurt-nodehost`, `nurt-napi`,
`nurt-npm` and `nurt-js-test262`, and for the acceptance tests of release 0.1.6.

## 1. Purpose and scope

### 1.1 Function

`nurt` contains an embedded JavaScript engine with a programming interface
compatible with Node.js. The following invocations work on Linux, macOS and
Windows without an installed `node`:

1. `node file.js`, `node file.mjs`, `node file.cjs`, `node file.ts`,
   `node file.mts`, `node file.cts`, `node -e "code"`, `node -p "expression"`,
   `node -` (standard input), `node --check`, `node -r module`,
   `node --import module`, and `node` without arguments (interactive REPL);
2. `npx package args` and `npm exec`;
3. `npm run script`, `npm test`, `npm start`, `npm install`, `npm ci`, `npm ls`,
   `npm pack`, `npm init`, `npm view` (the scope is defined in section 4);
4. packages in `node_modules`, selected by the fields `main`, `exports`,
   `imports`, `type` and `bin` of `package.json`;
5. native add-ons (`.node` files) built for Node-API (section 3.7);
6. programs that start `node` themselves: scripts with the first line
   `#!/usr/bin/env node`, `child_process.spawn('node', ...)`,
   `process.execPath`, and the tools of editors.

Requirement of Danaco Official: after Nurt is installed, `node` can be
uninstalled and the existing programs and JavaScript scripts keep working.

### 1.2 Decisions

| Subject | Decision |
|---|---|
| Engine | QuickJS-NG through the crate `rquickjs` (version 0.15, which bundles QuickJS-NG 0.18.0), behind the trait `JsEngine`; V8 can be added later as a Cargo feature without a change of the Node layer |
| Native add-ons | `.node` files are loaded by a Node-API layer written in Rust (crate `nurt-napi`); `process.dlopen` no longer ends with `ERR_DLOPEN_FAILED` for a supported module |
| Node.js line | the latest long-term support line on 2026-12-03: Node.js 26 "Lithium", release v26.14.0 (section 3.1) |
| Package manager | hybrid: the built-in `nurt-npm` for the commands of section 4.2, the package `npm` executed on the engine for the other commands |
| TypeScript | type stripping, as in Node.js 26 (section 3.6) |
| Platforms | Linux, macOS and Windows, on x86_64 and aarch64, including Windows aarch64 (`aarch64-pc-windows-msvc`) |
| Node library | the directory `lib/` of `nodejs/node` at v26.14.0 is included in the repository, with an entry in `NOTICE` and an entry in `tools/ci/hygiene-allow.txt` |
| Scope of release 0.1.6 | the whole scope of this specification |

### 1.3 Exclusions

| Element | Reason |
|---|---|
| V8 log profiling (`--prof`) and the processing of its log (`--prof-process`) | both options are refused: the process ends with the message `--prof is not supported` (or `--prof-process is not supported`) and exit code 9, because no log would appear; the debugger, `--cpu-prof`, `--heap-prof`, coverage and heap snapshots work, and their functions and nodes are those of QuickJS-NG |
| The tracing of V8 (`--trace-opt`, `--trace-deopt` and similar options) | accepted without effect |
| Single executable applications (`--build-sea`, `--experimental-sea-config`) | both options are refused with the message `<option> is not supported` and exit code 9 |
| `node:vm` with full isolation of contexts, `node:v8`, `node:wasi` (outside the subset in section 3.3) | see the column "Status" in section 3.3 |
| `tls` and `https` without the component OpenSSL (the separate shared library `libnurt-openssl.so`, `libnurt-openssl.dylib` or `nurt-openssl.dll` of the branch 3.5 that the installation provides; it is absent on Linux with musl and on Windows on aarch64, it is not looked for when `NURT_OPENSSL=0`, and a file of another branch or without a required symbol is skipped): TLS 1.0 and 1.1, renegotiation, pre-shared keys, the Finished messages, the suites with CBC or without forward secrecy | rustls takes the place of the component and does not have them; a connection that needs one ends with the OpenSSL error of a failed handshake, and `renegotiate()` ends with `ERR_SSL_NO_RENEGOTIATION` |
| One `ArrayBuffer`, `Buffer` or `WebAssembly.Memory` above 2 GB | the lengths of QuickJS-NG have 31 bits; the allocation ends with a `RangeError` |
| The Asian encodings of `TextDecoder` | the tables are those of the Encoding standard; Node.js has the tables of ICU, which map a few rare characters differently |
| The short name of an era in the calendars other than the Gregorian one, and a few ranges of dates in those calendars (`Intl.DateTimeFormat`) | a date in digits has the longer name, such as `12/24/8 Reiwa` for `12/24/8 R`, and a range may repeat the era or write the clock of each date in the form of a single date; the date and the time are the same. In Burmese, Telugu, Galician and Colognian the year of the Buddhist and the Minguo calendar is that of the calendar, where Node.js writes the Gregorian one. The full date of Chakma, Kashmiri and Mongolian has another form of the name of the month |
| Shared objects: shared structs, `Atomics.Mutex` and `Atomics.Condition` (`--harmony-struct`, `--experimental-shared-…`) | the engine has no heap shared by threads; the options are not in the list of the accepted options of V8, so they end with `bad option` and exit code 9 |
| The functions of V8 behind `%Name(...)` with `--allow-natives-syntax`, apart from `%CollectGarbage`, `%IsSmi`, `%HasFastProperties`, `%HaveSameMap` and `%GetUndetectable`, which work | `%DebugPrint`, `%DeoptimizeFunction`, `%NeverOptimizeFunction`, `%OptimizeFunctionOnNextCall`, `%PrepareFunctionForOptimization` and `%WaitForBackgroundOptimization` do nothing, because the engine has no optimizing compiler; any other name, such as `%GetOptimizationStatus`, ends with a `SyntaxError` `<name> is not defined` |
| The counters of the fast calls of V8 (JIT) | do not exist; the engine has no fast API calls to count |
| Options that tune V8 (`--jitless`, `--max-semi-space-size`, `--perf-*` and similar) | accepted without effect |
| Native add-ons that call V8 or the C++ interface of Node.js (`v8::`, `node::`) | the engine has no V8; the load ends with `ERR_DLOPEN_FAILED` that names the missing symbol |
| Compilation of native add-ons (`node-gyp` needs a C/C++ compiler and Python) | not part of Nurt (section 3.7.5) |
| `corepack`, `yarn`, `pnpm` as built-in commands | run as npm packages from `node_modules` or through `npx` |
| WebAssembly values of the types `anyref` and `eqref`, memories with 64-bit addresses | the WebAssembly engine passes neither to JavaScript (section 2.3) |
| `memory.buffer` of WebAssembly during a call: a growth of the memory by the module | JavaScript that the module calls sees the new length after the return of the outer call |
| `process.memoryUsage().arrayBuffers` after a transfer to a worker thread | each thread counts the buffers of its own; the sum of the threads differs from that of V8 |
| `JSON.stringify` of a value nested 10 000 levels deep | ends with `RangeError: Maximum call stack size exceeded`: the engine reaches its stack limit (`--stack-size`, 984 KiB by default) earlier than V8 |
| `atomic.wait` and `atomic.notify` of a WebAssembly module | the module parks on the queue of `wasmtime`, which `Atomics.notify` of JavaScript does not wake |
| `WebAssembly.Module.customSections` of a module that arrived from another thread | returns an empty list: only the thread that compiled the module from bytes has the sections |
| Full TypeScript (`enum`, runtime `namespace`, `tsconfig.json` paths) | not part of type stripping; `tsx` and `ts-node` from npm provide it (section 3.6.6) |

### 1.4 Definitions

| Term | Definition |
|---|---|
| engine | an implementation of ECMAScript: parser, bytecode compiler or JIT, runtime, garbage collector, `Promise`, ES modules |
| Node layer | the modules `node:*`, the global objects (`process`, `Buffer`, `console`, `setTimeout`, `fetch`, `URL`, `TextEncoder`, and others) and the module loader, running on the engine |
| binding | a native (Rust) function offered to the JavaScript code of the Node layer; the counterpart of `internalBinding('fs')` in Node.js |
| CJS loader | the implementation of `require()`, `module.exports` and the wrapper `(exports, require, module, __filename, __dirname)` |
| ESM loader | the implementation of `import`, `export`, `import()`, `import.meta` and top-level `await` |
| `exports` | the field of `package.json` that maps subpaths of a package to files, with the conditions `node`, `import`, `require` and `default` |
| Node-API | the stable C interface for native add-ons (`js_native_api.h`, `node_api.h`), versions 1 to 10; functions are named `napi_*` and `node_api_*` |
| add-on | a shared library with the extension `.node` that registers its exports through Node-API |
| `uv_*` | the subset of the libuv interface that add-ons use directly (event loop, handles, work queue, threads, mutexes, time) |
| test262 | the official conformance suite of ECMAScript, repository `tc39/test262`, license BSD-3-Clause |
| package-lock | the file `package-lock.json` with `lockfileVersion` 3 |
| tarball | the archive `.tgz` of a package fetched from the registry and verified by the field `integrity` (SRI sha512) |
| registry | an HTTP server compatible with the interface of `registry.npmjs.org` (package metadata as JSON, tarballs) |
| lifecycle script | a script of `package.json` run at installation: `preinstall`, `install`, `postinstall`, `prepare` |

## 2. Engine

### 2.1 Decision

The engine of release 0.1.6 is QuickJS-NG, used through the crate `rquickjs`
0.15 (MIT; the bundled engine is QuickJS-NG 0.18.0). The Node layer is
independent of the engine: all engine access passes through the trait
`JsEngine` of the crate `nurt-js`, so that a V8 backend (`deno_core` with
`rusty_v8`, cargo feature `engine-v8`) or a Boa backend can be added by a
change confined to one crate.

Reasons:

1. Size and distribution: QuickJS adds a few MB to the executable; V8 adds tens
   of MB (the static library of `rusty_v8` for Linux x86_64 is 40.9 MB
   compressed) and is downloaded from GitHub while `cargo build` runs, which
   leaves the closed set of crates.io sources.
2. Start time: the commands that matter most are started in large numbers
   (`npm run`, `node -e`, build tools); a start in a fraction of a millisecond
   is worth more than throughput of long computations.
3. Licenses: `rquickjs` (MIT) and QuickJS-NG (MIT) are on the list of
   `deny.toml`.
4. Embedding: the interface of `rquickjs` is safe Rust, with limits of memory
   and stack (`set_memory_limit`, `set_max_stack_size`), interruption
   (`set_interrupt_handler`) and ES modules through `Loader` and `Resolver`.
5. Fallback: Boa (`boa_engine` 0.22, `Unlicense OR MIT`) has the widest ES
   support among the engines written in Rust (`Intl`, `Temporal`) and is the
   fallback if the measurement of section 2.2 shows a critical gap in
   QuickJS-NG. Its `rust-version` on the branch `main` (1.100) is higher than
   that of the workspace (1.98).
6. JavaScriptCore is excluded: there is no maintained library for Linux and
   Windows, and WebKit contains LGPL components.

### 2.2 Measurement and gates

The measurement of the three candidate engines (QuickJS-NG, Boa, `deno_core`
with V8) and the conformance run of test262 for each of them are made by the
program `nurt-bench suite` with the suites `js-startup`, `js-compute` and
`npm-install`; the definitions are
in `bench/suites/`. The measured values are recorded in
`tests/js/test262-baseline.toml` (test262) and in `tests/node/status.toml`
(Node tests).

| Gate | Condition | Consequence of a failure |
|---|---|---|
| Q-W16-1 | median time of `tsc --version` and of `npm run build` of the model project on `nurt` is at most 10 times the median time on Node.js 26.14.0 on the same machine | release 0.1.6 keeps QuickJS-NG; the V8 backend becomes a work item of release 0.1.7 |
| C17 | median time of `node -e 1` over 50 runs is at most 15 ms | the start path is optimized before the release |

### 2.3 Consequences of the choice

| Property of QuickJS-NG | Effect | Mitigation |
|---|---|---|
| no JIT | computation-heavy programs (the TypeScript compiler `tsc`, `webpack`, `eslint`, `prettier`, `vite` with a large graph) run several times slower than on Node.js | gate Q-W16-1; the V8 backend (cargo feature `engine-v8`) |
| no `Intl` | the engine cannot format dates, numbers and names of a locale | the crate `nurt-node-bindings` adds `Intl` with every class and every locale of Node.js: the formats are collected from its ICU by `tools/intl/generate-intl-data.mjs`, and plural rules, collation and segmentation come from ICU4X |
| no `Temporal` | programs that use the global end with a `ReferenceError` | the crate `nurt-node-bindings` adds `Temporal` on the library `temporal_rs` |
| MSVC and aarch64 builds of the binding are "experimental" at the producer | risk on Windows | continuous integration on `windows-latest` (x86_64) and `windows-11-arm` (aarch64); test262 runs on Windows |
| security defects of QuickJS | risk when foreign code runs | the dependency is updated within 48 hours of an announcement; Nurt runs foreign code only with the permissions of the user |

### 2.4 Conformance of the candidates

| Engine | Public evidence | Assessment |
|---|---|---|
| V8 | the daily run of `test262.fyi` | highest conformance; new features appear first |
| QuickJS-NG | the repository runs test262 (`test262.conf`, `run-test262`); the README of `rquickjs` states "almost complete ES2020" | high for ES2020 to ES2023; lacks `Temporal`, `Intl`, decorators, `ShadowRealm`; exact counts are recorded by the measurement |
| Boa | `boajs.dev/conformance`; the data file `latest.json` of `boa-dev/data` counts 53 578 tests, 51 457 passed (96.0 percent of the tests that Boa runs) | high, with `Intl` and `Temporal`; not comparable directly with other engines because the skipped set differs |

### 2.5 Architecture of the Node layer

The Node layer has two parts, so that the engine can be replaced by a change in
one crate:

| Part | Language | Content |
|---|---|---|
| JavaScript library of the Node layer | JavaScript, embedded as bytecode | the modules `events`, `stream`, `buffer`, `util`, `path`, `url`, `querystring`, `string_decoder`, `assert`, `readline`, `timers`, `console`, `module`, `fs` (wrappers), `http`, `https`, `child_process`, the CJS and ESM loaders, `process`; the source is the directory `lib/` of `nodejs/node` at v26.14.0 (license MIT), which works on the objects `primordials` and `internalBinding` |
| native bindings | Rust | `fs`, `os`, `process_methods`, `spawn_sync`, `process_wrap`, `pipe_wrap`, `tcp_wrap`, `stream_wrap`, `tty_wrap`, `cares_wrap` (`dns`), `crypto`, `zlib`, `http_parser`, `buffer`, `string_decoder`, `url` (WHATWG parser), `encoding_binding`, `timers`, `util`, `errors`, `symbols`, `worker`, `messaging`, `uv` (error codes), `config`, `constants` |

The library `lib/` of Node.js is used instead of new modules because error
codes (`ERR_*`), messages, the behavior of streams (`highWaterMark`, order of
events), `util.inspect` and `assert` are the result of years of corrections, and
the tests of `nodejs/node` assume exactly this behavior. The directory is
included with an entry in `NOTICE` (MIT license of Node.js) and an entry in
`tools/ci/hygiene-allow.txt`, because the files keep their original wording and
carry no producer header. Only `lib/` is included; `deps/` and
`test/fixtures` of Node.js have their own licenses and are not included.

| Crate | Role | External dependencies (license) |
|---|---|---|
| `nurt-js` | engine adapter: trait `JsEngine` (context, values, native functions, modules, microtasks, limits, interruption); implementation `quickjs` (feature `engine-quickjs`, default) | `rquickjs` 0.15 (MIT) with the features `loader` and `futures` |
| `nurt-node-lib` | JavaScript files of the Node layer (`lib/` of v26.14.0, `primordials`), compiled to bytecode by `build.rs` through `nurt-js`; the file `NODE_VERSION` | none |
| `nurt-node-bindings` | the native bindings of the table above and the event loop | `mio`, `brotli`, `flate2`, `zstd`, `sha2`, `sha1`, `md-5`, `blake3`, `hmac`, `aes`, `cbc`, `ctr`, `aes-gcm`, `chacha20poly1305`, `rsa`, `p256`, `p384`, `ed25519-dalek`, `pbkdf2`, `scrypt`, `hkdf`, `sha3`, `ripemd`, `rustls`, `libloading` (loads the OpenSSL component, which is not a Cargo dependency), `hickory-resolver`, `url`, `idna`, `notify`, `nurt-fs`, `nurt-proc`, `nurt-sys` |
| `nurt-node-resolve` | CJS and ESM resolution, `package.json`, `exports` and `imports`, result cache | a parser of npm version ranges (own or `node-semver`, MIT) |
| `nurt-nodehost` | facade: options of section 3.2, REPL, loaders, event loop, file execution, `-e`, `-p`, TypeScript type stripping | `nurt-js`, `nurt-node-lib`, `nurt-node-bindings`, `nurt-node-resolve`, `nurt-napi`, `nurt-interp-host`, `oxc` parser crates (MIT) |
| `nurt-napi` | Node-API layer for native add-ons (section 3.7) | `libloading` or direct `dlopen` and `LoadLibraryExW` |
| `nurt-npm` | package manager (section 4) | `ureq`, `tar`, `flate2`, `sha2`, `base64`, `serde_json`, `rayon`, `tokio`, `zip`; a parser of npm version ranges |
| `nurt-js-test262` | runner of test262 in Rust (reads the YAML metadata, builds a context from `assert.js`, `sta.js`, `propertyHelper.js`, `doneprintHandle.js`, provides the object `$262`) | `saphyr` |

The crate `nurt-node` (Node-API add-on for hosts that load Nurt into Node.js)
already exists; the facade of this specification is therefore named
`nurt-nodehost`.

## 3. Behavior

### 3.1 Target version and identification

| Element | Value |
|---|---|
| Node.js line | 26 "Lithium", long-term support since 2026-10-28, maintenance from 2027-10-20, end of life 2029-04-30 (source: `https://github.com/nodejs/Release`, file `schedule.json`) |
| pinned release | v26.14.0, published 2026-11-30 (source: `https://nodejs.org/dist/index.json`, entry with `"lts": "Lithium"`) |
| `node --version`, `process.version` | `v26.14.0` |
| `process.versions` | `node` = `26.14.0`; `nurt` = the version of Nurt; `quickjs` = the version of the engine (0.18.0 in release 0.1.6); `modules` = `147`; `napi` = `10`; `uv` = `1.52.1`; `zlib`, `unicode` and the other keys of Node.js 26.14.0 are present with the values of the implementation in use |
| `process.release.name` | `node` |
| `process.execPath` | the path of the executable `nurt` or of the link `node` through which the program was started; `process.execPath` with the arguments `-e` and a file works |
| `process.argv0` | `node` |
| `process.platform`, `process.arch` | `linux`, `darwin`, `win32`; `x64`, `arm64` |
| `npm --version` | `11.21.3`, the release of npm that Node.js 26.14.0 contains |

The pinned release is updated in the release after a new long-term support
line starts; `NODE_VERSION` is the only place that holds it.

### 3.2 Command line options

| Option | Type | Default | Effect |
|---|---|---|---|
| `file [args]` | path | none | runs the file: `.mjs` as ESM, `.cjs` as CJS, `.js` by `type` of the nearest `package.json`, `.ts`, `.mts` and `.cts` after type stripping (section 3.6), `.json`, `.node` through Node-API (section 3.7) |
| `-e`, `--eval code` | text | none | runs the code as CJS; the expression `import()` is allowed; type annotations are stripped unless `--no-strip-types` is given |
| `-p`, `--print code` | text | none | runs the code and prints the result |
| `-c`, `--check` | flag | off | checks the syntax of JavaScript and ends; TypeScript syntax is not accepted in `--check` |
| `-r`, `--require module` | path | none | loads the module before the file; repeatable |
| `--import module` | path | none | loads an ES module before the file |
| `--input-type=module\|commonjs\|module-typescript\|commonjs-typescript` | value | none (module syntax is detected) | type of the code of `-e` and of standard input; the `-typescript` values are not available with `--no-strip-types` |
| `-` | flag | | reads the code from standard input |
| `--` | flag | | end of options |
| `--experimental-strip-types` | flag | on | accepted without effect: type stripping is enabled by default |
| `--no-experimental-strip-types`, `--no-strip-types` | flag | off | disables type stripping: `.ts`, `.mts` and `.cts` files end with `ERR_UNKNOWN_FILE_EXTENSION` |
| `--experimental-strip-private-modules` | flag | off | allows type stripping in `node_modules` for packages whose `package.json` contains `"private": true` |
| `--experimental-transform-types` | flag | | rejected as `bad option: --experimental-transform-types` with exit code 9, as in Node.js 26, which removed the flag |
| `--stack-size=n` | KiB | 984 | stack limit of the engine |
| `--max-old-space-size=n` | MiB | 2048 | memory limit of the engine heap, mapped to the memory limit of QuickJS |
| `--no-warnings`, `--trace-warnings`, `--unhandled-rejections=mode`, `--enable-source-maps`, `--experimental-*`, `--no-deprecation`, `--trace-deprecation`, `--throw-deprecation`, `--title`, `--env-file=file`, `--watch` (subset), `--conditions=name`, `-C name` | | | accepted; `--env-file` and `--conditions` take effect; the rest behaves as in Node.js where the layer supports it; an unknown option ends with `bad option: --name` and exit code 9 |
| `--build-snapshot entry.js`, `--build-snapshot-config file`, `--snapshot-blob file` | | `snapshot.blob` | build a startup snapshot and start from it. The snapshot holds the text of the builder script, the environment of the build, a seed for the random values of the build (`node:crypto` and `Math.random`), up to 4096 readings of the clock and the providers of OpenSSL (legacy, FIPS) that were in force, not the heap of the engine: a process that starts from it runs the script again without its output, with the random values, the readings of the clock and the providers of the build while the builder phase lasts, runs the callbacks of `v8.startupSnapshot` and then the main function of the snapshot or the program of the command line. Effects of the script outside the process are repeated at each start. An unusable snapshot ends the process with exit code 14 |
| `NODE_OPTIONS`, `NODE_PATH`, `NODE_ENV` (for the program only), `NODE_EXTRA_CA_CERTS`, `NODE_NO_WARNINGS`, `NODE_DEBUG`, `NODE_TLS_REJECT_UNAUTHORIZED` | environment variables | | handled as in Node.js |
| `-v`, `--version` | flag | | prints `v26.14.0` |
| `-h`, `--help` | flag | | prints the help text |

Exit codes: 0 success; 1 uncaught exception; 2 usage error (unknown option
after `--`); 7 error in the exception handler; 9 invalid argument, also a port of
`--inspect*` that is not 0 or 1024 to 65535; `128+n` signal; the value of `process.exitCode`
or the argument of `process.exit(n)`.

### 3.3 Programming interface and status

Status: P means full (the tests of `nodejs/node` on the list "must pass"), Z a
subset, W the next release, N outside the scope. The column "Source" names the
origin of the implementation.

| Module or object | Status | Source | Notes |
|---|---|---|---|
| `process` | P | lib + binding `process_methods` | `argv`, `argv0`, `env` (proxy object that writes to the environment), `cwd`, `chdir`, `exit`, `exitCode`, `pid`, `ppid`, `platform`, `arch`, `version(s)`, `hrtime(.bigint)`, `uptime`, `memoryUsage`, `cpuUsage`, `resourceUsage`, `nextTick`, `on('exit'/'uncaughtException'/'unhandledRejection'/'SIGINT'/'SIGTERM'/'warning')`, `emitWarning`, `stdin`/`stdout`/`stderr` (streams; `isTTY`, `columns`, `rows`, `setRawMode`), `umask`, `getuid` and related (Unix), `kill`, `abort`, `binding` (blocked), `dlopen`, `report` (Z: a report built in JavaScript with `javascriptHeap` empty), `permission` (the permission model of `--permission`), `getBuiltinModule`, `loadEnvFile` |
| `fs` (synchronous, callback, `fs/promises`) | P | lib + binding `fs` | `readFile`, `writeFile`, `appendFile`, `readdir` (`withFileTypes`, `recursive`), `stat`, `lstat`, `fstat`, `statfs`, `access`, `exists`, `mkdir` (`recursive`), `mkdtemp`, `rm`, `rmdir`, `unlink`, `rename`, `copyFile`, `cp`, `symlink`, `readlink`, `realpath`, `chmod`, `chown`, `utimes`, `truncate`, `open`, `close`, `read`, `write`, `readv`, `writev`, `createReadStream`, `createWriteStream`, `watch`, `watchFile` (observation through `notify`), `opendir`, `FileHandle`, `fs.constants`, `glob`; operations that change files go through `nurt-fs`; on Linux and macOS the program is one entry of the log, which `nurt undo` takes back (the variable `NURT_NODE_UNDO` with the value `off` turns the record off) |
| `path` (`posix`, `win32`) | P | lib | pure JavaScript |
| `os` | P | binding `os` | `platform`, `arch`, `type`, `release`, `version`, `hostname`, `homedir`, `tmpdir`, `cpus`, `totalmem`, `freemem`, `uptime`, `loadavg`, `networkInterfaces`, `userInfo`, `EOL`, `constants`, `availableParallelism`, `machine`, `endianness`, `devNull` |
| `child_process` | P | binding `spawn_sync`, `process_wrap`, `pipe_wrap` | `spawn`, `spawnSync`, `exec`, `execSync`, `execFile`, `execFileSync`, `fork` (starts `nurt node` with an IPC channel), the option `stdio` (`pipe`, `inherit`, `ignore`, descriptors, `ipc`), `shell: true` (starts the system shell: the `sh` compatibility interpreter of Nurt on Unix, the `cmd` compatibility interpreter on Windows, no external shells), `env`, `cwd`, `timeout`, `killSignal`, `windowsVerbatimArguments`, `windowsHide`, `detached`, `signal`; `node` in `spawn('node')` resolves to `nurt` with the personality `node` |
| `http`, `https` | P (HTTP/1.1 client and server) | lib + binding `http_parser` (a parser of its own with the errors and the lenient flags of Node.js), `tcp_wrap`, `tls_wrap` (the OpenSSL 3.5 component, `rustls` when it is absent) | `createServer`, `request`, `get`, `Agent` (keep-alive), `IncomingMessage`, `ServerResponse`, `STATUS_CODES`, `METHODS`, headers, `chunked`, `Upgrade` (WebSocket for `ws`), `http.setMaxIdleHTTPParsers`; HTTPS on OpenSSL or on `rustls`, with the certificate store of the system |
| `http2`, `dgram`, `cluster`, `inspector`, `repl` (advanced), `trace_events`, `wasi`, `v8`, `sqlite` | W or N | | `cluster`, `dgram`, `http2`, `v8` and `wasi` load (`wasi` with the `ExperimentalWarning` of Node.js); `sqlite` has databases, statements, sessions, backups and user-defined functions; `repl` has the interactive session with previews, completion and `.load`, `.save`, `.editor`; `trace_events` writes the trace file and serves `createTracing`; `inspector` has `Session`, `open`, `url` and the server of `--inspect` with the domains `Runtime`, `Debugger`, `Profiler`, `HeapProfiler`, `NodeTracing`, `NodeWorker`, `Target`, `Network` and `DOMStorage` |
| `net` | P | binding `tcp_wrap`, `pipe_wrap`, `stream_wrap` | `createServer`, `connect`, `Socket`, `Server`, `isIP`, Unix domain sockets and Windows named pipes, `BlockList`, `SocketAddress` |
| `tls` | Z | binding `tls_wrap` (the OpenSSL 3.5 component, `rustls` when it is absent) | `connect`, `createServer`, SNI, ALPN, PEM and PKCS#12 certificates, sessions and tickets, OCSP, key log, PSK, renegotiation, `createSecureContext`: with the component TLS 1.0 to 1.3 and every method of `SecureContext`; without it TLS 1.2 and 1.3 and `createSecureContext` in part |
| `dns` | Z | binding `cares_wrap` (`hickory-resolver`) | `lookup`, `resolve*`, `promises`, `Resolver` |
| `events` | P | lib | `EventEmitter`, `once`, `on`, `EventTarget`, `AbortSignal`, `captureRejections` |
| `stream` (`stream/promises`, `stream/web`) | P | lib + `internalBinding('stream_wrap')` | `Readable`, `Writable`, `Duplex`, `Transform`, `PassThrough`, `pipeline`, `finished`, `compose`, `Readable.from`, `ReadableStream`, `WritableStream`, `TransformStream` |
| `buffer` | P | lib + binding `buffer` | `Buffer`, `Blob`, `File`, `atob`, `btoa`, the encodings `utf8 utf16le latin1 ascii base64 base64url hex binary ucs2`, `transcode` (subset), `kMaxLength` |
| `url` (`URL`, `URLSearchParams`, `url.parse`, `fileURLToPath`, `pathToFileURL`, `domainToASCII`) | P | binding `url` (WHATWG parser: crates `url` and `idna`) | |
| `util` | P | lib | `inspect` (all options), `format`, `promisify`, `callbackify`, `deprecate`, `inherits`, `types`, `parseArgs`, `styleText`, `TextEncoder`, `TextDecoder`, `isDeepStrictEqual`, `debuglog` |
| `crypto` | Z | binding `crypto` (RustCrypto, `aws-lc-rs`) | `createHash` (md5, sha1, sha2, sha3, blake2, ripemd160), `createHmac`, `randomBytes`, `randomUUID`, `randomInt`, `getRandomValues`, `pbkdf2`, `scrypt`, `hkdf`, `createCipheriv` and `createDecipheriv` (aes-128/192/256-cbc, -ctr, -gcm, chacha20-poly1305), `createSign` and `createVerify` (RSA, ECDSA, Ed25519), `generateKeyPairSync` (RSA, EC, Ed25519), `createPublicKey`, `createPrivateKey`, `KeyObject`, `timingSafeEqual`, `webcrypto` and `subtle` (digest, sign, verify, encrypt, decrypt, generateKey, importKey, exportKey, deriveBits), `X509Certificate` (Z); `createDiffieHellman` and `createECDH` (they work in 0.1.8) |
| `zlib` | P | binding `zlib` (`flate2`, `brotli`, `zstd`) | `gzip`, `gunzip`, `deflate`, `inflate`, `deflateRaw`, `inflateRaw`, `unzip`, `brotliCompress`, `brotliDecompress`, `zstdCompress`, streams, `crc32` |
| `timers`, `timers/promises` | P | lib + binding `timers` | `setTimeout`, `setInterval`, `setImmediate`, `clearX`, `unref`, `ref`, `hasRef`, `refresh`, `scheduler.wait`, `scheduler.yield`; the event loop is built on `mio` |
| `worker_threads` | Z | binding `worker`, `messaging` | `Worker` (a separate engine context in a separate thread, `workerData`, `postMessage`, `MessageChannel`, `MessagePort`, `SharedArrayBuffer` and `Atomics` as far as the engine supports them, `isMainThread`, `parentPort`, `threadId`, `receiveMessageOnPort`, `markAsUntransferable`); one QuickJS runtime per thread |
| `readline` (`readline/promises`) | P | lib | `createInterface`, `question`, `emitKeypressEvents`, `clearLine` |
| `string_decoder`, `querystring`, `punycode`, `constants`, `sys`, `assert` (`strict`), `async_hooks`, `diagnostics_channel`, `perf_hooks`, `console`, `module`, `tty`, `test`, `vm` | `console`, `string_decoder`, `querystring`, `punycode`, `assert`, `perf_hooks`, `diagnostics_channel`, `module`, `tty`: P; `async_hooks`: Z (`AsyncLocalStorage`, `AsyncResource` without the full `executionAsyncId`); `vm`: Z (`runInThisContext`, `runInNewContext`, `Script`, `compileFunction`; no full isolation); `test`: Z | lib | `module` has `createRequire`, `builtinModules`, `register` for ESM hooks; `AsyncLocalStorage` is based on the promise context of the engine (promise hook of QuickJS-NG; fallback: propagation through a wrapper of `Promise.prototype.then` and `queueMicrotask`) |
| web globals | P | lib + bindings | `fetch`, `Request`, `Response`, `Headers`, `FormData`, `AbortController`, `AbortSignal`, `URL`, `URLSearchParams`, `TextEncoder`, `TextDecoder`, `Blob`, `File`, `structuredClone`, `queueMicrotask`, `performance`, `EventTarget`, `Event`, `MessageChannel`, `BroadcastChannel`, `crypto`, `navigator`, `WebAssembly` (Z), `ReadableStream`, `CompressionStream`, `WebSocket` (client), `setTimeout` and related; `fetch` uses one client, either `ureq` with `rustls` or a client built on the binding `http_parser` (chosen in work item W16.12) |

### 3.4 ES modules, CommonJS and `package.json`

| Element | Behavior |
|---|---|
| file type | `.mjs` is ESM; `.cjs` is CJS; `.js` follows the field `type` of the nearest `package.json` (`module` or `commonjs`; without it `commonjs`, with detection of module syntax as in Node.js 26 unless `--no-experimental-detect-module` is given); `.json` loads through `require` and `import ... with { type: 'json' }`; `.ts`, `.mts` and `.cts` follow section 3.6; `.node` loads through Node-API (section 3.7); `.wasm` ends with an error without the flag |
| CJS resolution | the algorithm of `require.resolve`: built-in modules (with and without the prefix `node:`), relative paths, `node_modules` up the tree, `NODE_PATH`, `~/.node_modules`, `~/.node_libraries`, `index.js`, the extensions `.js .json .node`, the field `main`, `exports` with the conditions `require`, `node`, `default` and those added by `--conditions` |
| ESM resolution | the algorithm `ESM_RESOLVE`: full file names (no extension completion), `exports` and `imports` (`#name`), the conditions `import`, `node`, `default`, the patterns `./*`, `exports` that block files that are not listed (`ERR_PACKAGE_PATH_NOT_EXPORTED`), self-reference of a package by name, `import.meta.url`, `import.meta.dirname`, `import.meta.filename`, `import.meta.resolve` |
| interoperability | `import` of CJS (named exports by lexical analysis with `cjs-module-lexer`, the JavaScript version of `nodejs/cjs-module-lexer`, MIT); `require()` of an ES module without top-level `await` (default in Node.js 26; `--no-require-module` disables it); `import()` in CJS |
| `package.json` | the fields `name`, `version`, `type`, `main`, `exports`, `imports`, `bin`, `scripts`, `dependencies`, `devDependencies`, `peerDependencies`, `optionalDependencies`, `workspaces`, `engines` (informational), `os` and `cpu` (installation), `files`, `publishConfig`; a syntax error of the JSON ends with `ERR_INVALID_PACKAGE_CONFIG` |
| compile cache | the bytecode of modules is stored in the directory `NODE_COMPILE_CACHE` when the variable is set, in a subdirectory named from the hash of the file content and the engine version; off by default |
| source maps | `--enable-source-maps` reads `//# sourceMappingURL` from maps in the file or in `data:` URLs; the stack of an error carries the original `file:line:column` |

### 3.5 Event loop and termination

1. One main thread with the event loop: the queues of `nextTick`, the microtasks
   of the engine, timers, input and output (`mio`: epoll, kqueue, IOCP),
   `setImmediate`, `close`.
2. The process ends when no handles are active and no operations are pending;
   the events `beforeExit` and `exit` run in the order of Node.js.
3. An unhandled promise rejection (`unhandledRejection`) uses the mode `throw`:
   the process ends with exit code 1 and a message on standard error.
4. Signals: `SIGINT`, `SIGTERM` and `SIGHUP` are handled through `process.on`;
   without a handler the default action applies; on Windows `SIGINT` and
   `SIGBREAK`.
5. Standard input and output work as streams; writes are synchronous for files
   and pipes and asynchronous for sockets; the encoding is UTF-8.

### 3.6 TypeScript

`nurt` runs TypeScript files by type stripping, with the behavior of Node.js 26
(source: the page "Modules: TypeScript" of the documentation of v26.14.0).

#### 3.6.1 Default behavior

Type stripping is enabled by default and stable. In the Node.js documentation
the history is: enabled by default since v23.6.0 and v22.18.0, without the
experimental warning since v24.3.0 and v22.18.0, stable since v25.2.0 and
v24.12.0. `nurt` prints no warning. The flag `--no-strip-types` (alias
`--no-experimental-strip-types`) disables the feature; the flag
`--experimental-strip-types` is accepted without effect, because scripts written
for earlier lines pass it. The flag `--experimental-transform-types` was removed
in Node.js 26.0.0 and is rejected (section 3.2).

#### 3.6.2 Files and module system

| Extension | Module system |
|---|---|
| `.ts` | determined as for `.js`: by the field `type` of the nearest `package.json` (without it CommonJS, with detection of module syntax) |
| `.mts` | always an ES module, as `.mjs` |
| `.cts` | always CommonJS, as `.cjs` |
| `.tsx` | not supported |

The file extension is mandatory in `import` and `import()` and, for backward
compatibility, in `require()`: `import './file.ts'`, `require('./file.ts')`.
`nurt` replaces the type syntax with whitespace, so line and column numbers of
stack traces stay correct and no source maps are generated. `tsconfig.json` is
ignored; options such as `paths` have no effect (subpath imports with `#` are the
supported alternative).

#### 3.6.3 Supported syntax

Only erasable syntax is supported: type annotations, `interface`, `type`,
`import type`, `export type`, inline `type` modifiers in import lists,
generics, `as` and `satisfies` expressions, non-null assertions, `declare`,
access modifiers and `abstract` without runtime effect, and `namespace` that
contains only types. The following need code generation and end with the error
`ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX`: `enum` declarations, `namespace` with
runtime code, parameter properties, and import aliases (`import a = b.c`).
Decorators end with a parse error, because they are not part of JavaScript.
Because of type stripping the keyword `type` is required for type imports:
`import type { T } from './m.ts'` and `import { f, type T } from './m.ts'`; an
import of a type without `type` is a value import and fails at run time.

#### 3.6.4 Non-file input

Type stripping applies to `--eval` and to standard input. The module system is
set by `--input-type` (`module-typescript`, `commonjs-typescript`) or by
detection. TypeScript syntax is not supported in the REPL and in `--check`.

#### 3.6.5 Packages

To discourage the publication of packages written in TypeScript, a TypeScript
file below a `node_modules` path is refused with the error
`ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING`. The flag
`--experimental-strip-private-modules` allows it for packages whose
`package.json` contains `"private": true` (for example workspace packages).

#### 3.6.6 Implementation and full TypeScript

Node.js strips types with a parser compiled to WebAssembly and fails with
`ERR_WEBASSEMBLY_NOT_SUPPORTED` where WebAssembly is missing. `nurt` strips
types with a parser written in Rust (crates of the `oxc` project, MIT license),
which does not depend on the engine. The loader calls it for every TypeScript
file and caches the result by the hash of the content.

Programs that need all of TypeScript (`enum`, `tsconfig.json`, `paths`) use a
package from npm: `npx tsx file.ts` or `node --import=tsx file.ts`. `tsx` uses
`esbuild`, whose native executable runs as a child process and needs no
Node-API support (section 3.7.6).

### 3.7 Native add-ons

#### 3.7.1 Scope

`process.dlopen` and `require` of a `.node` file load add-ons that use
Node-API. The layer is the crate `nurt-napi`. `nurt` exports the symbols
`napi_*` and `node_api_*` of the stable Node-API surface up to version 10
(headers `js_native_api.h` and `node_api.h` of v26.14.0; the experimental
surface selected by `NAPI_EXPERIMENTAL` is not exported) and the subset of
`uv_*` that is used by the add-ons of the acceptance set. The default version of
an add-on is 8; an add-on may request a higher version up to 10 with the macro
`NAPI_VERSION`.

#### 3.7.2 Acceptance set

The layer is accepted when the following packages load and pass the scenario of
section 5.3: `node-addon-api` (the C++ wrapper over Node-API, header-only, used
through the add-ons), `sharp`, `better-sqlite3`, `bcrypt` and `@parcel/watcher`,
and when `esbuild` works (its native part is an executable that the JavaScript
interface starts as a child process). On 2026-12-03 the published versions
`sharp` 0.35.6, `better-sqlite3` 13.2.0, `bcrypt` 6.0.0 and `@parcel/watcher`
2.6.0 declare the dependency `node-addon-api`, which is the condition for
loading them. The set of `uv_*` functions is the union of the undefined `uv_*`
symbols of the published binaries of these packages for the platforms of the
release; the measurement lists them with `nm -D --undefined-only` (Linux,
macOS) and `dumpbin /imports` (Windows) and records the result in
`tests/node/status.toml`.

#### 3.7.3 Export of symbols

| System | Mechanism |
|---|---|
| Linux, macOS | the symbols are exported dynamically from the executable: the build passes the linker the option for dynamic export (`--export-dynamic` for GNU and LLVM linkers on Linux, `-export_dynamic` on macOS) together with the list of exported names, so that `dlopen` of an add-on resolves `napi_*` and `uv_*` from the main executable; add-ons are opened with `RTLD_NOW \| RTLD_LOCAL` |
| Windows | the symbols are exported from `nurt.exe` through an export table generated by `build.rs` (a `.def` file with the names of `napi_*`, `node_api_*` and `uv_*`); the hard link `node.exe` to `nurt.exe` is installed next to it, so that an add-on built against `node.lib`, whose import table names `node.exe`, resolves to the running image |

#### 3.7.4 Registration and loading

The loader opens the file (`dlopen`, `LoadLibraryExW` with
`LOAD_WITH_ALTERED_SEARCH_PATH`) and looks for the registration in this order:
the symbol `napi_register_module_v1` (with the optional symbol
`node_api_module_get_api_version_v1` for the requested version), then a module
registered during loading through `napi_module_register`. A file that offers
neither fails with `ERR_DLOPEN_FAILED` and the message `Module did not
self-register`. A missing symbol, a missing dependent library and an
incompatible binary (architecture, format) fail with `ERR_DLOPEN_FAILED` and the
message of the system loader, which names the missing symbol or library. A
module is initialized once per process and per context; `process.dlopen` of the
same file again returns the existing exports for a context-aware module and
fails with `ERR_DLOPEN_FAILED` for a module that is not context-aware, as in
Node.js.

On Windows, add-ons built by `node-gyp` contain the delay-load hook
`win_delay_load_hook.cc`. The hook redirects the delayed import of `node.exe`
to the handle of the running executable (`GetModuleHandle(NULL)`), which is
`nurt.exe` whatever its name. `nurt` supports this mechanism: it does not
install a competing hook of its own, and it keeps the exported names stable, so
an add-on that carries the hook loads when the process was started as `nurt.exe
node`. An add-on without the hook loads when the process was started under the
name `node.exe`.

Handles of Node-API (`napi_value`) are mapped to the values of the engine
inside handle scopes; `napi_ref` and `napi_wrap` keep values alive across
calls; `napi_threadsafe_function` and `napi_async_work` run on the event loop of
`nurt`; finalizers run on the event loop thread.

#### 3.7.5 Compilation

`nurt` does not compile add-ons. When an install script runs `node-gyp`
(`node-gyp rebuild`, `node-gyp-build` without a matching prebuilt file, or the
default script for a package that has `binding.gyp`) and no C/C++ compiler or
Python is available, the command ends with exit code 1 and a message that names
the missing tool. When the package `node-gyp` and a toolchain are present, they
work through `child_process` as in Node.js; this combination is outside the
acceptance set. `nurt-npm` reports a package that needs a build and has no
prebuilt file with the message `native build unsupported: <package> needs
node-gyp, a C/C++ compiler and Python` and exit code 1, except for a package
listed in `optionalDependencies`, which is skipped as in npm.

#### 3.7.6 Executables of packages

Packages that ship their native part as an executable (`esbuild` and its
`@esbuild/<platform>` packages, `@swc/core` binaries that are not `.node`
files) run through `child_process` and need no Node-API support.

## 4. npm

### 4.1 Variants

| Variant | Description | Advantages | Disadvantages |
|---|---|---|---|
| A. `npm-cli.js` on the engine | the package `npm` (JavaScript, Artistic-2.0) runs `npm/bin/npm-cli.js` through the Node layer | full command coverage (publish, audit, access, workspaces, config, doctor, dist-tag, owner, org, hook, token, deprecate, pkg, diff, explain, query, sbom, fund) and identical error behavior; npm is updated by replacing the package | needs an exact and complete Node interface (`fs`, `child_process`, `http(s)`, `zlib`, `crypto`, `stream`, `os`, `readline`, `worker_threads`); a large JavaScript graph (about 200 packages, tens of MB) runs on an interpreter without JIT, several times slower than on Node.js; the start takes hundreds of milliseconds to seconds; the license Artistic-2.0 is outside the list of `deny.toml`; 15 to 40 MB of data |
| B. built-in manager in Rust (`nurt-npm`) | own implementation of installation, `run`, `exec` and `npx`, `ls`, `pack`, `init`, `view`, `config` | start in milliseconds; installation limited by input and output and parallelism; no dependency on the completeness of the Node interface; installation is an undoable operation of the Nurt trash; the result (tree `node_modules` and `package-lock.json` v3) is compatible with npm | the algorithm of `@npmcli/arborist` (peer dependencies, `overrides`, deduplication, `--legacy-peer-deps`, workspaces, `bundleDependencies`, `optionalDependencies` with `os` and `cpu`, `npm:` aliases, `git+`, `file:`, `link:`) is expensive to reproduce; registry management commands (publish, token, access, org, owner) are not part of the first release |
| C. hybrid | B for `install`, `ci`, `run`, `exec`, `npx`, `ls`, `pack`, `init`, `view`, `config`, `cache`; A for the other commands, when the user installed the package `npm` (`npm i -g npm`) or Nurt fetched it on request | the start and speed of B; full compatibility of A where B is not worth the cost | two mechanisms to maintain; the message states which mechanism runs the command |

### 4.2 Decision

Variant C. Release 0.1.6 implements B for: `npm run`, `npm test`, `npm start`,
`npm stop`, `npm restart`, `npm exec`, `npx`, `npm install` (from
`package.json`, from package names, `--save`, `--save-dev`, `--global`,
`--no-save`), `npm ci`, `npm ls`, `npm pack`, `npm init` (default answers and
`-y`), `npm view`, `npm config get|set|list`, `npm cache`, `npm root`,
`npm bin`, `npm prefix`, `npm version` (raises the version in `package.json`,
no git tags), `npm uninstall`, `npm update`, `npm outdated`, `npm link`
(subset), `npm prune`, `npm dedupe` (a result that is not optimal is allowed),
`npm audit` (query to the registry with a report, without `fix`).

The other commands (publish, access, token, org, owner, hook, deprecate,
dist-tag, team, profile, star, sbom, diff, query, explain) run through the
package `npm` on the engine (variant A). The package is fetched on request into
`~/.cache/nurt/npm/<version>` after explicit confirmation of the user; the
version is the one of `npm --version` in section 3.1. `npm` is not redistributed
with Nurt.

The criterion of requirement D8 is that existing scripts and programs keep
working. The most frequent uses in scripts and build tools are `npm run`,
`npm ci`, `npm install` and `npx`, and without JIT variant A would be slow for
them. Variant B starts in milliseconds and its installations are undoable.

### 4.3 Behavior of `nurt-npm`

| Element | Behavior |
|---|---|
| registry | by default `https://registry.npmjs.org/`; `.npmrc` (project, user `~/.npmrc`, global `$PREFIX/etc/npmrc`, `NPM_CONFIG_*`, `npm_config_*`): `registry`, `@scope:registry`, `//host/:_authToken`, `//host/:_auth`, `//host/:username` with `//host/:_password`, `_auth` (for the default registry only), `proxy`, `https-proxy`, `noproxy`, `strict-ssl`, `cafile`, `ca`, `cache`, `prefix`, `save-exact`, `save-prefix`, `legacy-peer-deps`, `engine-strict`, `ignore-scripts`, `script-shell`, `omit`, `include`, `production`, `loglevel` (`silent` prints no summary and no banner of a script), `maxsockets`, `fetch-retries`, `fetch-retry-mintimeout`, `fetch-retry-maxtimeout`, `fetch-timeout`, `before`; `fund`, `audit`, `progress` and `always-auth` are accepted and have no effect |
| metadata | requests `GET <registry>/<package>` with the header `Accept: application/vnd.npm.install-v1+json; q=1.0, application/json; q=0.8`; conditional caching (`ETag`, `If-None-Match`); the cache in `~/.npm/_cacache` in the `cacache` format (the layout of npm, so that the cache is shared) |
| tarball | download, verification of `integrity` (sha512 or sha1), extraction to `node_modules/<name>` keeping the executable permission, rejection of paths that leave the directory (`..`, absolute paths, links outside the directory); a temporary directory and an atomic move |
| dependency resolution | an algorithm compatible with `arborist`: the highest matching version, an own parser of npm ranges (`^`, `~`, `>=`, `x`, `\|\|`, `-`, tags `latest`, `next`, `beta`), automatic peer dependencies (npm 7 and later), `overrides`, aliases `npm:`, `file:`, `link:`, `git+https:` and `github:` (through `nurt-git`), tarball URLs, `workspaces` with the subset of commands `-w` and `--workspaces`; `resolutions` and `workspace:*` (not part of npm) are ignored |
| `package-lock.json` | reads and writes `lockfileVersion` 3 (fields `packages`, `resolved`, `integrity`, `dev`, `optional`, `peer`, `engines`, `os`, `cpu`, `hasInstallScript`, `bin`, `funding`, `license`); reads versions 1 and 2 and writes 3; `npm ci` requires agreement of `package.json` and the lockfile and removes `node_modules` before the installation |
| lifecycle scripts | run in the order of npm (`preinstall`, `install`, `postinstall`, `prepublish`, `preprepare`, `prepare`, `postprepare`) with `npm_package_*`, `npm_config_*`, `npm_lifecycle_event`, `npm_node_execpath`, `npm_execpath`, `INIT_CWD`, and `PATH` with `node_modules/.bin` first; the shell is `script-shell` or `sh -c` (Unix; the `sh` compatibility interpreter of Nurt) and `cmd /d /s /c` (Windows; the `cmd` compatibility interpreter); `--ignore-scripts` turns them off |
| `node-gyp` scripts | section 3.7.5 |
| `npm run` | without an argument it lists scripts; `pre<name>` and `post<name>`, arguments after `--`, `--if-present`, `-w`, `--workspaces`; the result is the exit code of the script |
| `npx` and `npm exec` | the command is resolved in the order: `node_modules/.bin` of the project, `PATH` of local packages, the cache `_npx` (installation into `~/.npm/_npx/<hash>`), download of the package after the question `Need to install the following packages` (`--yes` skips it) |
| Nurt trash | installation, removal and update of packages are written as one operation `npm install` of the Nurt trash, undoable with `nurt undo`; the `cacache` cache is not part of the trash |
| output | concise, with the key content of npm (`added N packages in Xs`, `up to date`, `found 0 vulnerabilities`); the level `loglevel` of `.npmrc` applies |

### 4.4 Installation conformance test

The result of `nurt-npm` is compared with npm on a corpus of 200 packages: 50 of
the most downloaded, 50 with peer dependencies, 30 with platform-dependent
`optionalDependencies`, 30 with lifecycle scripts, 20 with aliases `npm:` and
`file:`, 20 projects with `workspaces`. The tree `node_modules` after the
installation by `nurt-npm` has the same set of package paths and versions as
after npm (excluded: the order of links, the files `.package-lock.json` in
`node_modules`), and `package-lock.json` is semantically equivalent (equal
after key normalization). Criterion: at least 95 percent of the projects with an
identical tree; 100 percent of the projects give an installation after which
`npm ls` of the real npm (run in continuous integration) reports no error and
returns exit code 0.

## 5. Acceptance criteria

### 5.1 Conformance test suites

| Layer | Source | License | Use |
|---|---|---|---|
| T1: test262 | `tc39/test262`, directories `test/language`, `test/built-ins`, `test/annexB`, `test/harness`; excluded: `test/intl402`, `test/staging`, the features `Temporal`, `ShadowRealm`, `decorators`, `import-defer`, `source-phase-imports`, `explicit-resource-management` (the engine does not implement them) | BSD-3-Clause | fetched in continuous integration at a pinned commit; runner `nurt-js-test262`; baseline file `tests/js/test262-baseline.toml` with the list of skipped tests and the reason; a change must not reduce the number of passed tests |
| T2: Node tests | `nodejs/node` at the tag `v26.14.0`: a selected subset of `test/parallel/test-*.js`, `test/sequential`, `test/es-module`, `test/message` (comparison of messages `.out`), the shared `test/common`, `test/fixtures`; the TypeScript tests `test-typescript*` are part of the subset | MIT (part of `fixtures` contains third-party data; the license of each fixture directory is checked before use) | fetched in continuous integration at the tag that matches `NODE_VERSION`; a test passes when the process ends with exit code 0 (the convention of Node.js); the subset is the files `test-<module>-*.js` for the modules with status P and Z (section 3.3), without tests marked `SKIP` or `FAIL` in the `*.status` files of Node.js for the platform, tests that need `--expose-internals`, `--inspect`, `internalBinding` outside the scope, `process.binding`, the debugger and the profiler of `node:inspector`, `node:v8` and `vm` beyond the scope, `test/parallel/test-http2-*`, `test-cluster-*`, `test-dgram-*`, `test-inspector-*`, and `test-worker-*` outside the list Z; the result is the file `tests/node/status.toml` with the skipped tests and the reason |
| T3: npm packages | the 150 most downloaded packages without native modules (`lodash`, `express`, `chalk`, `commander`, `yargs`, `axios`, `moment`, `dayjs`, `uuid`, `semver`, `minimist`, `glob`, `rimraf`, `debug`, `async`, `bluebird`, `underscore`, `request`, `ws`, `zod`, `typescript`, `prettier`, `eslint`, `mocha`, `jest`, each with its own tests fetched from the repository of the package) | licenses of the packages (mostly MIT, ISC, Apache-2.0, BSD); fetched in continuous integration, not included in the repository | `npm ci && npm test` of the package; the result is compared with Node.js (number of passed tests) |
| T4: npm scripts | 100 `package.json` files of public projects (React, Vue, Angular CLI, Next.js, Vite, esbuild with native `optionalDependencies`) | MIT | `npm ci && npm run build` |
| T5: oracle | own programs (600 cases) run by a real `node` on the runners `ubuntu-latest`, `macos-latest`, `windows-latest` and `windows-11-arm` | Apache-2.0 | comparison of output, exit code and errors (`err.code`, `err.message`) |
| T6: installation | the corpus of 200 packages of section 4.4 | | comparison of the tree `node_modules` and of the lockfile with the real npm |
| T7: Node-API | the tests of `nodejs/node` in `test/js-native-api` and `test/node-api`, built in continuous integration with `node-gyp` against the headers of v26.14.0 on a machine that has a compiler, and run by `nurt` | MIT | the stable surface only (without `NAPI_EXPERIMENTAL`); the result is recorded in `tests/node/status.toml` |

### 5.2 Gates

| Gate | Condition | Deadline |
|---|---|---|
| G1 | T1: at least 85 percent of the tests of `language` and `built-ins` in the selected scope; no process crash on any test; no test longer than 10 s | after work item W16.2 |
| G2 | T2: at least 60 percent of the selected subset | after work item W16.11 |
| G3 | T2: at least 85 percent of the selected subset and 100 percent of the list "must pass" (about 300 files: `path`, `events`, `buffer`, `util`, `url`, `querystring`, `string_decoder`, `assert`, `fs` without permissions and observation, `os`, `process`, `child_process`, `timers`, `stream`, `zlib`, `crypto` hash, hmac and random, `module`, `http` on the loopback interface, `net`, `test-typescript*`) | release 0.1.6 |
| G4 | T3: at least 80 percent of the packages with a test result equal to Node.js or differing by at most 2 percent; T4: at least 70 percent of the projects finish `build` | release 0.1.6 |
| G5 | T6: at least 95 percent identical trees | release 0.1.6 |
| G6 | T7: at least 90 percent of the tests of the stable surface; scenario C19 passes on the machines of section 5.3 | release 0.1.6 |

The thresholds of G1 to G5 follow the plan; the threshold of G6 is set by this
specification.

### 5.3 Functional criteria on clean machines

Machines: (1) Debian 13 (minimal installation), (2) Windows 11 on x86_64,
(3) Windows 11 on aarch64. On each only Nurt is installed: no `node`, `npm`,
`nvm`, `corepack`, no Python and no C compiler (the tests that need `node-gyp`
are excluded).

| No. | Scenario | Control command | Expected result |
|---|---|---|---|
| C1 | script file | `node /opt/test/hello.js` with the script `console.log(process.version, process.argv.length)` | `v26.14.0` and 2, exit code 0 |
| C2 | `-e` and `-p` | `node -e "console.log(1+1)"` and `node -p "[1,2,3].map(x=>x*2).join()"` | `2` and `2,4,6` |
| C3 | ESM | `node /opt/test/m.mjs` with `import fs from 'node:fs'; import {x} from './lib.mjs'; console.log(await Promise.resolve(x))` | the value of `x`, exit code 0 |
| C4 | `exports` of a package | a project with `node_modules/pkg/package.json` that has `exports` with the conditions `import` and `require` | `require('pkg')` and `import 'pkg'` load different files |
| C5 | exit code | `node -e "process.exit(7)"`; `node -e "throw new Error('x')"` | codes 7 and 1; the error message on standard error |
| C6 | `child_process` | `node -e "console.log(require('child_process').execSync('echo ok').toString())"` | `ok`; the shell is the `sh` compatibility interpreter (Debian) or the `cmd` compatibility interpreter (Windows) |
| C7 | HTTP | `node /opt/test/server.js & curl http://127.0.0.1:8080/` with a script that calls `http.createServer` | the response of the server, exit code 0 |
| C8 | `npm install` | `cd /opt/test/proj && npm install express && node -e "require('express')"` | the package is installed, `package-lock.json` is created, exit code 0; the tree agrees with the oracle |
| C9 | `npm ci` | `npm ci` in a project with `package-lock.json` | `node_modules` agrees with the lockfile, exit code 0 |
| C10 | `npm run` | a project with `"scripts": {"build": "echo a && echo b"}`; `npm run build` | `a`, `b`, exit code 0; on Windows executed by the `cmd` compatibility interpreter |
| C11 | `npx` | `npx --yes cowsay hello` (a pure JavaScript package) | the output of the program, exit code 0 |
| C12 | tool programs | `npx prettier --check x.js`, `npx eslint x.js`, `npx tsc --version`, `npx vite build` in the model project | results agree with the oracle; the run time is at most 5 times that of Node.js |
| C13 | no `node` in the system | `command -v node` returns the path of a link to `nurt`; `ldd $(readlink -f $(command -v node))` shows no `libnode` or `libv8` | satisfied |
| C14 | invocation by other programs | a script with `#!/usr/bin/env node`; `python -c "import subprocess;subprocess.run(['node','-e','1'])"`; the hooks `husky` and `lint-staged` | scripts run, exit codes agree |
| C15 | Windows: `npm.cmd` | `cmd /c npm run build` | the result of C10 |
| C16 | undo of an installation | `npm install lodash` followed by `nurt undo` | `node_modules/lodash` and the change of `package.json` are undone |
| C17 | start time | `node -e "1"` repeated 50 times | median at most 15 ms |
| C18 | size | `ls -l /usr/local/bin/nurt` after adding the Node layer | the size is recorded in the report; the size has no limit |
| C19 | native add-ons | `bcrypt`: `hashSync` and `compareSync` agree; `better-sqlite3`: an in-memory database accepts `CREATE TABLE`, `INSERT`, `SELECT` with a bound parameter; `sharp`: a PNG of 8 by 8 pixels is resized to 4 by 4 and the output size is read; `@parcel/watcher`: `subscribe` on a temporary directory receives the event of a created file; `esbuild`: `build` of a one-line entry returns the expected code | every check passes, exit code 0, on all three machines |
| C20 | TypeScript | `node hello.ts` with annotations prints the expected text; `.mts` and `.cts` files run as ES module and CommonJS; `node -e "const x: number = 1; console.log(x)"` prints `1`; `node --no-strip-types hello.ts` ends with `ERR_UNKNOWN_FILE_EXTENSION` and exit code 1; a file with `enum` ends with `ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX` and exit code 1; `node --experimental-transform-types x.ts` ends with `bad option` and exit code 9 | as described |
| C21 | Windows aarch64 | scenarios C1 to C10 and C15 on Windows 11 aarch64 | the same results as on x86_64 |

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
