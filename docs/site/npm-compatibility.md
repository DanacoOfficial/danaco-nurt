---
title: Compatibility with npm packages
order: 17
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/npm-compatibility.md -->
<!-- Responsibility:   Documents the measured compatibility of Nurt with npm packages and projects. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Compatibility with npm packages

An existing Node.js project should run in Nurt without a change: `nurt node`, `nurt npm` and `nurt npx` (or the executable under the names `node`, `npm`, `npx`) take the place of Node.js and npm. This page states how many real packages and projects do so, how the number is measured and what still differs.

<a id="result"></a>

## Result

Measured on 30 December 2026 with 361 packages and 26 projects. After the exclusions described below, 350 packages and 24 projects are compared.

| Compared | Packages | Projects |
|---|---|---|
| Everything equal: exit codes, output, installed tree and lockfile | **341/350 (97.4%)** | **23/24 (95.8%)** |
| Exit codes and output equal | 344/350 (98.3%) | 23/24 (95.8%) |
| Installed tree equal | 345/350 (98.6%) | 24/24 (100%) |
| Lockfile equal | 347/350 (99.1%) | 24/24 (100%) |

The first row is the strict measure. `node-gyp` and `lerna` miss it because `encoding` 0.1.18 appeared in the registry between the run of npm and the run of Nurt, so the two installed different versions. Repeated right after npm, `node-gyp` is equal; the table keeps the result of the full run.

<a id="method"></a>

## Method

The suite is in `tests/compat/npm`. Its list `packages.tsv` holds the packages of the measurement with exact versions: libraries, command line tools (compilers, linters, bundlers, test runners), servers, frameworks, database clients, packages with native modules and packages with installation scripts. For every package a probe program calls the main function of the package, and for a tool the probe runs the real command on a small project. A second set holds whole projects that are installed, built and tested.

Every case runs twice in equal empty folders on a Linux virtual machine: once with Node.js 26.14.0 and its npm, once with Nurt. A case counts as working unchanged when all of the following are equal:

- the exit code of every step;
- the standard output of every step, after the removal of colors, durations, clock times and the absolute folder;
- the installed tree: every package of `node_modules` with its version, the number and the names of its files and the executables of `.bin`;
- the core fields of `package-lock.json` (`version`, `resolved`, `integrity`, `dev`, `optional`, `peer`, `link`).

A case leaves the denominator, with its reason in the report, when the same step fails with Node.js, because a result cannot be compared with a failure of the original: a package that does not work on the version of Node.js, a command that needs a service or a network resource that the machine lacks, or output that changes between two runs of Node.js.

<a id="repeat"></a>

## Repeating the measurement

On a throw-away Linux machine (the packages run their installation scripts):

```text
tests/compat/npm/run.sh all
```

The command downloads Node.js, builds `nurt` in release mode, runs every case on both sides, compares them and measures the times. It writes `result.json`, `result.md`, `bench.json` and `bench.md` to `~/compat-out`. The steps `setup`, `pin`, `suite` and `bench` run alone. `tests/compat/npm/selftest.py` checks the suite itself.

<a id="times"></a>

## Times

Medians of 5 runs in seconds, npm / Nurt, on the same Linux virtual machine. The audit and the funding messages of npm are off, and all runs of npm come before those of Nurt:

| Package | Empty cache | Filled cache, no lockfile | Filled cache, `ci` from the lockfile |
|---|---|---|---|
| `lodash` | 0.39 / 0.20 | 0.35 / 0.14 | 0.33 / 0.13 |
| `express` | 0.93 / 0.59 | 0.50 / 0.13 | 0.39 / 0.12 |
| `typescript` | 0.64 / 0.33 | 0.39 / 0.17 | 0.34 / 0.12 |
| `eslint` | 1.38 / 0.71 | 0.78 / 0.22 | 0.54 / 0.20 |
| `vite` | 1.46 / 1.28 | 0.60 / 0.28 | 0.31 / 0.20 |
| `jest` | 3.81 / 2.52 | 1.96 / 0.70 | 1.25 / 0.45 |

Starting a program is not faster in every case: an empty program takes 8 ms in Nurt and 19 ms in Node.js, but a program that calls `console.log` takes 26 ms against 19 ms, and one that loads four core modules 29 ms against 22 ms.

<a id="differences"></a>

## Known differences

- **Native modules built directly on V8**: Nurt has its own JavaScript engine and provides the functions of V8 that such modules call. `re2` 1.28.0 loads and gives the results of Node.js on Linux x64. A module that needs another function of V8 does not load, and on Windows none of these modules loads. Modules built on Node-API load on every system.
- **Native modules built directly on libuv**: Nurt provides the handles, timers, work queue, locks and threads of libuv that such modules call. `sqlite3` 6.0.1 and `sodium-native` load and give the results of Node.js on Linux x64. A module that runs a loop of its own (`uv_run`, `uv_loop_init`) gets an error.
- **Reports of `next build`, `c8` and `webpack-cli`** differ in some lines: the sizes of the compressed files, the coverage of branches, and the path of the executable.
- **`lerna`**: in the repetition npm installed the package of `nx` for musl beside the one for glibc; Nurt installs only the one that fits the machine.
- **`serialport`** is built from source in both cases, but the folder of the build holds more intermediate files.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
