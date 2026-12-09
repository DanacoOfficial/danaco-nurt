---
command: erase
group: core
summary: Permanently remove files and directory trees without keeping them in the trash, after a preview and a confirmation.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/erase.md -->
<!-- Responsibility:   Reference of the `erase` command: permanently remove files and directory trees without keeping them in the trash, after a preview and a confirmation. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.9, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# erase

## Synopsis

```text
erase <path>... [name: value]...
entry |> erase [name: value]...
```

## Description

`erase` removes files, symbolic links and directory trees permanently. It
does not keep what it removes: nothing is moved into the trash and nothing
is copied, so the disk space is freed at once and a tree of hundreds of
thousands of files is removed at the speed of the file system. Use it to clear
a full disk. Use `remove` for everything that should stay recoverable;
`remove` keeps its targets in the trash, `undo` brings them back, and
`remove` is not changed by `erase`.

Because nothing can be brought back, the call has two steps and the engine
keeps no state between them.

1. **Preview.** A call without `confirm`, and every call in preview mode,
   scans the targets, runs the checks and removes nothing. A call without
   `confirm` fails with `E_CONFIRM`, which carries the numbers of files,
   directories and links, the total size, the largest entries, a sample of the
   paths, the token, `irreversible: true`, and in the `fix` the complete call
   with `confirm`; the message says that `undo` cannot bring the targets back.
   The
   `fix` names the targets one by one, also for a program that gets them from
   `find`, as long as there are at most 100 of them; the token is the same, so
   the repeated program may be the original one with `confirm` added.
2. **Erase.** A call with `confirm: "<token>"` scans the targets again and
   computes the token again. The token is the first 16 hexadecimal digits of
   the SHA-256 of the canonical list of the targets, the numbers of files,
   directories and links, the total size, the number of entries on other file
   systems and the newest modification time found. When the token matches, the
   targets are removed. When the set changed in the meantime, in number, size,
   newest modification time or targets, the call fails with `E_CONFIRM`
   again, removes nothing and gives the new token. The scan is repeated once
   more directly before the first removal.

A target that is missing is counted as `missing` with `on_missing: skip`, and
fails with `E_NOT_FOUND` with `on_missing: error`. When no target holds
anything to remove, the call needs no confirmation and reports
`nothing_matched`.

### Checks

These targets are refused with `E_INVALID_VALUE`, and never skipped silently;
the `problem` of the error names the check, and nothing is removed.

| Problem | Refused target |
|---|---|
| `root` | the root of a file system |
| `mount_point` | a mount point |
| `home` | the home directory of the account, and every directory that holds it |
| `system_path` | a system directory and everything below it, as `system_path` of the report defines them |
| `trash` | the state directory of the product, a directory that holds it, a path in a directory named `.nurt`, `.nurt.trash`, `nurt.log`, `nurt.trash` or `.nurt-rescue`, and a tree that holds such a directory; a `.nurt-rescue` directory that holds no file is not refused, nor is a tree that holds one |
| `relative_path` | a relative path; it fails with `E_PATH_RELATIVE` |

Symbolic links and junctions are not followed: a link is removed as a link and
its target stays. With `one_filesystem: true`, the default, an entry below a
target that lies on another file system is not removed; the call counts these
entries in the `other_filesystem` counter and reports them in one `ignored`
note. A directory that holds such an entry stays with the path that leads to
it, and everything else in it is removed. With `one_filesystem: false` the
trees are removed across file systems.

The removal does not read the content of files and does not compute hashes.
Each directory tree is one target. An entry that cannot be removed or, for lack
of permission, cannot be read, does not stop the others: the rest is erased,
the entry and the directories that hold it stay, and the call reports
`not_erased` in the `summary` and a `permission_denied_skipped` note with the
count and a sample of the entries and the reasons. An entry that cannot be read
is counted as `unreadable` in the preview already, and the token covers it.

### Differences from `remove`

| | `remove` | `erase` |
|---|---|---|
| Content | kept in the trash | not kept |
| `undo` | brings it back | fails with `E_LOG_NOOP` |
| Disk space | not freed until the trash is purged | freed at once |
| Confirmation | none | preview and token |
| Protected targets | reported as notable effects | refused |
| Records | `entry`, `line`, `match`, `item`, `node`, `job`, registry | `entry` |

### Trash

The trash records only the operation: the command `erase`, the targets, the
counters, the size and the session. The entry carries the irreversible marker
`previous_content_not_kept` for every target, with the complete description
that the content was deliberately not kept. The JSON report and the verbosity
`detailed` carry the same markers, once for each target; the text shows one
line with the number of files, and the summary of files removed and bytes
freed. `undo` of that entry fails with `E_LOG_NOOP` and
the `problem` `not_kept_on_request`; it does not report success.

| Notable code | Meaning |
|---|---|
| `ignored` | entries on another file system were not erased because of `one_filesystem: true`; `count` gives their number |
| `permission_denied_skipped` | entries that could not be erased; `detail` lists a sample |
| `nothing_matched` | nothing was found to erase |

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `list<path>` | required | Absolute paths to erase in the source form; directories are erased recursively and links are erased as links. |
| `confirm` | `text` | none | Confirmation token of the preview of the same targets; without it nothing is erased and the call returns E_CONFIRM with the token. |
| `one_filesystem` | `bool` | `true` | Do not cross into another file system below a target; entries there are skipped and counted. |
| `on_missing` | `enum(skip\|error)` | `skip` | Behaviour when a path does not exist. |

## Input and output

| Form | Input | Output |
|---|---|---|
| `source` | `none` | `effect` |
| `stage` | `entry` | `effect` |

The `effect` record has one `change` with action `delete` per erased unit; a
directory erased with its content has the flag `recursive`. The `summary`
counts `erased` (units), `files`, `directories`, `links`, `bytes` (freed),
`missing`, `not_erased` and `other_filesystem`.

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | Erased files and directories are not kept anywhere and `undo` cannot bring them back; the log records only the operation. |

## Examples

Step 1, the preview. Nothing is removed; the call fails with `E_CONFIRM`, which
carries the numbers, the largest entries, the token and in `fix` the call to
repeat:

```nurt example
erase "/home/user/build-cache"
```

```text
DECISION erase · E_CONFIRM · 12 400 files · 310 dirs · 2.1gib · confirm: "3f9c1a7e52b04d68"
  sample (3) /home/user/build-cache/a.o · /home/user/build-cache/b.o · /home/user/build-cache/c.o
```

The first line carries the numbers and the token; the message of the error, the
call to repeat (`erase "/home/user/build-cache" confirm: "3f9c1a7e52b04d68"`) and
the largest entries are fields of the error, which the verbosity `detailed` and
the format `json` give.

Step 2, the erasure, with the token of the preview. When the set changed, the
call fails with `E_CONFIRM` again and gives the new token; nothing is removed:

```nurt example
erase "/home/user/build-cache" confirm: "3f9c1a7e52b04d68"
```

Erase the files that `find` selects; the token is the one that the same `find`
program gave without `confirm`:

```nurt example
find "/home/user/scratch" glob: "*.tmp" |> erase confirm: "9a01c4d2e87b3f56"
```

Erase a tree across file systems, and fail when a path does not exist:

```nurt example
erase "/home/user/build-cache" one_filesystem: false on_missing: error confirm: "b7720de914ac05f1"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_CONFIRM` | no `confirm`, or the token does not match the targets as they are now; nothing was removed | repeat the call with the token of the error, after reading the numbers |
| `E_INVALID_VALUE` | the target is the root, a mount point, the home directory, a system path or a trash directory; `problem` names the check | name a narrower target |
| `E_PATH_RELATIVE` | a relative path | give the absolute path |
| `E_NOT_FOUND` | a path does not exist with `on_missing: error` | check the path or use `on_missing: skip` |
| `E_MISSING_PARAM` | the source form has no path | give `path` |
| `E_TYPE` | an input record that is not an `entry` | pass records of `list`, `find` or `info` |
| `E_IO` | the scan of a directory failed for a reason other than permission; nothing was removed | check the file system and repeat the preview |
| `E_LOG_NOOP` | `undo` of an `erase` entry; `problem` is `not_kept_on_request` | restore from a backup |

## Related

`remove`, `undo`, `find`, `list`, `info`, `trash.purge`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
