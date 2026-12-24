---
command: git.resolve
group: git
summary: List the conflicts of a stopped merge or rebase with the content of each side, or resolve a conflicted file by hunk, by side or with given content.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/git.resolve.md -->
<!-- Responsibility:   Documents git.resolve. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# git.resolve

## Synopsis

```text
git.resolve <repo> action: <enum(list|resolve)> [name: value]...
```

## Description

Resolves the conflicts that a stopped `git.merge` or `git.rebase` left, without
editing conflict markers by hand. The command works in two steps: `action:
list` reads the conflicts, `action: resolve` settles one file.

`action: list` returns one `git_conflict` record for each path that has
conflict stages in the index, in index order; `path` limits the list to one
file. The record gives the `kind` of the conflict, the object identifiers of
the three stages and, for a text file whose working tree copy holds conflict
markers, `markers: true` and the list `hunks`. Each hunk has its `number`
among the conflicts of the file (from 1), the lines `start` and `end` of its
markers in the working tree file, and the text of both sides: `ours` (the
current branch, the stage 2 side), `theirs` (the merged commit, or the
replayed commit during a rebase) and, when the markers carry it, `base` (the
common ancestor, which Git writes with `merge.conflictStyle` `diff3` or
`zdiff3`). Marker lines are recognized by their length: the closing and the
separating lines must be as long as the opening line, so that a line of `=`
characters inside the text is not taken for a marker.

`action: resolve` settles the file named by `path`:

- `take` keeps one side in every hunk: `ours`, `theirs`, `both` (the current
  side followed by the other side) or `base`.
- `hunks` chooses a side per hunk, as a map from the hunk number to the side;
  a hunk named here overrides `take`.
- `hunk` and `content` replace one hunk by the given text; the text gets a
  line ending when it has none. A hunk may be chosen only once.

Hunks that are not chosen keep their markers, so a file can be settled in
several calls. The lines outside the hunks stay as the merge left them. When
no hunk is left, the file is staged: its conflict stages are replaced by one
entry with the new content (converted as `git add` converts it, and recorded
in the resolve-undo data as `git add` records it). While a hunk is left, only
the working tree file changes and the path stays unmerged.

A file without conflict markers is settled as a whole with `take`: a binary
file, a path added on both sides, a path that one side deleted and the other
changed. The file takes the content of the chosen side; when that side
deleted the path, the file is removed and its entries leave the index.
`both` has no meaning for such a file, and hunks cannot be chosen.

The file and the index change through one log operation, so one `undo`
restores the markers, the file and the conflict stages. The command does not
create commits, does not move a branch and does not continue the operation.
The change of the file counts the hunks it settled as replacements (`2 repl`
for two hunks); a file settled as a whole has no such count.

The `effect` record of a resolution reports what is left: `conflicts` holds
the paths that still have conflict stages, `conflicts_left` their number,
`in_progress` the operation (`merge` or `rebase`) and `next_step` the call
that comes next: `git.resolve ... action: list` while conflicts are left, and
when none is left `git.merge ... action: continue` or `git.rebase ...
action: continue`.

Submodules, directories and files with malformed markers (a hunk opened
inside a hunk, or never closed) are not resolved: the call fails with
`E_GIT_UNSUPPORTED` and names the call that stages the file after it was
edited by hand.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `repo` | `path` | required | Repository or path inside it. |
| `action` | `enum(list\|resolve)` | required | List the conflicts with their hunks, or resolve one file. |
| `path` | `path \| list<path>` | none | Conflicted file or files, as absolute paths or paths relative to the repository (the form `list` prints) or to `base`; required to resolve, limits the list to these files. `hunks`, `hunk` and `content` need a single file; with several files `take` applies to each, and the files are resolved in one operation. |
| `take` | `enum(ours\|theirs\|both\|base)` | none | Side to keep in every hunk of the file, or in the whole file when it has no markers. |
| `hunks` | `map<enum(ours\|theirs\|both\|base)>` | none | Side to keep per hunk, by hunk number, such as {"1": "ours", "2": "theirs"}; overrides take. |
| `hunk` | `int` | none | With content: number of the hunk to replace. |
| `content` | `text` | none | Text that replaces the hunk named by hunk. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect`, `git_conflict` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | The previous content of the file and of the index is kept in the trash. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `list` | `read` | `read` |  |

## Examples

A merge stopped with conflicts. List them: the file `src/lib.rs` has two
hunks, with the lines of their markers and both sides.

```nurt example
git.resolve "/home/user/project" action: list
```

```text expected
git_conflict path: src/lib.rs kind: both_modified markers: true hunks: [{number: 1 start: 12 end: 18 ours: "let limit = 10;\n" theirs: "let limit = 20;\n"} {number: 2 start: 31 end: 37 ours: "retry(3)\n" theirs: "retry(5)\n"}]
```

Keep the current side in the first hunk and the other side in the second
one. Nothing is left, so the report names the call that concludes the merge.

```nurt example
git.resolve "/home/user/project" action: resolve path: "/home/user/project/src/lib.rs" hunks: {"1": ours, "2": theirs}
```

```text expected
effect.git state: completed conflicts_left: 0 in_progress: merge next_step: "git.merge \"/home/user/project\" action: continue"
```

Take the other side everywhere in a file.

```nurt example
git.resolve "/home/user/project" action: resolve path: "/home/user/project/src/lib.rs" take: theirs
```

Replace the second hunk by a text of your own and keep the first hunk's
current side.

```nurt example
git.resolve "/home/user/project" action: resolve path: "/home/user/project/src/lib.rs" take: ours hunk: 2 content: "retry(4)"
```

Settle a binary file with the version of the merged branch, in a rebase.

```nurt example
git.resolve "/home/user/project" action: resolve path: "/home/user/project/assets/logo.png" take: theirs
git.rebase "/home/user/project" action: continue
```

Undo a resolution: the markers and the conflict stages come back.

```nurt example
undo
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_NOT_FOUND` | `path` has no conflict stages (`not_conflicted`). | List the conflicts: `git.resolve "<repo>" action: list`. |
| `E_MISSING_PARAM` | `path` is missing, or nothing is chosen (`nothing_selected`), or `hunk` and `content` are not given together (`hunk_and_content`). | Give `take`, `hunks`, or `hunk` with `content`. |
| `E_INVALID_VALUE` | A hunk number the file does not have (`unknown_hunk`), `base` of a hunk without a base (`base_unavailable`), hunks chosen for a file without markers (`no_hunks`), a hunk chosen twice (`duplicate_hunk`) or an unknown side (`unknown_side`). | List the hunks, or choose `ours`, `theirs` or `both`. |
| `E_GIT_UNSUPPORTED` | A submodule, a directory or malformed markers (`unsupported_conflict`, `malformed_markers`), `both` for a file without markers (`both_unsupported`), or a bare repository (`bare`). | Resolve the file by hand and stage it with `git.stage`, or choose a side with `take`. |
| `E_ARG` | `path` is not a file inside the working tree (`invalid_path`). | Give the absolute path of a conflicted file inside the working tree. |
| `E_GIT_LOCKED` | `index.lock` exists. | Wait for the other Git process or remove the lock file. |
| `E_STALE` | The file or the index changed after the call was planned. | Repeat the call. |

## Related

`git.merge`, `git.rebase`, `git.stage`, `git.status`, `git.diff`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
