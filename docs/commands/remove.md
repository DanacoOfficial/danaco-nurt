---
command: remove
group: core
summary: Remove files, directories, registry keys and values, lines, matches, document items, syntax nodes or finished jobs.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/remove.md -->
<!-- Responsibility:   Reference of the `remove` command: remove files, directories, registry keys and values, lines, matches, document items, syntax nodes or finished jobs. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# remove

## Synopsis

```text
remove <path>... [name: value]...
entry|registry_value|line|match|item|node|job |> remove [name: value]...
```

## Description

`remove` removes files, symbolic links, junctions and directories given by
path or by `entry` records. A directory is removed with its whole content as
one target, without a separate confirmation. A link is removed as a link;
its target stays. A path inside another removed path is removed once, with
the enclosing directory. A file with the read-only attribute of Windows is
removed as on the other systems.

`recursive: false` removes only an empty directory: a directory that holds
entries fails with `E_ASSERT` (`directory_not_empty`) before anything
changes, as `rm` without `-r`, `rmdir` and `Remove-Item` without `-Recurse`
refuse it. Files and links are removed as with `recursive: true`. The
translation of these habits of other shells writes `recursive: false`, so a
command that would not remove a directory tree in its shell does not remove
one here.

Unlike the trash of the system, `remove` moves nothing to a trash directory
that the user browses: it keeps the removed content in the trash under the
operation number `op` of the result, and `undo <op>` restores it.

In a path written in the program, `..` that follows a symbolic link is refused
with `E_INVALID_VALUE`, which names both entries that it may mean: the system would
continue from the target of the link, the language from the directory that
holds it, and `remove` must not remove another entry than the one written. The
same rule holds for a path in every other command, also in one that only
reads.

`on_missing` decides what happens to a path that does not exist: `skip`
counts it as `missing` and continues, `error` fails with `E_NOT_FOUND`
before anything changes. An `entry` record with `exists: false`, as `info`
produces it, is a missing path.

`line` records, as `lines` and `read` produce them, remove whole lines with
their line endings; `match` records, as `search` produces them, remove the
matched text at its line and column. All lines and matches of one file are
removed by one write that keeps the encoding, the byte order mark and the
line endings of the file. A file cannot be removed and edited in the same
call. `item`, `node` and `job` records are removed by the stages of the
document, syntax and job commands.

`check_references: true` searches the files below the base directory, or
below the root of the project of the first removed path (the nearest
directory above it with `.git`, `pyproject.toml`, `setup.py`, `Cargo.toml`,
`package.json`, `go.mod` or `pom.xml`, else its own directory), for
references to the removed entries and reports them as `references_left` with
up to 20 locations:

- a whole-word occurrence of the full name of a removed entry
  (`notes.txt`), as `path:line`;
- a whole-word occurrence of the name without its extension, only for a
  module that is imported without it (`.py`, `.pyi`, `.pyw`, `.rs`, `.js`,
  `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, `.cts`, `.rb`, `.lua`,
  `.java`, `.kt`, `.kts`, `.scala`, `.groovy`, `.ex`, `.exs`, `.erl`, `.hs`,
  `.ml`, `.scss`, `.sass`, `.less`): `import calc` for `calc.py`,
  `mod helpers;` for `helpers.rs`; the word `notes` is no reference to
  `notes.txt`;
- a symbolic link or a junction whose target is a removed entry or lies
  below a removed directory, as `link -> target`.

Hidden entries, version control, dependency, build and cache directories,
binary files and files larger than 1 MiB are not searched; at most 5000
files and links are read.

`remove` keeps every removed entry in the trash, so `undo` brings it back,
but the kept copy holds the disk space and a very large removal is slow. To
free disk space at once without keeping anything, use `erase`, which removes
files and directory trees permanently, after a preview and a confirmation
token. `remove` does not change, with one exception: a directory that a build
recreates is removed at once, without a copy in the trash. These are a
directory named `node_modules`, a directory with a `CACHEDIR.TAG` file that
starts with the signature of the cache directory tagging specification (the
build directory of `cargo` wherever the project puts it), and a directory
named `target` next to a `Cargo.toml` or a `pom.xml`. The result lists the
directory under `irreversible` (`previous_content_not_kept`) with the detail
that the directory can be recreated by the build, `undo` cannot restore it, and
the space is freed at once; the plan does not count it in the size that the
trash would have to take.

A record with `etag` must still have that entity tag; a changed entry or
file fails with `E_STALE` before anything changes. When nothing is removed,
the result reports `nothing_matched`.

| Notable code | Meaning |
|---|---|
| `references_left` | other files still name a removed entry; `detail` lists the locations |
| `nothing_matched` | nothing was removed |

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `list<path>` | required | Paths to remove in the source form; directories are removed with their content unless recursive is false. |
| `on_missing` | `enum(skip\|error)` | `skip` | Behaviour when a path does not exist. |
| `recursive` | `bool` | `true` | Remove a directory with its content; false removes only an empty directory and fails before any change for one that holds entries. |
| `check_references` | `bool` | `false` | Report references to the removed names left after the change. |

## Input and output

| Form | Input | Output |
|---|---|---|
| `source` | `none` | `effect` |
| `stage` | `entry`, `registry_value`, `line`, `match`, `item`, `node`, `job` | `effect` |

The `effect` record has one `change` with action `delete` per removed entry;
a directory removed with its content has the flag `recursive`. A file edited
by `line` or `match` records has one `change` with action `modify` and the
number of removed lines or matches and the `diff` of the file, as `write`,
`edit` and `patch` give it; `match` records remove the matched text, not the
whole line, so use `lines ... |> remove` for whole lines. The `summary` counts `removed`, `files`,
`directories`, `links`, `bytes`, `missing`, `lines` and `matches`.

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | Removed files, directories and content are kept in the trash. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `job` | `local` | `irreversible` | Removing a job deletes its record and output files without a trash copy. |

## Examples

Remove a file:

```nurt example
remove "/home/user/build.log"
```

```text expected
remove: 1 target, files 1
```

Remove a directory tree and ignore a path that does not exist:

```nurt example
remove "/home/user/app/cache" "/home/user/app/old.log"
```

Remove a directory only when it is empty:

```nurt example
remove "/home/user/app/empty" recursive: false
```

Remove two lines from a file:

```nurt example
lines "/home/user/notes.txt" 2..3 |> remove
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | the source form has no path | give `path` |
| `E_NOT_FOUND` | a path does not exist with `on_missing: error` | check the path or use `on_missing: skip` |
| `E_ASSERT` | a directory holds entries with `recursive: false` | remove the entries first or leave `recursive: false` out |
| `E_STALE` | an entry or file changed since it was read, or a line or match is no longer where the record says | read or search the file again |
| `E_INVALID_VALUE` | a file is removed and edited in the same call, a path has `..` after a symbolic link, or a target is a protected path (a root, a home directory, a system directory, the trash or a mount point; see [Protected paths](../site/effect-report.md#protected-paths)) | remove the file or its lines, not both, or write the path without `..`; a protected path is refused with `approve` and with `privilege: elevated` as well, so name a path below it |
| `E_TYPE` | a record of a kind `remove` does not accept, or a `line` or `match` record without its number fields | pass records of `list`, `find`, `lines`, `read` or `search` |
| `E_IN_USE` | Windows: an entry is open in another process; the error lists the processes | close the entry there |
| `E_PATH_RELATIVE` | a relative path without a base directory | give an absolute path or set `base` |

## Related

`erase`, `move`, `rename`, `copy`, `lines`, `search`, `find`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
