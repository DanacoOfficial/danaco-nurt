<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/system/README.md -->
<!-- Responsibility:   Documents the tests and test data of the system crates: documentation of groups, recorded launchctl output, cross-system runs and a sample system root. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-10 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# System tests

Tests and test data of the system crates (`nurt-sys`, `nurt-syslog`,
`nurt-net`, `nurt-sched`, `nurt-service`, `nurt-programs`).

| Directory | Content | Used by |
|---|---|---|
| `documentation` | `docs_groups.rs`: the documentation of the system groups agrees with the command catalog. | `nurt-sys`: integration test target `docs_groups` (declared in `crates/nurt-sys/Cargo.toml`) |
| `launchctl` | Recorded output of `launchctl print` for macOS 13, 14 and 15 and for services in several states; exit codes in `exit-codes.toml`. | `nurt-sys`: unit tests of `services::macos` |
| `platforms` | `matrix.toml` (suites and the tests of each suite) and the runners `run-linux.sh`, `run-macos.sh`, `run-windows.ps1`. | Cross-system runs on prepared machines |
| `sysroot` | Sample `etc` (`group`, `login.defs`, `os-release`, `passwd`, `shadow`) and `proc` (`meminfo`, `stat`, `uptime`) of a Linux system. | `nurt-sys`: unit tests of `host` |

## Running

```
cargo test -p nurt-sys --test docs_groups
NURT_IT_SUITES=container tests/system/platforms/run-linux.sh
```

The runners read `NURT_IT_SRC` (root of the clone), `NURT_IT_OUT`
(directory of the results, default `target/it`), `NURT_IT_SUITES` (suites of
`matrix.toml`, default `container`), `NURT_IT_PRIVILEGED` (`1` runs the tests
that change the configuration of the system, default `0`) and `NURT_IT_NURT`
(program installed as the service by the service scenarios). They write
`test-<suite>.log`, `junit-<suite>.xml` when cargo-nextest and its profile
`ci` are available, and `summary.json`; the exit code is 0 when every suite
passed.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
