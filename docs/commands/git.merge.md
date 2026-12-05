---
command: git.merge
group: git
summary: Merge a branch into the current branch, or continue or abort a merge.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/git.merge.md -->
<!-- Responsibility:   Documents git.merge. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.5, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# git.merge

## Synopsis

```text
git.merge <repo> [name: value]...
```

## Description

With `action: start` (the default) the commit named by `branch` is merged
into the current branch. When the current commit is an ancestor of the
merged commit, the branch is fast-forwarded: the working tree, the index and
the branch move to the merged commit and no commit is created. When the
merged commit is already contained in the current branch, nothing changes
and the state is `up_to_date`. Otherwise a three-way merge against the best
common ancestor is computed; several best ancestors are first merged into a
virtual ancestor. Text is merged line by line with the histogram algorithm,
renames are followed according to `merge.renames` and `merge.renameLimit`,
and the `merge` and `conflict-marker-size` attributes are honoured.

A clean three-way merge creates a merge commit whose parents are the
current commit and the merged commit. Its message is `Merge branch '<name>'`,
`Merge remote-tracking branch '<name>'`, `Merge tag '<name>'` or
`Merge commit '<revision>'`, followed by ` into <branch>` unless the current
branch matches `merge.suppressDest` (by default `main` and `master`).

The merge commit, and the commit of `action: continue`, is signed as
`git.commit` signs: with `sign: true`, or with `sign: auto` (the default) when
`commit.gpgSign` is set; `sign: false` leaves it unsigned. A fast-forward
creates no commit, so nothing is signed. The signature is made while the merge
is planned, so a missing key or program refuses the merge with `E_GIT_SIGN`
before anything is written; a preview runs no program and notes that the
commit would be signed.

When the merge has conflicts, or when `no_commit` is true, the merge stops:
the working tree holds the merged files with conflict markers, the index
holds stages 1, 2 and 3 of each conflicting path, and the state files
`MERGE_HEAD`, `MERGE_MSG`, `MERGE_MODE`, `AUTO_MERGE` and `ORIG_HEAD` are
written in the format of Git, so Git can conclude the merge as well. The
call then fails with `E_GIT_CONFLICT` and `effect_applied: true`; the
`effect.git` record lists the conflicts. The report is a `DECISION`, not an
`ERROR`: its first line is
`DECISION git.merge · E_GIT_CONFLICT · 2 conflicts · next: git.resolve "<repo>" action: list`,
and the files follow once, each with its number of hunks
(`f.txt (1 hunk)`). The success of `action: continue` is
`OK git.merge · merged <short>`.

A stopped merge is settled in three steps. `git.resolve action: list` reads
the conflicts: for each file the hunks between the markers with the lines of
the markers and the text of the sides `ours`, `theirs` and `base`.
`git.resolve action: resolve` keeps a side per hunk, a side for the whole
file or a text of your own, and stages the file when no hunk is left; one
`undo` takes the resolution back. The report of the last resolution gives
the number of conflicts that are left and the next call:
`git.merge action: continue` when none is left. Editing the markers by hand
and staging the file with `git.stage` leads to the same state.

`action: continue` concludes a stopped merge with a commit of the index. It
requires every conflict to be resolved and staged. The message is the
prepared `MERGE_MSG` without comment lines, or `message` when given.

`action: abort` returns the index and the working tree to `HEAD` for every
path the merge changed and removes the merge state files. Local changes of
paths that the merge did not touch are kept.

Every check that can refuse a merge runs before the first change: an
operation in progress, unresolved paths, staged changes (for a three-way
merge), local changes and untracked files in the way of the result.
Configured merge drivers (`merge.<name>.driver`) are not run. The built-in
text driver merges the file and the path is reported as
`filter_not_applied`.

Directory renames are applied as with `merge.directoryRenames=true`: a path
added on one side in a directory that the other side renamed is moved to
the renamed directory and the merge stays clean. Git, with its default
`merge.directoryRenames=conflict`, performs the same move and additionally
reports a `file location` conflict, leaving the moved path at stage 3 or 2.
The `merge.directoryRenames` setting is not read.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `repo` | `path` | required | Repository or path inside it. |
| `branch` | `text` | none | Branch to merge; required when action is start. |
| `action` | `enum(start\|continue\|abort)` | `start` | Start a merge, continue it after resolving conflicts, or abort it. |
| `fast_forward` | `enum(auto\|only\|never)` | `auto` | Fast-forward when possible, only fast-forward, or always create a merge commit. |
| `message` | `text` | none | Message of the merge commit. |
| `no_commit` | `bool` | `false` | Stop before creating the merge commit. |
| `sign` | `bool \| enum(auto)` | `auto` | Sign the merge commit: auto follows commit.gpgSign, true signs, false does not. A fast-forward creates no commit. |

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
| Reversibility conditions | The previous references and the exact previous content of every changed file are kept in the journal. |
| External use | `user_program`: `gpg`, `gpgsm`, `ssh-keygen`; Runs the program of the signature format when the merge commit is signed, whether sign is given or commit.gpgSign is set: gpg for OpenPGP, gpgsm for X.509, ssh-keygen when gpg.ssh.program or gpg.ssh.defaultKeyCommand is set for SSH. |

## Examples

Merge the branch `topic` into the current branch.

```nurt example
git.merge "/home/user/project" branch: "topic"
```

```text expected
effect.git state: completed branch: main
```

Create a merge commit even when the branch could be fast-forwarded, with an
own message.

```nurt example
git.merge "/home/user/project" branch: "release/1.4" fast_forward: never message: "Merge release 1.4"
```

Conclude a merge after the conflicts were resolved and staged.

```nurt example
git.stage "/home/user/project" action: add paths: ["/home/user/project/src/main.rs"]
git.merge "/home/user/project" action: continue
```

Resolve the conflicts of a stopped merge without editing the markers: read
the hunks, keep the current side of the first hunk and the other side of the
second one, then conclude the merge.

```nurt example
git.resolve "/home/user/project" action: list
git.resolve "/home/user/project" action: resolve path: "/home/user/project/src/main.rs" hunks: {"1": ours, "2": theirs}
git.merge "/home/user/project" action: continue
```

Abort a merge that stopped with conflicts.

```nurt example
git.merge "/home/user/project" action: abort
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_GIT_CONFLICT` | The merge stopped with conflicts (`effect_applied: true`), or the index has unresolved paths (`unmerged_paths`). | List the conflicts with `git.resolve "<repo>" action: list`, resolve the files with `git.resolve` (or stage them), and run `action: continue`; or run `action: abort`. |
| `E_GIT_DIRTY` | Staged changes (`staged_changes`), local changes (`local_changes`) or untracked files are in the way. | Commit or stash the changes: `git.stash "<repo>" action: push`. |
| `E_GIT_IN_PROGRESS` | Another operation is in progress, or no merge is stopped for `continue` and `abort` (`no_merge_in_progress`). | Conclude or abort the operation in progress. |
| `E_GIT_NON_FAST_FORWARD` | `fast_forward: only` and the histories diverged (`not_possible`), or the histories are unrelated (`unrelated_histories`). | Merge with `fast_forward: auto`, or rebase onto the branch. |
| `E_GIT_REVISION` | `branch` names no commit. | Give an existing branch, tag or commit. |
| `E_GIT_SIGN` | The merge commit cannot be signed (`no_key`, `agent_unavailable`, `key_locked`, `program_unavailable`, `program_failed`, `unsupported_format`). | Configure `user.signingKey` or start the key agent, or give `sign: false`. |
| `E_GIT_LOCKED` | `index.lock` or a reference lock exists. | Wait for the other Git process or remove the lock file. |
| `E_MISSING_PARAM` | `action: start` without `branch`. | Give `branch: "<name>"`. |

## Related

`git.status`, `git.resolve`, `git.stage`, `git.commit`, `git.rebase`,
`git.pull`, `git.stash`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
