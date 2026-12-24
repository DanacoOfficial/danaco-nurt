---
command: git.tag
group: git
summary: List tags, or create or delete a tag.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/git.tag.md -->
<!-- Responsibility:   Documents git.tag. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-05 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# git.tag

## Synopsis

```text
git.tag <repo> [name: value]...
```

## Description

`action` selects the operation: `list` (the default), `create` or `delete`;
`name` is the tag to create or to delete. Without `action`, the previous forms
still select it: `name` alone creates a tag, and `delete: "x"` deletes one, as
`action: delete name: "x"` does. A call that gives both forms is accepted when
they mean the same and fails with `E_ARG` and the problem `param_conflict` when
they select different actions or name different tags. `action: list` with
`name` or `delete` also fails with `param_conflict`.

With `action: list` the command lists the tags in the order of
`git tag --list`. An annotated tag reports its tagger, time, message and the
object it points to; a lightweight tag reports only its target.

`action: create` (or `name` alone) creates `refs/tags/<name>` at `revision`. Without `message` the tag is
lightweight. With `message` an annotated tag object is written first; the
message is cleaned as `git tag -m` cleans it (trailing white space removed,
runs of blank lines collapsed, leading and trailing blank lines removed, one
final line feed) and the object is byte-identical to the one `git tag -a -m`
writes for the same tagger and time. The tagger is the committer identity of
the repository: `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL` and
`GIT_COMMITTER_DATE`, then `user.name` and `user.email`, and the clock of the
execution.

With `sign: true` an annotated tag is signed with the key named by
`user.signingKey` in the format of `gpg.format` (`openpgp`, `ssh` or `x509`); without
`sign` the setting `tag.gpgSign` decides, and `sign: false` creates an
unsigned tag when `tag.gpgSign` is `true`. An OpenPGP signature is made by the
program named by `gpg.openpgp.program` or `gpg.program` (`gpg` by default),
started through the program service as in `git.commit`; an SSH signature is
made in the process, or by `gpg.ssh.program` when it is set, and an X.509
signature by `gpg.x509.program`, as `git.commit` describes. A
signed tag needs a message; a tag without a message stays lightweight and
unsigned.
The result of a signed tag carries the note `signed` with the key that signed
it, as the result of `git.commit` does.

`action: delete` removes the tag reference, from its loose file and from
`packed-refs`; the tag object stays in the object database.

A reflog of a tag is written only when `core.logAllRefUpdates` is `always`,
with the message `tag: tagging <id> (<subject>, <date>)` of `git tag`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `repo` | `path` | required | Repository or path inside it. |
| `action` | `enum(list\|create\|delete)` | `list` | Operation on tags; without action, name creates a tag and the previous form delete deletes one. |
| `name` | `text` | none | Name of the tag to create, or to delete with action: delete. |
| `revision` | `text` | `"HEAD"` | Revision the new tag points to. |
| `message` | `text` | none | Message of an annotated tag. |
| `sign` | `bool` | the setting tag.gpgSign of the repository configuration | Create a signed annotated tag with the signing key of the repository configuration. |
| `delete` | `text` | none | Previous form of action: delete with name; tag to delete. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `git_tag`, `effect` |

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Reversibility conditions | Tag changes are reversible from the trash, which keeps the previous value of each reference. |
| External use | `user_program`: `gpg`; Runs gpg (gpg.openpgp.program or gpg.program) when an annotated tag is signed with an OpenPGP key, whether sign is given or tag.gpgSign is set. |

| Action | Effect | Reversibility | Note |
|---|---|---|---|
| `create` | `local` | `reversible` | Applies with action: create. |
| `name` | `local` | `reversible` | Applies when name is given without action; creates the tag. |
| `delete` | `local` | `reversible` | Applies with action: delete, or with the previous form delete. |

## Examples

List the tags.

```nurt example
git.tag "/home/user/repo"
```

```text expected
git_tag name: v1.2.0 kind: annotated target: 4f2a9c1
```

Create a lightweight tag at the current commit.

```nurt example
git.tag "/home/user/repo" name: "build-417"
```

Create an annotated tag at another commit.

```nurt example
git.tag "/home/user/repo" name: "v1.3.0" revision: "release/1.3" message: "Release 1.3.0"
```

Create a signed annotated tag.

```nurt example
git.tag "/home/user/repo" name: "v1.3.1" message: "Release 1.3.1" sign: true
```

Create a tag with an explicit action.

```nurt example
git.tag "/home/user/repo" action: create name: "build-418"
```

Delete a tag.

```nurt example
git.tag "/home/user/repo" action: delete name: "build-417"
```

The previous form of the same deletion, which is still accepted.

```nurt example
git.tag "/home/user/repo" delete: "build-417"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_GIT_REF` | The name is invalid (`invalid_name`), the tag exists (`exists`) or does not exist (`missing`). | `git.tag "/home/user/repo" action: delete name: "v1.3.0"` |
| `E_GIT_REVISION` | `revision` cannot be resolved. | `git.log "/home/user/repo"` |
| `E_GIT_SIGN` | The tag is signed and no key is available (`signer_unavailable`), or signing fails. | Configure `user.signingKey`, or pass `sign: false` |
| `E_MISSING_PARAM` | `sign: true` without `message` (`missing_message`), or `action: create` or `delete` without `name` (`missing_name`). | Add `message` or `name` |
| `E_GIT_LOCKED` | A reference lock exists. | Wait for the other process or remove the stale lock |
| `E_STALE` | A reference changed between planning and writing. | Run the command again |
| `E_ARG` | `name` and `delete` are both given without `action`, or `action` contradicts `name` or `delete` (`param_conflict`). | Pass `action` with `name` |

## Related

`git.branch`, `git.log`, `git.show`, `undo`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
