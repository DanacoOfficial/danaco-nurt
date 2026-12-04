<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           spec/node-engine-benchmark.md -->
<!-- Responsibility:   Documents Node engine benchmark. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Node engine benchmark

This document is the procedure for the measurement that decides the engine of
the Node layer (section 2 of [node.md](node.md)): the start time, the compute
time, the installation time, the conformance to test262, the growth of the
executable and the build time of QuickJS-NG, Boa and `deno_core` with V8,
compared with Node.js 26.14.0. The measurement runs once, in the full check of
release 0.1.6, on a machine that builds nothing else. The definitions of the
suites are in `bench/suites/`; the program is `nurt-bench suite`.

$1

| Value | How | Where it is recorded |
|---|---|---|
| start time | suite `js-startup`: 50 runs of `-e 1` and of smaller scripts | `results/js-startup/<subject>.json` |
| compute time | suite `js-compute`: `fib(30)`, sorting, JSON, strings, `acorn` on a 9.1 MB file, `terser` on a 544 KB file | `results/js-compute/<subject>.json` |
| gate scenarios | suite `js-compute`: `tsc --version` and `npm run build` of the model project | `results/js-compute/<subject>.json` |
| installation time | suite `npm-install`: `npm ci` cold and warm, `npm install` without a lock file, `npx` of a local program | `results/npm-install/<subject>.json` |
| conformance | test262 at one pinned commit, one run per engine | `results/facts.toml` and the logs |
| size of the executable | stripped size of each engine program, size of `nurt` against release 0.1.5 | `results/facts.toml` |
| build time | clean release build of each engine program | `results/facts.toml` |

The subjects of the measurement:

| Subject | Layer | Program | Version |
|---|---|---|---|
| `node` | node | the reference: `node`, `npm`, `npx` of the official archive | Node.js 26.14.0, npm 11.21.3, V8 14.6.202.34 |
| `nurt` | node | `nurt` started as `node`, `npm`, `npx` | the checkout of `release-0.1.6` |
| `quickjs-ng` | engine | `qjs` | QuickJS-NG v0.18.0, the engine that `rquickjs` 0.15.0 bundles |
| `boa` | engine | `boa` of the crate `boa_cli` | 0.22.0 |
| `v8` | engine | `deno-core-runner` of `bench/engines/deno-core-runner` | `deno_core` 0.413.0, crate `v8` 150.4.0 |

A scenario of the layer `engine` needs only a program that runs a script file
and has `console.log`; it runs on every subject. A scenario of the layer
`node` needs the Node.js programming interface and runs on `node` and `nurt`
only. The suites therefore compare the three engines on the engine scenarios
and `nurt` with `node` on all scenarios.

$1

Requirements: Linux x86_64 with at least 16 GiB of memory and 30 GiB of free
disk, access to the network, `git`, `cmake`, a C compiler, `curl`, `python3`
and the Rust toolchain of the workspace (1.98 or later). Nothing else runs on
the machine during the measurement: the check of the release does not build in
parallel, the machine has a fixed CPU frequency policy, and no other user is
logged in. Record the machine in the file `results/machine.txt`:

```text
export WORK=/srv/nurt-engine-benchmark
export REPO=/srv/nurt-release-0.1.6
mkdir -p "$WORK"/engines "$WORK"/bin/nurt "$WORK"/downloads "$WORK"/results
{ uname -a; lscpu; grep MemTotal /proc/meminfo; rustc --version; cmake --version | head -n 1; } > "$WORK"/results/machine.txt
```

`REPO` is a checkout of `release-0.1.6` that contains the work items W16.1
(engine adapter) and W16.4 to W16.19 or the later state of the branch; the
measurement of the subject `nurt` needs `nurt` with the feature `node`.

$1

Every build is timed with the shell keyword `time`; the `real` value is the
build time in seconds and goes to the facts file (section 6). The commands run
one after the other.

$1

```text
cd "$WORK"/downloads
curl -fLO https://nodejs.org/dist/v26.14.0/node-v26.14.0-linux-x64.tar.xz
curl -fLO https://nodejs.org/dist/v26.14.0/SHASUMS256.txt
grep ' node-v26.14.0-linux-x64.tar.xz$' SHASUMS256.txt | sha256sum -c -
tar -xJf node-v26.14.0-linux-x64.tar.xz -C "$WORK"/engines
export NODE_BIN="$WORK"/engines/node-v26.14.0-linux-x64/bin
"$NODE_BIN"/node -p "process.versions.node + ' ' + process.versions.v8"
"$NODE_BIN"/npm --version
```

The expected output is `26.14.0 14.6.202.34` and `11.21.3`.

$1

```text
git clone --depth 1 --branch v0.18.0 https://github.com/quickjs-ng/quickjs "$WORK"/engines/quickjs-ng
cd "$WORK"/engines/quickjs-ng
cmake -B build -DCMAKE_BUILD_TYPE=Release
time cmake --build build -j "$(nproc)"
strip -o "$WORK"/bin/qjs build/qjs
stat -c %s "$WORK"/bin/qjs
```

The tag `v0.18.0` equals the engine of `rquickjs` 0.15.0: its file
`quickjs/quickjs.h` defines `QJS_VERSION_MAJOR 0`, `QJS_VERSION_MINOR 18` and
`QJS_VERSION_PATCH 0`. `rquickjs` applies patches (stack check, atomic class
identifiers, MSVC), which the program `qjs` does not have; the measurement of
the integrated engine is made again with `nurt` itself (section 5.3).

$1

```text
time cargo install boa_cli --version 0.22.0 --locked --root "$WORK"/engines/boa
strip -o "$WORK"/bin/boa "$WORK"/engines/boa/bin/boa
stat -c %s "$WORK"/bin/boa
git clone --depth 1 --branch v0.22 https://github.com/boa-dev/boa "$WORK"/engines/boa-src
cd "$WORK"/engines/boa-src
cargo build --release -p boa_tester
```

The build time of Boa is the `real` value of `cargo install`. The second part
builds the test262 runner of Boa (section 4).

$1

```text
cd "$REPO"
time cargo build --release --manifest-path bench/engines/deno-core-runner/Cargo.toml --target-dir "$WORK"/engines/deno-core-runner-target
strip -o "$WORK"/bin/deno-core-runner "$WORK"/engines/deno-core-runner-target/release/deno-core-runner
stat -c %s "$WORK"/bin/deno-core-runner
```

The crate `v8` downloads the static library of V8 from GitHub during this
build; the time of the download is part of the build time, and the report
states it. A second figure is the build time with the library already in the
cache: remove the directory `deno-core-runner-target`, keep the cache of the
crate `v8` (`RUSTY_V8_ARCHIVE` set to the downloaded file), and build again.

$1

```text
cd "$REPO"
time cargo build --release --locked -p nurt-cli
cargo build --release --locked -p nurt-bench
stat -c %s target/release/nurt
ln -sf "$REPO"/target/release/nurt "$WORK"/bin/nurt/node
ln -sf "$REPO"/target/release/nurt "$WORK"/bin/nurt/npm
ln -sf "$REPO"/target/release/nurt "$WORK"/bin/nurt/npx
```

The links select the personality by the name of the program. For the size
against release 0.1.5 (criterion C18) build the baseline in a second worktree
and compare the sizes of the two executables built with the same profile:

```text
git -C "$REPO" worktree add "$WORK"/nurt-0.1.5 origin/release-0.1.5
cd "$WORK"/nurt-0.1.5
cargo build --release --locked -p nurt-cli
stat -c %s target/release/nurt
```

The growth contains everything that release 0.1.6 added, not only the Node
layer. When criterion C18 fails, build `release-0.1.6` once more with the
default features of `nurt-cli` minus `node` and record the difference of that
build and the full build in the report, so that the growth caused by the Node
layer is known.

$1

All runs use one checkout of test262 at the commit
`b0d6185d13764bb1aef168218a1a034d646a70a3` (the head of `tc39/test262` on
2026-12-03):

```text
git clone https://github.com/tc39/test262 "$WORK"/test262
git -C "$WORK"/test262 checkout b0d6185d13764bb1aef168218a1a034d646a70a3
```

$1

```text
cd "$WORK"/engines/quickjs-ng
ln -sfn "$WORK"/test262 test262
build/run-test262 -m -c test262.conf -a 2>&1 | tee "$WORK"/results/test262-quickjs-ng.log | tail -n 5
```

The last line has the form `Result: F/T errors, E excluded, S skipped`.
`passed` is `T - F`, `failed` is `F`, `skipped` is `E + S`.

$1

```text
cd "$WORK"/engines/boa-src
target/release/boa_tester run --test262-path "$WORK"/test262 --suite test --output "$WORK"/results/test262-boa -c test262_config.toml 2>&1 | tee "$WORK"/results/test262-boa.log | tail -n 20
```

The totals are in `results/test262-boa/latest.json` (`t` tests in total, `o`
passed, `i` ignored, `p` panics) and at the end of the log. `failed` is
`t - o - i`.

$1

`test262-harness` with `eshost` runs test262 on a program that has the
interface of a known host. The program `deno-core-runner` does not have it, so
V8 is measured through the V8 of the reference Node.js (V8 14.6.202.34). The V8
of `deno_core` 0.413.0 is a later version of the same engine; the figure is a
lower bound for it, and the facts file names the version that was measured.

```text
"$NODE_BIN"/npm install --prefix "$WORK"/harness test262-harness@10.0.0
"$WORK"/harness/node_modules/.bin/test262-harness --host-type=node --host-path="$NODE_BIN"/node --test262-dir "$WORK"/test262 -t 8 --reporter simple "$WORK/test262/test/language/**/*.js" "$WORK/test262/test/built-ins/**/*.js" "$WORK/test262/test/annexB/**/*.js" --features-exclude=Temporal,ShadowRealm,decorators,import-defer,source-phase-imports,explicit-resource-management 2>&1 | tee "$WORK"/results/test262-v8.log | tail -n 5
```

The harness prints the numbers of the tests that ran, passed and failed; the
number of tests that the exclusion of features left out is the difference to
the number of files.

$1

The three runners apply their own lists of excluded features, so the counts
are comparable only in their ratio `passed / (passed + failed)` and in the
list of the features that each runner leaves out; the report copies both. The
runner `nurt-js-test262` (work item W16.2) runs every engine behind the trait
`JsEngine` with one list; when it exists its counts replace this table for the
decision, and its baseline is the file `tests/js/test262-baseline.toml`
(section 7.1).

$1

$1

```text
cat > "$WORK"/subjects.toml <<EOF
format = "nurt-bench-subjects/1"
reference = "node"

[[subject]]
name = "node"
layer = "node"
node = "$NODE_BIN/node"
npm = "$NODE_BIN/npm"
npx = "$NODE_BIN/npx"
path_prepend = ["$NODE_BIN"]

[[subject]]
name = "nurt"
layer = "node"
node = "$WORK/bin/nurt/node"
npm = "$WORK/bin/nurt/npm"
npx = "$WORK/bin/nurt/npx"
path_prepend = ["$WORK/bin/nurt"]

[[subject]]
name = "quickjs-ng"
layer = "engine"
node = "$WORK/bin/qjs"

[[subject]]
name = "boa"
layer = "engine"
node = "$WORK/bin/boa"

[[subject]]
name = "v8"
layer = "engine"
node = "$WORK/bin/deno-core-runner"
EOF
```

The field `node` is the command that runs a script file, `npm` and `npx` are
the commands of the package manager and the package runner, and `path_prepend`
lists directories that are put at the front of `PATH` for every process of the
subject, so that a script that starts `node` (the `tsc` of `node_modules/.bin`
does) reaches the subject.

$1

```text
cd "$REPO"
target/release/nurt-bench suite run --suite bench/suites/js-startup.toml --suite bench/suites/js-compute.toml --suite bench/suites/npm-install.toml --subjects "$WORK"/subjects.toml --work "$WORK"/suite-work --definitions bench/suites --out "$WORK"/results 2>&1 | tee "$WORK"/results/suite-run.log
```

The program prepares each suite once with the reference subject (downloads of
the input files with a check of the SHA-256, installation of `typescript`
5.9.3 and of the model projects with the real npm), then runs every scenario
for every subject, one run after the other, and writes
`results/<suite>/<subject>.json`. A scenario that fails does not stop the
others; its result has the status `failed` and the reason. The exit code is 1
when a scenario failed. The options `--subject NAME`, `--scenario ID` and
`--repeats N` limit a run, for example to repeat one scenario.

The suites need the network (registry and `cdn.jsdelivr.net`). The scenarios of
`npm-install` take the longest; the scenarios `acorn-typescript` and
`terser-lodash` take minutes on engines without a JIT. The limits of time are
in the suite files.

$1

Values that the suites do not produce are written by hand into
`results/facts.toml`, in the format `nurt-bench-facts/1`: one `[[subject]]`
entry per subject with the fields of section 6.4. The sources of the values:

| Field | Source |
|---|---|
| `engine` | `process.versions.v8` of the reference; `qjs --help` or the tag for QuickJS-NG; the crate version for Boa; `v8::V8::get_version()` or the crate version for V8; `process.versions.quickjs` printed by `nurt node -p` for `nurt` |
| `binary_bytes` | the stripped size of the engine program (sections 3.2 to 3.4); for `nurt` the size of `target/release/nurt` |
| `baseline_binary_bytes` | only for `nurt`: the size of `target/release/nurt` of release 0.1.5 (section 3.5) |
| `build_seconds` | the `real` value of the timed build of the subject (section 3) |
| `test262_passed`, `test262_failed`, `test262_skipped` | section 4 |

$1

```text
cd "$REPO"
target/release/nurt-bench suite compare "$WORK"/results --gates bench/suites/gates.toml --facts "$WORK"/results/facts.toml
```

The command writes `results/comparison.md` and `results/comparison.json`
and prints the report: the median times with the ratio to the reference, the
verdicts of the gates, the facts and the scenarios whose output differs from
the output of the reference. The exit code is 0 when no gate has the verdict
`FAIL` and no output differs.

$1

All files are UTF-8. The format identifier of a file is the first field and is
checked on loading.

$1

| Field | Type | Default | Meaning |
|---|---|---|---|
| `format` | text | | `nurt-bench-suite/1` |
| `id` | text | | identifier of the suite; the name of its result directory |
| `description` | text | | description |
| `prepare` | list of steps | empty | steps run once per invocation, in the work directory, with the reference subject |
| `scenario` | list of scenarios | | at least one |

A scenario has the fields:

| Field | Type | Default | Meaning |
|---|---|---|---|
| `id` | text | | identifier, unique in the suite |
| `description` | text | | what the scenario measures |
| `layer` | `engine` or `node` | | the layer the scenario needs |
| `argv` | list of text | | command line; the words `{node}`, `{npm}`, `{npx}` expand to the command of the subject (several words), and `{reference_node}`, `{reference_npm}`, `{reference_npx}` to the command of the reference |
| `repeats` | integer 1 to 1000 | 10 | number of timed runs |
| `warmup` | integer | 0 | runs before the timed runs; their times are dropped |
| `timeout_seconds` | integer | 600 | time limit of one run; a run that exceeds it is killed with its process group and the scenario fails |
| `expect_exit` | integer | 0 | expected exit code |
| `expect_stdout` | text | none | text that the standard output must contain |
| `compare_output` | boolean | false | whether the output is compared between the subjects |
| `cwd` | text | directory of the scenario | working directory |
| `prepare` | list of steps | empty | steps run once per subject before the first run |
| `each` | list of steps | empty | steps run before every run, also before the warm-up runs |

The text placeholders, usable anywhere in a string, are `{subject}`, `{work}`
(the shared work directory), `{dir}` (the directory of the scenario and
subject, `<work>/runs/<subject>/<scenario>`, emptied before the scenario),
`{suites}` (the directory of the definitions) and `{cache}` (the package
cache of the subject, `<work>/cache/<subject>`). A relative path is relative
to `{dir}`.

A step is a table with the field `kind`:

| `kind` | Fields | Action |
|---|---|---|
| `run` | `argv`, `cwd`, `timeout_seconds` (1800), `skip_if_exists` | runs a program and requires exit code 0; the step is skipped when the path `skip_if_exists` exists |
| `download` | `url`, `path`, `sha256` | downloads a file and checks its SHA-256; a file with that hash is kept |
| `remove` | `path` | removes a file or directory; a missing path is not an error |
| `copy` | `from`, `to`, `skip_if_exists` | copies a file or directory tree, following symbolic links |
| `assemble` | `output`, `parts` | writes a script from parts: `text` (literal), `file` (content of a file), `wrapped` (content of a file in a function whose parameters `exports`, `module`, `define`, `require` are undefined, so that a library in the universal module format defines a global object), `json_string` (the statement `var <name> = <JSON string of the file>;`) |

A step writes only below the work directory; any other destination is refused.

$1

| Field | Type | Meaning |
|---|---|---|
| `format` | text | `nurt-bench-subjects/1` |
| `reference` | text | name of the subject that the other subjects are compared with |
| `subject` | list | the subjects |

A subject has `name`, `layer` (`engine` or `node`), `node` (the command that
runs a script file; the program and its leading arguments, split like a
command line, with absolute paths), `npm` and `npx` (optional) and
`path_prepend` (optional list of directories).

$1

The file `results/<suite>/<subject>.json` has the fields `format`, `suite`,
`subject`, `reference`, `layer`, `host` (`linux`, `windows`, `macos`), `cpus`,
`started` (RFC 3339) and `scenarios`. A scenario result has `id`, `layer`,
`status` (`ok`, `failed`, `skipped`), `compare_output`, `message` (reason of a
failure or skip), `output` (the first 200 characters of the standard output of
the last run), `samples_ms` (the times of the timed runs in milliseconds, in the
order of the runs) and `summary` with `count`, `min_ms`, `median_ms`,
`mean_ms`, `p90_ms` (nearest rank) and `max_ms`. The time of a run is the wall
clock time from the start of the process to its exit.

$1

A gate has `id`, `description`, `kind`, `suite`, `scenario` and `max`. The
kind `ratio` is the median time of the subject divided by the median time of
the reference for the scenario; `median_ms` is the median time of the subject;
`binary_growth_bytes` is `binary_bytes` minus `baseline_binary_bytes` of the
facts of the subject. A gate passes
when the value is at most `max`; it has the verdict `no data` when a result or
a fact is missing, which is not a failure.

The gates of `bench/suites/gates.toml`:

| Gate | Value | Limit | Source |
|---|---|---|---|
| `Q-W16-1-tsc-version` | ratio, scenario `tsc-version` of `js-compute` | at most 10 | gate Q-W16-1 of the project: otherwise V8 becomes a work item of release 0.1.7 |
| `Q-W16-1-npm-run-build` | ratio, scenario `npm-run-build` of `js-compute` | at most 10 | gate Q-W16-1 |
| `C12-tsc-version` | ratio, scenario `tsc-version` | at most 5 | criterion C12 of [node.md](node.md) |
| `C17` | median of `eval-1` of `js-startup` in milliseconds | at most 15 | criterion C17 |
| `C18` | growth of the executable in bytes | at most 12000000 | criterion C18 |

The facts file has `format` and one `[[subject]]` entry per subject with
`name`, `engine` (version text), `binary_bytes`, `baseline_binary_bytes`,
`build_seconds`, `test262_passed`, `test262_failed` and `test262_skipped`; every
field except `name` is optional.

$1

The measurement does not write into the repository. The following files are
created in the repository after the measurement, by the work items named in
the table, with the formats below; none exists before.

| File | Created by | Content |
|---|---|---|
| `tests/js/test262-baseline.toml` | W16.2, from the first run of `nurt-js-test262` | the baseline of test262 for the engine of `nurt` |
| `tests/node/status.toml` | W16.20, from the first run of the imported tests of Node.js | the status of every selected test of `nodejs/node` |

$1

| Field | Type | Meaning |
|---|---|---|
| `format` | text | `nurt-test262-baseline/1` |
| `test262_commit` | text | the commit of test262 that was run |
| `engine` | text | engine and version, for example `quickjs-ng 0.18.0 (rquickjs 0.15.0)` |
| `runner` | text | `nurt-js-test262` and its version |
| `totals` | table | `passed`, `failed`, `skipped` |
| `skip` | list of tables | `path` (a pattern of paths below `test/`) and `reason`; the tests that the runner does not run |
| `expected_failure` | list of tables | `path` (one test file), `mode` (`default`, `strict`), `reason`; the tests that run and fail |

A change must not reduce `passed` and must not add an `expected_failure` entry
without a reason; the check of the runner compares the result with the file.

$1

| Field | Type | Meaning |
|---|---|---|
| `format` | text | `nurt-node-status/1` |
| `node_version` | text | the tag of `nodejs/node` that the tests come from, `v26.14.0` |
| `test` | list of tables | `path` (relative to the root of `nodejs/node`), `status` (`pass`, `fail`, `skip`), `reason` (required for `fail` and `skip`), `group` (`must_pass` for the list of gate G3, otherwise empty) |

$1

The report of section 5.4 goes to Danaco Official with the files of
`results/`. The decision rules are:

1. When `Q-W16-1-tsc-version` or `Q-W16-1-npm-run-build` has the verdict
   `FAIL`, release 0.1.6 keeps QuickJS-NG and the V8 backend (cargo feature
   `engine-v8`, built from `deno_core`) becomes a work item of release 0.1.7.
2. When the ratio of the passed tests of QuickJS-NG in test262 is lower than
   85 percent of the tests that it runs (gate G1 of [node.md](node.md)) and
   Boa reaches the gate, the Boa backend becomes the fallback engine of work
   item W16.1; the decision is Danaco Official's.
3. When `C17` or `C18` has the verdict `FAIL`, the cause is found and removed
   before the release; the numbers go to the report.

The measurement is repeated on Windows 11 (x86_64 and aarch64) and on macOS
with the same suite files: the subjects file names the executables of those
systems with `.exe` where needed and forward slashes in the paths, and the
links of section 3.5 are hard links `node.exe`, `npm.exe` and `npx.exe` to
`nurt.exe`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
