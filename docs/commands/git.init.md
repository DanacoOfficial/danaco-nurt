---
command: git.init
group: git
summary: Create a repository in a new directory or in an existing one that has none.
since: 0.1.8
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/git.init.md -->
<!-- Responsibility:   Documents git.init. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# git.init

## Synopsis

```text
git.init <path> [name: value]...
```

## Description

Creates a Git repository in `path`, as `git init` does, with the layout that
Git writes: `HEAD`, `config`, `description`, `info/exclude`, `hooks` with the
sample hooks, `objects` and `refs`. The repository has no commits; `HEAD`
points to the unborn branch `initial_branch`.

`path` may be a directory that does not exist, if its parent does, or an
existing directory without a repository. The files of an existing directory
stay as they are; only `.git` is created in it. A repository with a working
tree is made unless `bare: true` is given. A bare repository needs a path that
does not exist, because its files are written into the directory itself.

Without `initial_branch` the branch is `init.defaultBranch` of the system and
the user configuration of Git, and `master` when the setting is not there, as
`git init` names it. The name must be a valid branch name; `HEAD` and a name
that starts with `-` are refused.

Unlike `git init`, the command does not reinitialize: a directory that holds
a repository, with a working tree or a bare one, is refused with
`already_repository` and nothing is written.

Undo removes what the call created: the new directory with the repository, or
`.git` of an existing directory.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `path` | required | Directory of the repository; a bare repository needs a path that does not exist. |
| `initial_branch` | `text` | none | Name of the branch HEAD points to; init.defaultBranch of the user configuration, else master, when not given. |
| `bare` | `bool` | `false` | Create a repository without a working tree. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible` |
| Implementation | `builtin` |
| Reversibility conditions | Undo removes the new directory, or only .git when the directory existed; the files of an existing directory are not touched. |

## Examples

Creates a repository in a new directory.

```nurt example
git.init "/home/user/app"
```

Creates a repository whose first branch is `main`.

```nurt example
git.init "/home/user/app" initial_branch: "main"
```

Creates a bare repository.

```nurt example
git.init "/srv/git/app.git" bare: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_EXISTS` | `path` holds a repository (`already_repository`), is not a directory (`destination_not_directory`), or exists while `bare` is true (`destination_exists`). | Use another path, or work in the repository that is there. |
| `E_NOT_FOUND` | The parent directory of `path` does not exist (`parent_missing`). | Create the parent directory first. |
| `E_INVALID_VALUE` | `initial_branch` is not a valid branch name (`invalid_branch_name`). | Pass a name such as `main`. |

## Related

`git.clone`, `git.status`, `git.commit`, `git.branch`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
