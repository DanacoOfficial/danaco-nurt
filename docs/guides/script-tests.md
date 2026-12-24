---
name: script-tests
description: Writing and running tests of Nurt scripts with nurt test: test functions, assertions, the test directory, the report and the exit code.
commands: [assert, verify, find, create, write, undo]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/script-tests.md -->
<!-- Responsibility:   Guide: writing and running tests of Nurt scripts with nurt test: test functions, assertions, the test directory, the report and the exit code. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# script-tests

`nurt test` runs tests written in Nurt, reports them and ends with an exit code that a build or a hook can read. It is the counterpart of `node --test`, Pester and bats.

## A test file

A test file is a program of the language named `NAME.test.nurt`. Every function without parameters whose name starts with `test_` is a test; the other functions are helpers that the tests call.

```nurt
define test_the_log_is_found() {
    steps {
        create "out" type: directory
        create "out/a.log" type: file
    }
    find "out" glob: "*.log" |> assert count: 1
}

define test_nothing_else_is_found() {
    create "out" type: directory
    find "out" glob: "*.tmp" |> assert count: 0
}
```

Every test runs in a test directory of its own, so the second test creates the directory that it searches: it does not see the files that the first one created.

A file with no `test_` function is one test: it passes when the program ends without an error. A test is the program of the file followed by the call of the function, so statements outside the functions run before every test and serve as its setup. A body that changes more than one thing is a `steps` block, as in every other program.

## Assertions

The assertions are the stages of the language. `assert` states one condition about the records before it (`count`, `paths`, `exit_code`, `all`, `any`, `empty`, `contains`, `if_match`) and ends the test with `E_ASSERT` and the evidence when it does not hold. `verify` checks a change after it was applied. The first assertion that does not hold fails the test; the report gives its code and message.

| node:test, bats, Pester | Nurt |
|---|---|
| `assert.strictEqual(files.length, 2)` | `find "out" glob: "*.log" \|> assert count: 2` |
| `run ./tool; [ "$status" -eq 0 ]` | `run ["./tool"] \|> assert exit_code: 0` |
| `$out \| Should -Match 'ok'` | `run ["./tool"] \|> assert contains: "ok"` |

## Test directory and undo

Each test has a test directory. A fresh directory is the call option `base` of the test, so a relative path such as `"out/a.log"` leads into it, and the directory is removed when the test ends, whether it passed or not. The trash session of the test is undone with `undo session: true`, so a change that the test made to an absolute path is undone too, within the limits of the trash; an effect that cannot be undone, such as a request that changes a remote system, is not. A test that writes outside its test directory should say so in its name. The test directory is not a copy-on-write layer of `run … sandbox: true`: a change outside it reaches the real files.

## Running

```text
nurt test
nurt test tests
nurt test tests/rotate.test.nurt --filter keeps
nurt test --list
nurt test --bail --timeout 30s
nurt test --json
```

Without a path `nurt test` searches the current directory. The result lists the tests that failed and ends with the counts:

```text
FAIL tests/rotate.test.nurt::test_keeps_seven (41 ms)
     E_ASSERT: the assertion count does not hold
tests: 5 passed, 1 failed (6 total, 233 ms)
```

The exit code is 0 when every test passed, 1 when a test failed or none was found, and 2 for an invalid option. In a pipeline of continuous integration the line `nurt test --json` gives the document with `passed`, `failed`, `total`, `elapsed_ms` and the list `tests`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
