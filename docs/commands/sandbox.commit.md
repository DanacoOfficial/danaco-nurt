---
command: sandbox.commit
group: sandbox
summary: Move the changes of a layer into the system through one transaction of the trash, so that one undo reverses them: every pending change, or the paths named; entries that conflict with the system stop the commit, are skipped or overwrite the system.
since: 0.1.14
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/sandbox.commit.md -->
<!-- Responsibility:   Documents sandbox.commit.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.commit

## Synopsis

```text
sandbox.commit [<id>] [name: value]...
```

## Description

`sandbox.commit` moves the pending changes of a copy-on-write layer into the system. Every change goes through one transaction of the trash: the command is one log entry of the kind `sandbox.commit`, the previous content of every target is kept, and one `undo` reverses the whole commit.

Without an identifier the command takes the only layer of the session that waits for a commit. Without `paths` it takes every pending entry of the layer; with `paths` only the entries that the paths name. A path names itself and everything below it; a text with `*`, `?` or `[` is a glob, and a glob without a leading `/` matches at any depth. `exclude` leaves entries pending with the same rules. A directory that the layer created above a chosen entry is committed with it and has the flag `implied`, so a file never arrives without its directory. A special file is never committed, and a file with the bit setuid or setgid only with `allow_special: true`; both are named in the note `special_permission`.

Before any change every chosen entry is compared with the system as it is now. A path that the system already holds with the same content and mode counts as applied and needs no operation. A conflict is a path the layer creates that exists with other content (`exists`), a path the layer changes that is gone (`missing`) or no longer of the kind it had when the program changed it (`type_changed`), a path that the system changed since the start of the run (`changed_in_system`), a symbolic link in the path that the layer does not replace (`symlink_in_path`), or a file whose content could not be copied into the layer (`content_not_kept`). The layer keeps the state of every path that it changes: a file written shortly before the run and a file that `undo` of an earlier commit put back hold what the program saw and are no conflict, whatever their times. `on_conflict` decides on them: `error` ends the call with `E_STALE` and every conflict at once, `skip` leaves them pending with the note `sandbox_conflict`, and `overwrite` applies `exists`, `type_changed` and `changed_in_system` and keeps the previous content in the trash.

The operations go in this order: created directories, parents first; created files, copied from the layer with the mode of the entry; changed files and links; created links; changes of the mode; removals, one per removed tree. The preview shows every target with its difference. After the commit the layer is `committed` when every entry is in the system and `partial` otherwise; a later `sandbox.commit` takes the rest as another log entry. When the commit is undone, its entries wait in the layer again.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `text` | none | The layer, for example sb3; without it the only layer of the session that waits for a commit. |
| `paths` | `list<text>` | none | Only these paths: a path names itself and everything below it, a pattern with * or ? is a glob, and a glob without a leading / matches at any depth; a directory that the layer creates above a chosen path is committed with it. |
| `exclude` | `list<text>` | none | Leave out the paths that these paths or patterns name; they stay pending. |
| `on_conflict` | `enum(error\|skip\|overwrite)` | `error` | Entries that conflict with the system: error stops with E_STALE and every conflict, skip leaves them pending, overwrite applies conflict:exists, conflict:type_changed and conflict:changed_in_system and keeps the previous content in the trash. |
| `allow_special` | `bool` | `false` | Also commit files with the bit setuid or setgid; a special file is never committed. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

The record `effect` has the target `sandbox:sb<N>`, the action `commit`, the number of the log entry in `op`, the applied changes in `changes` and the counters `entries`, `already_applied`, `skipped` and `special`.

## Effect

| Property | Value |
|---|---|
| Category | `change` |
| Effect | `local` |
| Reversibility | `reversible_if_preserved` |
| Implementation | `builtin` |
| Reversibility conditions | Committed changes are reversed by undo when the trash kept the previous content. |
| Operating systems | `linux` |

## Examples

Commit every change of a layer:

```nurt example
sandbox.commit "sb3"
```

Commit only what an installation wrote under a prefix:

```nurt example
sandbox.commit "sb3" paths: ["/home/user/opt"]
```

Commit the layer without its build cache, skipping entries that conflict with the system:

```nurt example
sandbox.commit "sb3" exclude: ["**/.cache/**"] on_conflict: skip
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Linux. | Run the command on a Linux host through `remote.run`. |
| `E_STALE` | Entries conflict with the system and `on_conflict` does not settle them; `problem` is `sandbox_conflict`, `details.paths` and `details.reasons` list them. | Look at them with `sandbox.changes <id> conflicts: true`, then commit with `on_conflict: skip` or `on_conflict: overwrite`. |
| `E_NOT_FOUND` | The layer is not in the store, no layer of the session waits for a commit, or the layer is committed, discarded, failed or lost; `problem` is `sandbox`. | List the layers with `sandbox.list`. |
| `E_MISSING_PARAM` | The call names no layer and several layers of the session wait for a commit. | Name one of the layers in `details.candidates`. |
| `E_IN_USE` | The program of the layer runs or its changes are being exported. | Wait until the program ends. |
| `E_INVALID_VALUE` | The identifier is not `sb` followed by a number. | Name the layer as `sandbox.list` shows it. |
| `E_SANDBOX_CORRUPT` | The store of the layer is damaged. | Discard the layer with `sandbox.discard`. |
| `E_CONFIG` | The engine has no state directory. | Configure the state directory of the engine. |

## Related

`sandbox.changes`, `sandbox.discard`, `undo`, `run`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
