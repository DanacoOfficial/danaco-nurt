<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           tests/log/README.md -->
<!-- Responsibility:   Documents Journal test suites. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.9, 2026-11-27 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# Journal test suites

Integration test targets of the crate `nurt-crashfs`. Each directory is one
target declared in `crates/nurt-crashfs/Cargo.toml`.

| Target | Directory | Scope |
|---|---|---|
| `crash` | `tests/log/crash` | Crash points, fault injection and recovery of the journal. |
| `coverage` | `tests/log/coverage` | Coverage table `tables/journal-coverage.toml` against the command catalog; undo and redo round trip of every row. |
| `retention` | `tests/log/retention` | Step, age and size limits, space reserve, precedence of configuration levels, absence of expiry times in results. |
| `property` | `tests/log/property` | Random sequences of operations, undos, limit changes, clock steps and restarts against a reference model. |
| `perf` | `tests/log/perf` | Latency of journaled writes and counts of file system operations. |
| `volumes` | `tests/log/volumes` | Prepared file-backed volumes and overlay mounts. |

The directory `tests/log/coverage/harness` holds the fixture shared by the
targets `coverage`, `retention`, `property`, `perf` and `volumes`: the
journal store assembled over in-memory volumes (`MemFs`), over volumes with
simulated power loss (`CrashFs`) when a test sets a crash seed, or over
mounted directories; tree snapshots with full metadata, a virtual clock and
builders of journal requests.

## Running

```
cargo test -p nurt-crashfs --all-features --test coverage
cargo test -p nurt-crashfs --all-features --test volumes -- --ignored
```

Tests that need a component outside the crate graph of the build, a prepared
volume or a run at full scale are marked `#[ignore]`; the reason names the
missing component or condition.

## Environment

| Variable | Volume |
|---|---|
| `NURT_TEST_EXT4_DIR` | ext4 of 1 GiB from a file |
| `NURT_TEST_EXT4_SMALL_DIR` | ext4 of 64 MiB from a file |
| `NURT_TEST_XFS_DIR` | XFS from a file |
| `NURT_TEST_BTRFS_DIR` | btrfs from a file |
| `NURT_TEST_OVERLAY_DIR` | overlay mount whose directory `lower` comes from the lower layer |
| `NURT_TEST_OVERLAY_SMALL_DIR` | overlay mount with a 64 MiB upper layer and a directory `lower` of 48 MiB from the lower layer |
| `NURT_TEST_TMPFS_DIR` | tmpfs |

The script `tools/ci/prepare-test-volumes.sh` creates and mounts all of them
(and `NURT_TEST_REFLINK_DIR`, `NURT_TEST_QUOTA_DIR` of the tests of `nurt-fs`)
as sparse image files in a work directory and writes `volumes.env`:

```
tools/ci/prepare-test-volumes.sh up "$HOME/volumes"
. "$HOME/volumes/volumes.env"
tools/ci/prepare-test-volumes.sh down "$HOME/volumes"
```

A volume test run without its variable fails and names the variable. The
journal tests never use tmpfs as a journaled volume: the journal is inactive
there.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
