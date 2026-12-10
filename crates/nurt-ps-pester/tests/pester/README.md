<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           crates/nurt-ps-pester/tests/pester/README.md -->
<!-- Responsibility:   Documents the tests of the built-in Pester subset. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Tests of the Pester subset

The files `*.Tests.ps1` test the built-in Pester module of the crate
`nurt-ps-pester`. Each file states its expected result in one line:

```text
# expect: passed=6 failed=0 skipped=0
```

The counts are those of `Invoke-Pester -PassThru`: `PassedCount`,
`FailedCount` and `SkippedCount`. Files that expect failures
(`failing.Tests.ps1`, `fixture-failure.Tests.ps1`) check that the run reports
failures of tests, blocks and fixtures.

The ignored test `subset_runs_with_the_expected_counts` in
`tests/pester_subset.rs` runs every file with the interpreter and compares the
counts. It needs the program that runs PowerShell files in the variable
`NURT_PS_BIN` and is started with
`cargo test -p nurt-ps-pester --test pester_subset -- --ignored`.

## Behaviour that differs from Pester 5

- Describe and Context run their script block at once; there is no separate
  discovery phase. Code of a test file outside a block runs when the file
  starts.
- The variables and functions that BeforeAll and BeforeEach define are
  promoted to the global scope while the enclosing block runs and are removed
  when it ends.
- Set-ItResult ends the test and reports it as skipped for every switch.
- The mock of a command is a function in the global scope; the original
  command is restored when the block or the test that created the mock ends.
- Should -Invoke counts the calls of the current test unless -Scope names a
  block.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
