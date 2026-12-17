---
command: trash.purge
group: trash
summary: Release trash entries and the space they hold.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/trash.purge.md -->
<!-- Responsibility:   Documents trash.purge. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.12, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# trash.purge

## Synopsis

```text
trash.purge [name: value]...
```

## Description

`trash.purge` releases trash entries at once, together with the space
their data holds. Without `up_to` and `id` every entry in the scope of the call
on the selected volumes is released; `up_to` releases the entries up to and
including that operation number; `id` releases exactly the listed entries and
keeps older ones.

The scope (`scope`) says whose entries the call reaches. The default,
`session`, is the entries that the session of the call made (every entry of the
account when the call has no session); `account` is the entries of the account
of the call, of every session; `all_accounts` is the entries of every account
that shares the trash of the volume, and it needs the privilege `elevated`.
The selection is decided by the scope first and by `up_to` or `id` after it, so
a number that another account or session holds never matches. The preview and
the release use the same selection: the preview shows what the release takes,
and no more. The release takes the entries that its plan selected, so an entry
committed between the plan and the release is not released. A call with `scope: all_accounts` and without the privilege fails
with `E_PRIVILEGE`, in the preview as well, and shows nothing about the entries
of others.

Pinned entries are released as well: a pin protects an entry from expiry by
steps, age and size, not from an explicit release. An operation that spans
several volumes is released on all of them, so that no entry is left
partially undoable.

The trash of a volume is shared by the accounts and sessions that write to
it. The default scope keeps a purge to the session of the call; a script that
released the whole volume gives `scope: account`, or `scope: all_accounts` with
`privilege: elevated`. A preview shows whose entries a call would take (see
below).

A released entry becomes `expired` with the reason `purge`; a tombstone with
its metrics remains for `history`. Committed, partial and undone entries are
released; entries that are already expired, being reclaimed or corrupt are not
changed. The release is recorded in the audit log of the account; it creates
no trash entry and consumes no step.

The call also removes the lock files (`lock/<N>.lock`) of the selected volumes
that belong to no entry and that no process holds. A lock file younger than ten
minutes is kept. Such files hold no data; they are not entries, are not counted
in the result and carry no marker. The expiry pass that runs at the start of a
program removes them as well, at most 512 per volume in one pass.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `volume` | `path \| enum(all)` | `all` | Volume whose trash is purged, or all volumes. |
| `up_to` | `int` | none | Release all entries up to and including this operation number. |
| `id` | `list<int>` | none | Release only these entries, keeping older ones. |
| `scope` | `enum(session\|account\|all_accounts)` | `session` | Whose entries the purge reaches: this session, this account, or every account of the volume (needs privilege: elevated). The preview and the release use the same scope. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

The `effect` record of kind `trash.purge` lists the numbers of the released
entries in `after.released` and their logical size in `after.bytes`;
`summary.released` counts them, and `irreversible` carries `purged` when at
least one entry was released.

A preview (`preview: true`) releases nothing and returns the plan in the
`after` of the record with status `planned`, with the same counters that the
result carries after the release:

| Field of `after` | Content |
|---|---|
| `entries` | Number of entries that the call would release. |
| `first_op`, `last_op` | Range of the operation numbers. |
| `oldest`, `newest` | Dates of the oldest and the newest entry. |
| `bytes` | Logical size that the release frees. |
| `pinned` | How many of the entries are pinned. |
| `by_owner` | `entries` and `bytes` of `own_session` (the session of the call), `other_sessions` (the same account, another or no recorded session) and `other_accounts` (other accounts that share the trash of the volume). |
| `by_session`, `by_account` | `entries` and `bytes` per session and per account. |
| `oldest_entries`, `largest_entries` | Up to five entries each, with `op`, `time`, `files`, `bytes`, `owner`, `session` and `pinned`. |
| `cannot_be_undone` | The operation numbers (at most 200) that can no longer be undone after the release. |

`targets` of the record is the number of entries. The marker `purged` of
`irreversible` carries the same count and a `detail` that names the range of
operations and the division by owner, and states that the entries are removed
for good and that the operations can no longer be undone. A selection that
holds no entry gives `targets: 0` and no marker.

## Effect

| Property | Value |
|---|---|
| Category | `log` |
| Effect | `local` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |

Released entries can no longer be undone; the result carries the
irreversible marker `purged`.

## Examples

Release every entry of every volume:

```nurt example
trash.purge
```

Release the entries up to operation 120 on the volume of a project:

```nurt example
trash.purge volume: "/home/user/project" up_to: 120
```

Release two large entries and keep the rest:

```nurt example
trash.purge id: [131, 134]
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_NOT_FOUND` | no trash volume contains `volume` | omit `volume` or name a path on a volume with a trash |
| `E_INVALID_VALUE` | both `up_to` and `id` are given, `id` lists no entry, or `scope` is none of the three words | give one of them, or one of the three words |
| `E_PRIVILEGE` | `scope: all_accounts` without the privilege `elevated` | give `privilege: elevated`, or use `scope: account` |
| `E_IO` | a trash directory cannot be changed | check the permissions of the trash directory |

## Related

`log.status`, `trash.limits`, `trash.pin`, `history`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
