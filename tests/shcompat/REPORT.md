<!--
Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
https://github.com/DanacoOfficial | support@danaco-group.pl

Module:           tests/shcompat/REPORT.md
Responsibility:   Conformance report of the sh and bash interpreter against the Oils spec tests.
Dependencies:     tools/shcompat/spec_runner.py
Author:           Danaco Official
Version:          0.1.13, 2026-12-04
License:          see the LICENSE file or https://www.danaco-group.pl
-->

# Conformance of nurt-shcompat

The report compares the interpreter with the spec tests of the Oils project
(Apache-2.0), revision `d114978ca467143f171a835cbcbe8ab6ccc009a7`, and with the
shells of the system. `tools/shcompat/run-conformance.sh` replaces the table
below with the measured values of the interpreter.

## Reference shells

The spec tests were run against the shells of the system. The values are the
share of cases whose stdout, stderr and exit status equal the expectation of the
spec file for the label of the shell (`bash` or `dash`). A file counts for a
shell only when its `compare_shells` line names the label of that shell.

| Shell | Version | Cases | Pass | Pass rate |
| --- | --- | ---: | ---: | ---: |
| `bash` | 5.3-2ubuntu1 | 2410 | 2195 | 91.1% |
| `dash` | 0.5.12-12ubuntu3 | 1638 | 1404 | 85.7% |

## Interpreter

| Interpreter | Cases | Pass | Pass rate | Pass rate where the reference passes | Same output as the reference |
| --- | ---: | ---: | ---: | ---: | ---: |
| `nurt bash` | 2410 | not measured | not measured | not measured | not measured |
| `nurt sh` | 1638 | not measured | not measured | not measured | not measured |

The interpreter was written without a build in the working session of this
change, so the measurement belongs to the control before the merge:

```
tools/shcompat/run-conformance.sh --nurt target/release/nurt
```

The command downloads the pinned revision of the spec tests, verifies its
SHA-256 checksum, runs every case in bash, dash, `nurt bash` and `nurt sh`,
writes this file with the per-file tables and runs the integration scenarios of
`tests/shcompat/integration`.
