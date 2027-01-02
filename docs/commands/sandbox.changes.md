---
command: sandbox.changes
group: sandbox
summary: List the changes of a layer as change records with store layer: what its program created, changed and deleted, compared with the system as it is now; the system is not touched.
since: 0.1.14
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/sandbox.changes.md -->
<!-- Responsibility:   Documents sandbox.changes.md. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->


# sandbox.changes

## Synopsis

```text
sandbox.changes <id> [name: value]...
```

## Description

`sandbox.changes` lists what the program of a copy-on-write layer wrote: one record of the kind `change` per changed entry of the layer, in the order of the paths. Every record has `store: layer`: it is a change of the layer, not of the system, so it is not in the log, `undo` does not reach it and `@changed` does not list it. The report of `run … sandbox: true` shows the first 20 changes in its field `sandbox`; this command lists all of them.

| Entry of the layer | `action` | Flags |
|---|---|---|
| a new path | `create` | `directory`, `symlink` or `special` by the kind |
| a file or a link with another content | `modify` | `symlink` for a link |
| a deleted path | `delete` | `whiteout`; `directory` for a directory |
| a path with other permissions only | `attributes` | `mode_only` |

A directory that the program removed and created again is compared with the directory of the system name by name: a file written again with the same content and mode is no change, and a file that was not written again is a deleted path.

An entry with the bit setuid or setgid has the flag `setuid` or `setgid`; a special file has `special` and `not_committable`. A file has `size_before` and `hash_before` of the system and `size_after` and `hash_after` of the layer.

With `diff: true` a text file of at most `sandbox.diff_max_bytes` bytes gets its hunks in `diff`, at most `report.diff_max_hunks`, and the numbers of lines in `added` and `removed`. A file that matches a pattern of `sandbox.diff_exclude` has the flag `diff_omitted_secret` and no difference, a larger file has `too_large_to_compare`, and content that is not text in any known encoding has `binary`.

Every entry is compared with the system as it is now. `conflict:exists` marks a path the layer creates that the system now has, `conflict:missing` a path the layer changes or deletes that the system no longer has, `conflict:type_changed` a path that is no longer of the kind it had when the program changed it, and `conflict:changed_in_system` a file or a directory that the system changed after the start of the run, `conflict:symlink_in_path` a path below a symbolic link and `conflict:content_not_kept` a file whose content could not be copied into the layer. The comparison is the one that `sandbox.commit` makes, so the entries that `conflicts: true` lists are the entries for which a commit is refused, and the number `conflicts` of `sandbox.list` and `sandbox.show` counts them.

A path that is not valid UTF-8 keeps its bytes in `raw_path`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `id` | `text` | required | The layer, for example sb3. |
| `path` | `path` | none | Only the changes at this path or below it. |
| `glob` | `glob` | none | Only the changes whose path matches this pattern; a pattern without a leading / matches at any depth. |
| `diff` | `bool` | `false` | Add the differences of text files up to sandbox.diff_max_bytes; files of sandbox.diff_exclude get the flag diff_omitted_secret. |
| `conflicts` | `bool` | `false` | Only the changes that conflict with the system now: conflict:exists, conflict:missing, conflict:type_changed, conflict:changed_in_system, conflict:symlink_in_path or conflict:content_not_kept. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `change` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Operating systems | `linux` |

## Examples

List the changes of a layer:

```nurt example
sandbox.changes "sb3"
```

Show the differences of the files of one directory:

```nurt example
sandbox.changes "sb3" path: "/home/user/app" diff: true
```

List the changes that conflict with the system now:

```nurt example
sandbox.changes "sb3" conflicts: true
```

Count the deleted files of a layer:

```nurt example
sandbox.changes "sb3" |> filter action == "delete" |> count
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | The system is not Linux. | Run the command on a Linux host through `remote.run`. |
| `E_NOT_FOUND` | The layer is not in the store; `problem` is `sandbox`. | List the layers with `sandbox.list`. |
| `E_INVALID_VALUE` | The identifier is not `sb` followed by a number. | Name the layer as `sandbox.list` shows it. |
| `E_SANDBOX_CORRUPT` | The record or the list of changes of the layer is damaged. | Discard the layer with `sandbox.discard`. |
| `E_CONFIG` | The engine has no state directory. | Configure the state directory of the engine. |

## Related

`run` with `sandbox: true`, `sandbox.show`, `sandbox.list`, `sandbox.discard`.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
