---
command: erase
group: core
summary: Permanently remove files and directory trees without keeping them in the trash, in one call.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/erase.md -->
<!-- Responsibility:   Reference of the `erase` command: permanently remove files and directory trees without keeping them in the trash, in one call. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.13, 2026-12-08 -->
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

`erase` is a critical command. A call without `preview` needs the approval of
the call, `approve: true` (command line `--approve`): without it the call
removes nothing, stops with `E_APPROVAL_REQUIRED` and the status `planned`, and
shows the plan of the removal as a preview does; the `fix` holds the same
program. With the approval the call removes the targets at once; the engine
keeps nothing between calls. The targets are scanned and checked first, and a
target that fails a check stops the whole call before anything is removed. The
result gives what was removed permanently: the numbers of files, directories
and links, the total size and the absolute paths of the targets (also when the
call has a `base`), and marks the operation irreversible: `undo` cannot bring
the targets back. A call in preview mode (`preview: true`) needs no approval:
it scans and checks the targets and shows the same numbers without removing
anything.

The optional `confirm` binds the call to a known set of targets. Its token is
the first 16 hexadecimal digits of the SHA-256 of the canonical list of the
targets, the numbers of files, directories and links, the total size, the
number of entries on other file systems and the newest modification time
found. A call with a token that does not match the targets as they are now
fails with `E_CONFIRM`, removes nothing and gives the current token, the
numbers, the largest entries and in the `fix` the call to repeat. The scan is
repeated directly before the first removal, and a set that changed since the
plan refuses the same way.

A target that is missing is counted as `missing` with `on_missing: skip`, and
fails with `E_NOT_FOUND` with `on_missing: error`. When no target holds
anything to remove, the call reports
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
| Approval | none | `approve: true` for a call without `preview`; an optional token `confirm` |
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
| `confirm` | `text` | none | Optional token of the same targets; a token that does not match them erases nothing and the call returns E_CONFIRM with the current token. |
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

Erase a tree in one approved call (`approve: true` is an option of the call,
not a parameter of the program); the result gives the numbers, the size and the
absolute paths that were removed permanently. Without the approval the call
shows the plan and fails with `E_APPROVAL_REQUIRED`:

```nurt example
erase "/home/user/build-cache"
```

Show what the call would remove, without removing anything:

```nurt example
erase "/home/user/build-cache" preview: true
```

Erase the files that `find` selects:

```nurt example
find "/home/user/scratch" glob: "*.tmp" |> erase
```

Erase a tree across file systems, and fail when a path does not exist:

```nurt example
erase "/home/user/build-cache" one_filesystem: false on_missing: error
```

Erase only while the set is the one that a token was given for:

```nurt example
erase "/home/user/build-cache" confirm: "3f9c1a7e52b04d68"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_APPROVAL_REQUIRED` | a call without `preview` and without the approval of the call; nothing was removed and the status is `planned` | repeat the same program with the call option `approve: true` |
| `E_CONFIRM` | the token of `confirm` does not match the targets as they are now; nothing was removed | repeat the call with the token of the error, after reading the numbers, or without `confirm` |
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
