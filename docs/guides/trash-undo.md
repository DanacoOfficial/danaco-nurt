---
name: trash-undo
description: Repairing a mistake with the trash: history, undo, redo, limits and space.
commands: [history, undo, redo, log.status, trash.space, trash.limits, trash.pin, trash.purge]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/trash-undo.md -->
<!-- Responsibility:   Guide: repairing a mistake with the trash: history, undo, redo, limits and space. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# trash-undo

## The trash

Every change to files, provider values or repository state is recorded with the previous state. `history` lists the operations, newest first, with their state: `available`, `partial`, `expired` or `undone`. `limit`, `since`, `before` and `path` narrow the list.

```nurt
history limit: 10
history path: "/srv/app/main.go"
```

## Undoing and redoing

`undo` reverts the newest operation of the session that can still be undone, or the operation named by `id`. `to` and `since` revert several operations, newest first, and `paths` restores only the named paths of an operation. `redo` applies an undone operation again. Undo repairs a mistake that is visible in the result; checking with `preview: true` or `assert` before the change is still the safer course.

```nurt
undo 18 paths: ["/srv/app/main.go"]
redo
```

## Conflicts

When a file changed after the operation, undoing it would discard the later change. `on_conflict` selects the behavior: `report` stops and lists the conflicts, `abort` leaves everything as it was, `force` undoes only the changes of the operation and keeps the later changes of a text file (it fails with the overlapping lines when a later change touches the same lines) and overwrites every other difference, `merge` does the same for text files but overwrites nothing and fails with `E_LOG_CONFLICT` for any difference that is no change of text, `restore` restores the whole file and removes the later changes, `include_later` also reverts the later operations and `partial` restores what is left of an entry from which part of the kept content was released or already undone; it does not skip a conflict, so choose the paths without one with `paths`. The error `E_LOG_CONFLICT` lists the conflicting paths.

```nurt
undo on_conflict: partial
```

## Partial and irreversible entries

An entry is `partial` when some of its items were released to free disk space or were already undone individually; the other items can still be undone. `history state: partial` lists such entries, and `undo on_conflict: partial` restores the remaining items and lists the released ones in `unavailable`. Effects outside the file system, such as the start of a service or a push to a remote, are recorded as irreversible and are reported separately. The error `E_LOG_PARTIAL` means that the call asked for the whole of an operation with released items; nothing was changed.

## Kinds of files and metadata

Undo and redo restore the kind of an entry and its metadata, not only its content. A file with several hard links gets its content back under the removed name and stays one file with the other names. Permission bits, the account and group of the file, the modification time, extended attributes and the ACL come back as they were. A sparse file keeps its holes. A removed named pipe, socket or device node is moved into the trash and moved back; a change of the content of such a node is not kept (`special_file`). A symbolic link is restored by its target text, also when it dangles, points outside the tree or forms a loop, and a copied or moved tree with links is restored link by link, also across volumes.

An operation with `privilege: elevated` keeps its copies in the trash of the account that asked for it, owned by that account and readable only by it, whoever owned the file. Such an operation is undone with `undo <id> privilege: elevated`.

## When undo is not possible

The trash tells before a change when it cannot keep the previous content. A change whose previous content exceeds `nurt-trash.max_op_size`, or the size budget `nurt-trash.max_size` while `nurt-trash.oversize` is `skip`, is stopped with `E_APPROVAL_REQUIRED` and a plan whose irreversible marker `too_large_for_trash` names the limit; the same holds for a stopped space service. Raise the limit with `trash.limits`, set `nurt-trash.oversize` to `keep`, or repeat the program with the call option `approve: true`, which runs it without undo. A volume of a class that holds no trash (memory, network, removable) uses the trash of another volume, and when no volume has room for the content the cascade of preservation paths keeps it in a file named in the result.

A change that must release older entries to make room for its own names them in the marker `trash_entries_expired` of its result. `history` shows `expires` for an operation that can be undone, the earliest time at which the age limit expires it, and `expired_by` (`ops`, `time`, `size`, `space`, `purge` or `irreversible`) for an expired one; `undo` of an expired operation fails with `E_TRASH_EXPIRED`, whose message and detail `reasons` give the same reason.

A read-only volume and a full volume fail a change, an undo and a redo with an error that says so (`E_PERMISSION` or `E_NO_SPACE`); nothing is lost, no temporary file stays, and the operation can be repeated when the volume is writable or has room again.

## Limits and space

Entries expire when the limits of the trash are exceeded. `log.status` shows the number of entries, the space used, the oldest entry and the active limits. `trash.limits` shows or changes the limits, `trash.pin` protects entries from expiry and `trash.space` reports the space that the trash holds on each volume. `trash.purge` releases entries and the space they hold, and cannot be undone.

```nurt
log.status
trash.limits scope: user
trash.space
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
