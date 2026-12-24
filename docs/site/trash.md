---
title: Trash and undo
order: 7
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/site/trash.md -->
<!-- Responsibility:   Documents Trash and undo. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
# Trash and undo

The trash records every operation that changes files, together with the previous content that undo needs. The contract is in the [specification](../../spec/trash.md).

## Commands

| Command | Function |
|---|---|
| `history` | lists operations; filters by state, path and range |
| `undo` | reverses one operation, the operations since a point, the operations of a session or a task, or the changes of given files |
| `session.changes` | lists the files a session changed, with lines added and removed and one difference per file |
| `session.mark` | names a point of the trash, so that the operations after it form a task |
| `redo` | applies an undone operation again |
| `log.status` | shows whether the trash is on and what it holds |
| `trash.space` | shows free space and the space held by the trash |
| `trash.limits` | sets retention for the session or the user |
| `trash.pin` | keeps an entry beyond the retention limits |
| `trash.purge` | removes entries |

```nurt example
history limit: 5
```

## Entry states

| State | Meaning |
|---|---|
| `available` | the entry can be undone |
| `partial` | part of the preserved content was released to free disk space |
| `expired` | the entry left the retention window |
| `undone` | the entry was undone |

## Undo conflicts

When a file changed after the operation, `undo` reports `E_LOG_CONFLICT` with the file and the hashes. The parameter `on_conflict` chooses `merge`, `force`, `restore`, `include_later`, `partial` or `abort`; the default `report` changes nothing. `merge` undoes only the changes of the operation inside a text file that changed afterwards, keeps the later changes and overwrites nothing; `force` merges the same way and overwrites every other difference.

```nurt example
undo 18 on_conflict: merge
```

```nurt example
undo 18 on_conflict: include_later
```

## Retention

The defaults keep the last 30 operations and the operations of the last 24 hours, in at most 10% of the volume (between 2 GiB and 50 GiB). The keys `nurt-log.max_ops`, `nurt-trash.max_age` and `nurt-trash.max_size` change the limits; see [Configuration](configuration.md). An operation whose previous content was not preserved is reported as `irreversible` with the reason.

The step and age limits do not apply to the newest 500 operations (`nurt-log.session_max_ops`) of a session that has not ended. A session has ended when it made no operation for `nurt-log.session_idle` (4 hours by default); until then these operations stay undoable, whatever their number and age. The operations made without a session, as on the command line, count together as one session of the account. The size budget and the need for free space apply to every operation: when the volume needs space, the trash releases content as before, never refuses an operation and reports it as `irreversible`.

The expiry pass that runs when a program starts reads every entry of the trash, including the entries of other accounts that share the volume, so it is not repeated for 60 seconds after a pass. It is repeated earlier when the machine was restarted, when the account made an operation or when the retention settings changed. `trash.limits`, `trash.pin`, `trash.purge` and the space service do not wait for the interval. An operation can therefore outlive its age limit by up to 60 seconds, and entries that other accounts add can exceed the size budget for that time.

## A session and a task

`session.changes` lists what the current session changed in one call, `session.mark` names the start of a task, and `undo session: true` or `undo since: "name"` reverses the whole session or the task as one operation that `redo` can bring back. `undo` with `preview: true` lists first which files return to which state, which operations cannot be restored and why, and which files changed after the session.

```nurt example
session.mark "refactor-config"
```

```nurt example
session.changes since: "refactor-config" diff: true
```

```nurt example
undo since: "refactor-config" preview: true
```

## When the trash cannot keep the previous content

A failure of the trash never refuses or interrupts an operation. Before the operation changes a target, Nurt keeps the previous content at the first of these places that accepts it:

1. the trash of the volume of the target (clone, copy, move, or the manifest of the entry);
2. another place on the same volume (`.nurt-rescue` next to the trash directory of the volume, never next to the target, which lies in a place of the user), skipped when the volume is out of space;
3. the state directory of the account;
4. another volume with a trash;
5. the result of the operation, for files up to 64 KiB (the notable effect `previous_content_relocated` carries the content as hex);
6. a file next to the result, when the host sets a result directory;
7. the memory of the process (`memory:<id>` in the notable effect).

Content kept in a file in places 2 to 4 is named by the trash entry, so `undo` brings it back like any other content, and the target is not irreversible. The file is removed when the entry expires or is purged, and when the operation is rolled back; the `.nurt-rescue` directory is removed with the last file in it. A `.nurt-rescue` directory that holds no file, such as the ones that older versions left next to the files of a watched tree, is not a trash of content: `remove` and `erase` accept it as a target, and `erase` accepts a tree that holds one.

Only when no place accepts the content does the operation run without any copy. The target keeps the marker `irreversible` and the report carries a complete alert in the `detail` of the marker: that the operation cannot be undone, why, and every place that was tried with its cause, for example `no space left`. Content that was kept in the result, in a file next to the result or in memory is outside any trash entry: the alert says where it is, and `undo` does not bring it back.

A volume that holds no trash of its own (a memory volume such as `/tmp` on `tmpfs` or `/dev/shm`, a network or removable volume, a volume without durable metadata or without a writable directory for the trash) keeps the previous content of its targets in the trash of the volume of the state directory of the account. The content is copied across the volumes, a created file is undone by removing it, and `history`, `undo` and `redo` work there as on any other volume.

A marker that comes from a decision (a trash disabled by the configuration, a stopped space service, an operation larger than the limit of an entry, a special file) is not a failure of the trash. No other place is tried, and the alert says so.

The lack of room for the trash never refuses an operation, whatever step of the change meets it: the copy of the previous content, the move of the previous file or of a replaced destination into the trash entry, and the commit of the entry. The content is kept at the first place of the list above that accepts it, otherwise the target is marked `irreversible` with the alert, and the operation runs.

A change that replaces the content of an existing file writes the new content to a temporary file next to it and switches it in, which needs room for the whole new content on the volume of the target. When that volume has no room and the new content makes the file no larger (a truncation, a shorter text, an overwrite of at most the same size, a copy of a file that is not larger), Nurt writes the content into the file itself as the last step, after the previous content was kept at the first place of the list that accepts it, so that the change needs no room at all. A change that makes the file larger than the room of its own volume allows fails with `E_NO_SPACE` before anything was changed: the target itself has no room, which is not a lack of room for the trash. A write that streams its content through a staging file (a large input of `write`, `compress`, `extract`) still needs the room next to the target.

## Unreachable volumes

A volume recorded for the trash can be unreachable: an unmounted share or a stalled NFS or SMB server. It does not block the start. Nurt asks each recorded volume for at most `space.volume_probe_ms` milliseconds in total (default `1500`). A volume that does not answer in that time, or fails, is skipped for the session, and Nurt reports it once in a short note, not as an error. The other volumes work as usual, and a change on a skipped volume runs without preservation. An operation whose target lies on a skipped volume fails with `E_TIMEOUT` or `E_IO` and tells you to mount the volume or check the share. The volume stays recorded: Nurt asks it again at the next start and after one minute. Recovery of the trash does not wait for a skipped volume either. The note is printed once on the error stream, also with `--verbosity quiet`, and `nurt doctor` lists the skipped volumes. A program that changes a path it names on a skipped volume fails before it runs; a path that is only computed while the program runs is not checked beforehand.

## Crash safety

An operation on many targets is one trash entry. After a power loss the recovery step rolls back an entry that was not committed.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
