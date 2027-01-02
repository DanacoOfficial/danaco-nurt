---
command: undo
group: core
summary: Undo operations from the log while the trash keeps their previous content (24 hours by default, nurt-trash.max_age).
since: 0.1.0
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/undo.md -->
<!-- Responsibility:   Reference of the `undo` command: undo operations from the log. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# undo

## Synopsis

```text
undo [<id>] [name: value]...
```

## Description

`undo` restores the state that preceded one or more operations recorded in
the trash. It repairs a mistake; it does not replace checking the result of
an operation before relying on it.

An operation can be undone while the trash keeps it: by default for 24 hours
after the operation (`nurt-trash.max_age`, variable `NURT_TRASH_MAX_AGE`), and
at least until its session ends; the step limit, the size budget and the need
for free space can end it earlier.
`history` shows the earliest time in `expires` for every operation that is
still available. After that `undo` fails with `E_TRASH_EXPIRED`.

Exactly one form selects the operations:

| Form | Operations undone | Scope recorded |
|---|---|---|
| no selection | the latest available operation of the session that is not itself an undo; after a change of the session that changed nothing, or a program or script (`run`, `nurt bash`, `nurt node`) that has no entry in the log, the call is `E_LOG_NOOP` and its `fix` names the earlier operation by its number; a call without a session takes the latest operation made without one and never an operation of a session | `op` |
| `id` | operation `id`, all its items; a bulk operation is undone as a whole | `op` |
| `to` | every available operation newer than `to` in the session, latest first, as one transaction | `to` |
| `session` | every available operation of the current session, latest first, as one transaction | `to` |
| `since` without `file` | every available operation of the current session after an operation number or after a mark, latest first, as one transaction | `to` |
| `file` | every available operation that changed the file, newer than `since` or all of them, for that file only; the file returns to its state before the oldest of them | `file` |
| `id` with `paths` | the listed items of operation `id` only | `paths` |

Only operations made before the call are selected. An `undo` that continues in
the background never takes a change made after it was called; when such a change
touched the same file, the undo fails with `E_LOG_CONFLICT`. The default
selection of `redo` follows the same rule.

An undo of an undo is applied again with `redo`; the default selection never
picks an undo, nor an `erase`, which keeps nothing. Operations of other sessions inside a `to` range are skipped
and listed in `skipped` unless `all_sessions` is true.

`session: true` and `since` without `file` undo a whole session or a task in
one call. They select the operations of the session of the call that are newer
than the given point (all of them for `session: true`) and never an operation of
another session, which is listed in `skipped`; `all_sessions` does not apply to
them. `since` names the point by an operation number or by the name of a mark
set with `session.mark`; the operations after the mark are the task. A
time in `since` applies only with `file`. The undo is one operation of the
trash, so `redo` brings the whole session or task back; the first line of the
text gives the number of the entry and the call (`OK undo · 1 file · 3b freed ·
redo 22240`), and gives no `redo` when the undo left items that it could not
restore. A call without a
session fails with `E_INVALID_VALUE`, because without a session every
operation of the account would be selected.

With `preview: true` the forms `to`, `session` and `since` without `file`
list every effect of the undo and change nothing: the files that return to an
earlier state with the state each returns to (`changes`), the items that cannot
be restored with the operation and the reason (`irreversible`, released for
space or never kept), the differences between the current state and the
trash, which an undo with `on_conflict: report` would fail with, the
operations of other sessions that stay as they are and the operations of the
range that expired. The result record counts them in `summary` and lists them in
`after`: `sources`, `conflicts`, `unavailable`, `skipped` and `expired`. A
difference is a change of a file after the session (kind `modified`, `deleted`
or `created`) or a later operation of another session on the same file (kind
`later_entry`).

A preview and the plan of `undo id` list the hash of every file as it is on disk when the preview is made, so `hash_before` is the hash of the file now, not the hash recorded after the operation. With `on_conflict: restore` the preview lists in `warnings` the lines of later changes that the restore removes; with `force` it lists the later changes that the merge cannot separate and that would refuse the undo.

Reports name the operation `op`, while the parameter that selects it is `id`.
A call written `undo op: N` or `undo operation: N` is corrected to `undo id: N`
(rule L06) and runs; the correction is listed in the result.

Before anything is written, every item of the whole selection is compared
with the state the trash recorded after the operation: content hash, kind,
size and permission bits, absence of deleted entries, the content preserved
for overwritten and deleted files, and later operations that changed the same
items. A change of permissions is compared by its kind and permission bits
only, and a later write, append or truncation of the content of the file is
not a conflict for it: the permissions return and the content stays. A later
change of the permissions, a removal or a rename of the file still is one. A
difference changes nothing and consumes no operation number;
`on_conflict` decides what happens instead:

| `on_conflict` | Behaviour |
|---|---|
| `report` | fails with `E_LOG_CONFLICT` listing every difference; fails with `E_LOG_PARTIAL` when an operation has items released for space |
| `force` | undoes anyway; the current content of every item is kept in the new trash entry; differences are listed in `forced`; released items are skipped as with `partial`. A text file that changed after the operation gets only the changes of the operation undone: the lines the operation changed return to their previous text and every later change stays (three-way merge of the content before the operation, the content after it and the content now). When a later change touches a line the operation changed, or the file is binary or its content after the operation was not kept (files over 64 KiB and entries written before 0.1.5), the undo fails with `E_LOG_CONFLICT`, lists the lines in `overlaps` and changes nothing; every other difference (a removed or replaced entry, a later change of attributes or a later rename) is overwritten |
| `merge` | merges strictly: a text file that changed after the operation gets only the changes of the operation undone and every later change stays, as with `force`; any difference that is no change of text content fails with `E_LOG_CONFLICT` (`reason` `not_content_change` or `later_entry_beyond_content` in `overlaps`) and nothing is overwritten. The outcome lists every merged file in `merged` with the hunks undone (`undone`) and kept (`kept`) and the lines of each hunk in the content after the operation (`base_lines`) and in the merged content (`result_lines`); the summary counts `merged_files`, `undone_hunks`, `kept_hunks` and `skipped_hunks`. When `report` fails with a conflict that the merge resolves, the first program in `fix` uses `merge` |
| `restore` | as `force`, but restores the whole file to its state before the operation, so the later changes of the file are removed; the plan and the preview warn with `restores the whole file; removes later changes: N lines` |
| `include_later` | also undoes, latest first, the later operations that changed the same items, and the later operations of those, until no later change remains; fails with `E_TRASH_EXPIRED` when one of them expired; with `to` it behaves as `report`, since a range is already undone latest first |
| `partial` | undoes the remaining items of operations with items released for space and lists the released items in `unavailable`; differences are not decided by `partial`: the undo fails with `E_LOG_CONFLICT` as with `report`, the message says that `partial` applies only to released items, and the preview lists the same in `warnings`; use `force`, `restore` or `include_later` for differences |
| `abort` | fails with `E_LOG_CONFLICT` reporting only the number of differences, or with `E_LOG_PARTIAL` |

Two parameters refine a merge (`on_conflict: merge` or `force`); with any
other `on_conflict` they fail with `E_INVALID_VALUE`:

| Parameter | Behaviour |
|---|---|
| `on_overlap: refuse` | default: a later change that touches a line the operation changed fails the undo with `E_LOG_CONFLICT` (`reason` `overlap`, the lines in `lines`) and nothing changes |
| `on_overlap: keep_later` | the hunks of the operation that a later change touches stay as they are now (the later change wins) and every other hunk of the operation is undone; each hunk left is listed in `skipped` of the merged file with its lines in the content after the operation (`base_lines`) and in the merged content (`result_lines`), and the lines it would have put back (`added`) and replaced (`removed`). When every hunk of the operation is touched, nothing would be undone and the undo fails with `E_LOG_CONFLICT` (`overlap`). The error of an overlap offers `on_conflict: merge on_overlap: keep_later` first |
| `follow_rename: true` | when later logged operations moved or renamed the file (`move`, `rename`), the undo is merged into the file at its new path. The file is followed by its content: from the hash recorded after the operation, a later change of the content of the path whose content before matches moves the hash on, and a rename of the path moves the path on (up to 16 renames). A later removal, change of attributes or content that does not match ends the chain, and the undo fails as without `follow_rename`. The merged file names the paths in `followed` (`from`, `to`); the old path is not created again. A move made outside the console has no log entry and is not followed |

An operation is in the state `partial` when some of its items were released
to free disk space or were undone individually with `file` or `paths`; the
items still kept remain undoable. Items undone individually are restored only
once; an operation whose items are all undone becomes `undone`.

Inside a `to` or `file` range, an undo whose operation lies in the same range
cancels it, and neither is undone; a `redo` of such an undo is undone.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `int` | the latest operation | Operation to undo. |
| `to` | `int` | none | Undo every operation newer than this one, latest first, in one transaction. |
| `file` | `path` | none | Undo every change of this file since the given point. |
| `session` | `bool` | `false` | Undo every operation of the current session, latest first, in one transaction; operations of other sessions are never undone. |
| `since` | `int \| instant \| text` | none | Operation, mark or time after which operations are undone: with file the changes of that file, otherwise the operations of the current session; a time applies only with file. |
| `paths` | `list<path>` | none | Undo only the changes of these paths within the operation. |
| `all_sessions` | `bool` | `false` | Include operations of other sessions; only with to. |
| `on_conflict` | `enum(report\|force\|merge\|restore\|include_later\|partial\|abort)` | `report` | Behaviour when later changes touch the same files: report fails with E_LOG_CONFLICT, or E_LOG_PARTIAL for items released for space, and lists every difference; abort fails the same way and reports only the number of differences; force undoes anyway, keeping later text changes unless they touch the lines of the operation, and overwrites every other difference; merge undoes only the changes of the operation inside text that changed later and keeps the later changes, and fails with E_LOG_CONFLICT for any difference that is no change of text, so nothing is overwritten; restore returns the whole file to its state before the operation and removes later changes; include_later also undoes the later operations of the same items, latest first; partial restores the remaining items of an operation with released items and does not decide differences. |
| `on_overlap` | `enum(refuse\|keep_later)` | `refuse` | With on_conflict merge or force: refuse fails with E_LOG_CONFLICT when a later change touches the lines of the operation; keep_later leaves those lines as they are now, undoes the other changes of the operation and lists the lines left as skipped. |
| `follow_rename` | `bool` | `false` | With on_conflict merge or force: when later logged operations moved or renamed the file, merge the undo into the file at its new path instead of failing; the old path is not created again. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

A preview of `undo id` and `undo id paths:` lists the items the undo would
restore; the other forms are previewed without items.

## Effect

| Property | Value |
|---|---|
| Category | `log` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | An undo can be reversed with redo. |

## Examples

Undo the latest operation of the session:

```nurt example
undo
```

Undo operation 18 together with the later operations that changed the same
files:

```nurt example
undo 18 on_conflict: include_later
```

Undo operation 14 in a file that was edited afterwards, keeping the later
edits of other lines:

```nurt example
undo 14 on_conflict: merge
```

Undo the other changes of operation 14 when a later edit touched one of its
lines, keeping that edit:

```nurt example
undo 14 on_conflict: merge on_overlap: keep_later
```

Undo operation 9 in a file that a later `move` renamed:

```nurt example
undo 9 on_conflict: merge follow_rename: true
```

Return a file to its state before operation 12:

```nurt example
undo file: "/home/user/app/config.toml" since: 12
```

Undo two items of a bulk removal:

```nurt example
undo 21 paths: ["/home/user/app/a.go", "/home/user/app/b.go"]
```

Undo everything done after operation 30 in this session:

```nurt example
undo to: 30
```

Undo every operation of the current session:

```nurt example
undo session: true
```

Undo the task that started at the mark `refactor-config`:

```nurt example
undo since: "refactor-config"
```

List the effects of undoing the session without changing anything:

```nurt example
undo session: true preview: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_LOG_NOOP` | the operation does not exist, is already undone or still in progress, a path is not an item of the operation, or nothing is left to undo | list operations with `history` |
| `E_INVALID_VALUE` | the arguments mix forms: more than one of `id`, `to`, `file` and `session`, `since` as a time without `file`, `paths` without `id`, an empty `paths`, or `all_sessions` without `to`; `on_overlap: keep_later` or `follow_rename` without `on_conflict: merge` or `force`; or the call of a session form has no session | use one form of the synopsis and set the request option `session` |
| `E_NOT_FOUND` | `since` names a mark that the session does not have | list the marks with `session.mark` |
| `E_TRASH_EXPIRED` | an operation of the selection expired; nothing changed; `expired` lists them | select later operations |
| `E_LOG_CONFLICT` | items changed after the operation; nothing changed; `conflicts` lists every difference with the `expected` hash and the `actual` hash of the file as it is now (`actual` is empty only when nothing exists at the path or it is not a file). With `on_conflict: force` or `merge`, `overlaps` lists the files with later changes that touch the changes of the operation (the lines of the current file in `lines`) or that cannot be merged (`reason`: `overlap`, `not_text`, `content_not_kept`, `several_operations` when the file changed between two operations of the selection that changed it, `encoding_mismatch` when the content before, after and now has different encodings or byte order marks, `eol_conflict` when the operation changed only the line endings); with `merge` also the differences that are no change of text (`not_content_change` with the kind in `difference`, `later_entry_beyond_content` with the operation in `later`) | use one of the programs in `fix`, or `on_conflict: merge`, `force`, `restore` or `include_later` |
| `E_LOG_PARTIAL` | items of the operation were released for space; nothing changed | `on_conflict: partial` |
| `E_TRASH_CORRUPT` | an operation failed its integrity check; its data is kept for salvage | `nurt trash salvage` |
| `E_UNSUPPORTED` | an item cannot be restored from the trash (its previous state was not kept, or it is a rename of a provider key); nothing changed | restore the item from the data listed by `history N details: true`, or undo the other items with `paths` |
| `E_STALE` | an item changed while the undo ran; the undo was rolled back | repeat the undo |
| `E_ROLLBACK_FAILED` | an undo that failed could not restore every item; `failed` lists them | restore the listed paths |

## Related

`redo`, `history`, `session.mark`, `session.changes`, `trash.pin`, `log.status`, `help skill: "trash-undo"`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
