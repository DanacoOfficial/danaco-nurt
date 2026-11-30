---
command: git.branch
group: git
summary: List branches, or create, rename, switch or delete them.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/git.branch.md -->
<!-- Responsibility:   Documents git.branch. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.1, 2026-11-27 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# git.branch

## Synopsis

```text
git.branch <repo> [name: value]...
```

## Description

`action` selects the operation: `list` (the default), `create`, `rename`,
`delete` or `purge`. `name` is the branch the action applies to: the branch to
create or rename, one or several branches to delete, or the kept copies to
purge (`name: "all"` for every copy). `new_name` is the new name of a renamed
branch.

The previous form selects the action by a parameter named after it, which
carries the target: `create: "x"`, `rename: "x"`, `delete: "x"` and
`purge: "x"`. It remains accepted and works as before, and `action: create
name: "x"` and `create: "x"` are the same call. A call that gives both forms is
accepted when they mean the same and fails with `E_ARG` and the problem
`param_conflict` when they select different actions or name different
branches. `name` without `action`, and `action: list` with `name`, also fail
with `param_conflict`. `switch` and `checkpoint` are flags of `action: create`.

With `action: list` the command reads the
repository and lists the local branches in the order of `git branch --list`,
or the remote-tracking branches with `remote: true`. Symbolic remote
references such as `origin/HEAD` are not listed. Each local branch carries its
upstream, the numbers of commits ahead of and behind it, `upstream_gone` when
the configured upstream no longer exists, and the working tree in which it is
checked out.

`action: create` writes `refs/heads/<name>` at the commit of `from` and the reflog
entry `branch: Created from <from>`. When `from` names a remote-tracking branch
of a configured remote and `branch.autoSetupMerge` is not `false`, the
configuration receives `branch.<name>.remote` and `branch.<name>.merge`, as
`git branch` writes them. With `switch: true` the working tree, the index and
`HEAD` move to the new branch by the rules of `git switch -c`: local changes
that do not conflict are carried over, and the reflog of `HEAD` receives
`checkout: moving from <old> to <name>`. `checkpoint: true` records the working
tree and the index as a checkpoint (`git.checkpoint`) in the same operation,
before the switch.

`action: rename` moves the reference, its reflog and the `branch.<name>` section of
the configuration, and moves `HEAD` of every working tree that points to the
branch, writing `Branch: renamed <old> to <new>` to the reflogs as
`git branch -m` does.

`action: delete` removes branches and their reflogs, also from `packed-refs`. A branch
is merged when its commit is reachable from its upstream, or from `HEAD` when
it has no upstream; a branch that is not merged is deleted only with
`force: true` and is reported as `branch_deleted_unmerged`. A branch checked
out in this or another working tree is never deleted. When the configuration
key `git.trash_refs` is `true`, the value of each deleted branch is kept as
`refs/nurt/trash/<name>-<seconds>`; `trash: true` lists the kept copies and
`action: purge` removes them, or all of them with `name: "all"`. A `purge` name selects
a copy by its reference, by the last component of the reference
(`<name>-<seconds>`), or every copy of a deleted branch by the branch name. A
name that is both the last component of one copy and the branch name of other
copies, such as `a-1` for the copy `a-1` and the copies `a-1-<seconds>`, is
refused with the problem `ambiguous`; name the references instead.

With `check_references` the command reports references that still name a
renamed or deleted branch: symbolic references to it and `branch.<name>.merge`
entries of branches that track it with `remote = .`.

`expect_state` takes the `state_token` of an earlier `git.branch` effect.
The token covers `HEAD`, `packed-refs` and the local branches; when it differs
nothing changes and the command fails with `E_STALE`.

Every reference file is written under a Git-compatible `<file>.lock`
protocol through the journal; an existing lock fails with `E_GIT_LOCKED`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `repo` | `path` | required | Repository or path inside it. |
| `action` | `enum(list\|create\|rename\|delete\|purge)` | `list` | Operation on branches; list is the default and reads, the others change the repository. |
| `name` | `text \| list<text>` | none | Branches the action applies to: the branch to create or rename, the branches to delete, or the preserved copies to purge (all for every copy). |
| `remote` | `bool` | `false` | List remote-tracking branches. |
| `create` | `text` | none | Previous form of action: create with name; name of a branch to create. |
| `from` | `text` | `"HEAD"` | Start point of the new branch. |
| `rename` | `text` | none | Previous form of action: rename with name; branch to rename. |
| `new_name` | `text` | none | New name of the renamed branch. |
| `switch` | `bool` | `false` | Flag of action: create: switch to the branch after creating it. |
| `checkpoint` | `bool` | `false` | Create a checkpoint of the working tree before switching. |
| `delete` | `text \| list<text>` | none | Previous form of action: delete with name; branches to delete. |
| `force` | `bool` | `false` | Delete branches that are not merged. |
| `trash` | `bool` | `false` | List the preserved copies of deleted branches instead of the branches. |
| `purge` | `list<text> \| enum(all)` | none | Previous form of action: purge with name; preserved copies of deleted branches to remove. |
| `check_references` | `bool` | `true` | After delete or rename, report other references that still name the old branch. |
| `expect_state` | `text` | none | State token from an earlier read; nothing changes when the repository state differs. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `branch`, `effect`, `git_trash_entry` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Reversibility conditions | Branch changes are reversible from the journal, which keeps the previous value of each reference. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `create` | `local` | `reversible` | Applies with action: create, or with the previous form create, with or without switch. |
| `rename` | `local` | `reversible` | Applies with action: rename, or with the previous form rename. |
| `delete` | `local` | `reversible` | Applies with action: delete, or with the previous form delete. |
| `purge` | `local` | `reversible` | Applies with action: purge, or with the previous form purge. |

## Examples

List the local branches with their upstreams.

```nurt example
git.branch "/home/user/repo"
```

```text expected
branch name: main current: true upstream: origin/main ahead: 1 behind: 0
```

Create a branch at a tag and check it out, keeping a checkpoint first.

```nurt example
git.branch "/home/user/repo" action: create name: "fix/1.2" from: "v1.2.0" switch: true checkpoint: true
```

Rename the current branch.

```nurt example
git.branch "/home/user/repo" action: rename name: "master" new_name: "main"
```

Delete a branch that was never merged.

```nurt example
git.branch "/home/user/repo" action: delete name: "spike" force: true
```

The previous form of the same deletion, which is still accepted.

```nurt example
git.branch "/home/user/repo" delete: "spike" force: true
```

List the kept copies of deleted branches.

```nurt example
git.branch "/home/user/repo" trash: true
```

```text expected
git_trash_entry name: spike kind: branch ref: refs/nurt/trash/spike-1767225600
```

Remove all kept copies of deleted branches.

```nurt example
git.branch "/home/user/repo" action: purge name: "all"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_GIT_REF` | The name is invalid (`invalid_name`), the branch exists (`exists`), does not exist (`missing`), is checked out (`current_branch`, `checked_out`) or is not merged (`not_merged`). | `git.branch "/home/user/repo" delete: "spike" force: true` |
| `E_GIT_REVISION` | `from` does not resolve to a commit. | `git.log "/home/user/repo"` |
| `E_GIT_DIRTY` | With `switch`, local changes would be overwritten. | `git.stash "/home/user/repo" action: push` |
| `E_GIT_LOCKED` | A reference lock exists. | Wait for the other process or remove the stale lock |
| `E_STALE` | A reference changed between planning and writing, or `expect_state` differs. | Read the branches again and repeat the call |
| `E_ARG` | Parameters exclude each other, or the new and the previous form select different actions or name different branches (`param_conflict`). | Pass `action` with `name`, or one previous-form parameter |
| `E_MISSING_PARAM` | `rename` without `new_name`, or an action without `name` (`missing_name`). | Add `new_name` or `name` |

## Related

`git.switch`, `git.tag`, `git.checkpoint`, `git.status`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
