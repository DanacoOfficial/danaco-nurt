---
command: log.status
group: log
summary: Report the number of entries, space used, oldest entry and active limits with their sources; the limits steps and age spare the newest 500 entries of a session until it ended (session_idle), so entries_in_active_sessions can exceed steps.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/log.status.md -->
<!-- Responsibility:   Documents log.status. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# log.status

## Synopsis

```text
log.status [name: value]...
```

## Description

`log.status` reports the state of the operation log and of the trash that it
indexes: one `log_state` record per volume, or for the volume that contains
`volume`.
It is the only command that reports retention state; the results of other
commands state whether an operation can be undone, never for how long.

The trash of a volume is shared by the accounts that write to it, so the
counts (`entries`, `bytes`, `oldest`, `oldest_id`) cover the entries of the
account of the call by default (`scope: account`). `scope: session` counts the
entries that the session of the call made. `scope: all_accounts` counts the
entries of every account of the volume and needs the privilege `elevated`;
without it the call fails with `E_PRIVILEGE`. The limits are those of the volume
whichever scope is given.

The effective limits are resolved from seven configuration levels, in
increasing precedence: built-in defaults, the system file, the user file, the
project file `.nurt.toml` (only for a trusted project), the file named by
`NURT_CONFIG`, the `NURT_TRASH_*` and `NURT_LOG_MAX_OPS` environment variables and run-time
settings of `trash.limits`. Every limit is reported with the level that set
it. A protection floor (`nurt-log.floor.max_ops`, `nurt-trash.floor.max_age`)
raises lower values from any level; a raised limit has the source `floor`.

| Field | Meaning |
|---|---|
| `active` | the trash keeps data on the volume |
| `entries` | entries that can be undone, partial entries included |
| `bytes` | logical bytes held by the trash; the entries that are being released are not counted |
| `bytes_physical` | estimated bytes on disk, a block that files share counted once |
| `bytes_expiring` | logical bytes of the entries that are being released |
| `bytes_reclaimable` | the part of `bytes` that reclaim for space may release now: the entries that can be undone, partial entries and undone entries |
| `entries_in_active_sessions` | entries that the limits `steps` and `age` do not expire yet, because the session that made them has not ended |
| `session_idle` | time without an operation after which a session has ended (`nurt-log.session_idle`) |
| `limits` | the limits `steps`, `age` and `size`, each with `name`, `value`, `source`, `scope` and `floor` |
| `volume` | mount point of the volume |
| `oldest` | commit time of the oldest entry that can be undone |
| `oldest_id` | number of that entry |
| `reason` | why the trash is off on the volume, for example `service_down` or `network_volume`; absent when it is on |
| `problem` | error of the start of the trash, when it did not start; the start is repeated every 5 seconds; absent when it started |

The sizes have one definition in `log.status`, `trash.limits` (which reports
the same records without values) and `trash.space`. With `scope: all_accounts`
`trash.space` reports the same measures for the whole volume: `trash_bytes` is
`bytes` plus `bytes_expiring`, `reclaimable` is `bytes_reclaimable`, and
`bytes_expiring` is the field of the same name. `trash.purge` with
`preview: true` reports the bytes of the entries that it would release.

The limits `steps` and `age` apply to the newest 500 entries of a session
(`nurt-log.session_max_ops`) only after the session has ended, that is when it
made no operation for `session_idle` (4 hours by default). Until then these
entries stay undoable whatever their number and age, unless the size budget or
the need for free space releases them, so a volume can hold more entries than
the limits allow; the older entries of the session expire by the limits.
`entries_in_active_sessions` counts the exempt ones. The expiry by the limits runs when a
program starts, in the service of the space, and after a commit once the review
interval has passed since the last review; it does not run in between.

`source` names the level that set the value: `default`, `system`, `user`,
`project`, `config_file`, `environment`, `session` (set by `trash.limits`
for the session, then `scope` is `session`) or `floor`. `floor` gives the
protection floor of `steps` and `age`; it is absent when only the project
minimum applies. `unlimited` is the value of a limit that is off.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `volume` | `path` | none | Only the log of the volume that contains this path. |
| `scope` | `enum(session\|account\|all_accounts)` | `account` | Whose entries the counts include: this session, this account, or every account of the volume (needs privilege: elevated). The limits are those of the volume whichever scope is given. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `log_state` |

## Effect

| Property | Value |
|---|---|
| Category | `log` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Report the trash of every volume:

```nurt example
log.status
```

Report the trash of the volume that holds a project:

```nurt example
log.status volume: "/home/user/project"
```

Count the entries of every account that shares the volume:

```nurt example
log.status scope: all_accounts
```

List the volumes where the trash is off:

```nurt example
log.status |> filter active == false
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_NOT_FOUND` | no trash volume contains `volume` | omit `volume` or name a path on a volume with a trash |
| `E_INVALID_VALUE` | `scope` is none of the three words | give `session`, `account` or `all_accounts` |
| `E_PRIVILEGE` | `scope: all_accounts` without the privilege `elevated` | give `privilege: elevated`, or use `scope: account` |
| `E_CONFIG` | a configuration file has an invalid trash setting | correct the key named in the error |
| `E_IO` | a trash directory cannot be read | check the permissions of the trash directory |

## Related

`trash.limits`, `trash.space`, `trash.purge`, `history`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
