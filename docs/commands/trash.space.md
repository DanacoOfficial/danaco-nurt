---
command: trash.space
group: trash
summary: Report free space, space reclaimable from the trash and the reserve of each volume.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/trash.space.md -->
<!-- Responsibility:   Documents trash.space. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# trash.space

## Synopsis

```text
trash.space [name: value]...
```

## Description

Reports one `volume` record per trash volume: free space as other programs
see it, the space the trash holds and could release, and the thresholds that
protect user space. Without `volume` the command reports every volume known to
the space service; with `volume` it reports the volume that contains the path.
A file system mounted in several places, as a bind mount is, is one volume: it
has one row, with its first mount point, so the rows can be added up.

The sizes are those of `log.status` for every account of the volume
(`scope: all_accounts`): `trash_bytes` is the logical bytes of the entries,
`bytes` plus `bytes_expiring` of `log.status`; `bytes_expiring` is the part of
them that belongs to the entries that are being released; `reclaimable` is
`bytes_reclaimable` of `log.status`, the bytes that reclaim for space may
release now. `log.status` counts the account of the call by default, so its
numbers are smaller when other accounts write to the volume.

Free space `F` is the space available to the account after the trash took
its share and after the account quota, when quotas apply (`statvfs` on Linux,
`volumeAvailableCapacityKey` on macOS, `GetDiskFreeSpaceExW` on Windows).
Purgeable space reported by macOS is not counted.

The thresholds are derived from the capacity `T` of the volume, or from the
account quota when that is smaller:

| Threshold | Key | Default |
|---|---|---|
| Reserve `R` | `space.reserve` | 15 % of `T`, clamped to `space.reserve_min` (5 GiB) and `space.reserve_max` (50 GiB); with an account quota no more than 15 % of the quota |
| Soft threshold `S` | `space.soft` | `R` plus the larger of 5 % of `T` and 2 GiB, no more than `R + 20 GiB`; always above `R` |
| Margin `m` | `space.margin` | the smaller of 1 % of `T` and 1 GiB |
| Hysteresis `h` | none | 1 % of `T` |

A 1 TB disk has `R` = 50 GiB and `S` = 70 GiB; a 32 GB disk has `R` = 5 GiB and
`S` = 7 GiB.

The thresholds define the state of the volume:

| State | Condition | Trash behaviour |
|---|---|---|
| normal | `F ≥ S` | previous content is kept; entries expire by their limits only |
| soft | `R ≤ F < S` | previous content is kept only when `F − extra ≥ R + m` after the write; the service releases old entries in the background until `F ≥ S + h` |
| hard | `F < R` | no previous content is kept (`no_space_for_copy`); the service releases entries at once until `F ≥ R + m`, large entries in part, largest files first |
| emergency | `F < R / 2` | as hard, with release on every processor core; commands do not wait for the service |

Before a change the trash keeps previous content of a target only when the
volume is eligible, the space service is running, the operation fits
`nurt-trash.max_op_size` and `nurt-trash.max_size`, and `F − extra ≥ R + m` and
`bytes_held + extra ≤ nurt-trash.max_size` both hold after the write, where
`extra` is the space the trash additionally occupies. Otherwise expired
entries and then old entries are released within `space.sync_budget_ms`
(1500 ms); when that is not enough, the target is changed without preservation
and the result marks it irreversible. Entries released for space are chosen by
bytes released per second of removal; pinned entries are released for space
like any other entry.

Guarantees:

- The trash never causes a user operation to fail for lack of space.
- While the space service is not running, the trash keeps no new data.
- The trash itself never lowers free space below the reserve; other
  programs can.
- A write that needs no more than `F` at its start, while `F ≥ R`, succeeds;
  in particular every write of at most `R` bytes.

Not guaranteed:

- A write that needs more than `F` but no more than `F` plus the reclaimable
  bytes succeeds only when the service releases entries before the write runs
  out of space; installers that check free space in advance see `F` only.
- After a write lowers `F` below `R`, free space returns above `R` after the
  release completes; for entries with millions of files this takes minutes.
- An external write that is larger than `F` and faster than release can run
  out of space; the reserve protects writes up to `R`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `volume` | `path` | none | Only the volume that contains this path. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `volume` |

Sizes are logical: data shared with names outside the trash through hard
links counts as zero, and on file systems that release blocks lazily `free`
grows up to a few seconds after the release.

## Effect

| Property | Value |
|---|---|
| Category | `log` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Report free space and the trash share of every trash volume:

```nurt example
trash.space
```

Report the volume of the home directory:

```nurt example
trash.space volume: "/home/user"
```

Report the volume that contains a project directory; the path selects its
volume and need not be the mount point:

```nurt example
trash.space volume: "/home/user/projects/app"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_NOT_FOUND` | no volume contains the path | give an existing path or omit `volume` |
| `E_SERVICE_NOT_RUNNING` | the space service is not running, so no volume can be measured | start the space service, then repeat the command |
| `E_IO` | free space or the trash index cannot be read | check the volume and repeat the command |

## Related

`log.status` reports entries, limits and their sources; `trash.purge`
releases entries at once; `trash.limits` changes the step, age and size
limits.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
