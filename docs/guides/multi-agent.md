---
name: multi-agent
description: Several agents or sessions changing the same files without overwriting each other.
commands: [read, info, write, replace, edit, set, history, undo]
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/guides/multi-agent.md -->
<!-- Responsibility:   Guide: several agents or sessions changing the same files without overwriting each other. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-21 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# multi-agent

## The etag

Every file read carries an `etag`, a value that identifies its content. A change to the file is applied only when the file still has the content that was read. `read` and `info` return the `etag` in their records, and a changing command checks it before it writes.

```nurt
info "/srv/app/config.toml"
```

## Conditional writes

The parameter `if_match` makes the check explicit: the change is applied only when the file has the given `etag`. `write`, `replace`, `insert`, `edit`, `set` and `patch` accept it. Without `if_match` the check uses the state that the same call read.

`if_match` takes the `etag` exactly as `info`, `lines`, `read` and the reports give it: `<size>-<modified>-<volume>-<id low>-<id high>` in hexadecimal, followed by `-sha256:<hex>` when the record holds the content hash. The content hash alone, `sha256:<hex>`, is accepted too, and so are its first digits, at least 8 of them, with or without `sha256:`, as the reports show the hash (`4fdbc441`).

```nurt
write "/srv/app/config.toml" "mode = 1\n" mode: overwrite if_match: "4b-18edd1e4af13e777-905-5e06f99-0"
```

## Stale content

A change to a file that another session modified after it was read fails with `E_STALE` and leaves the file unchanged. The error names the path and the current `etag` in the form of the `if_match` that was given, and its `fix` is the call with that `etag`. The remedy is to read the file again, decide whether the change still applies and send the change with the new `etag`.

## Retrying

A read that follows `E_STALE` returns the current content. `read` with `unchanged_since` returns nothing when the file did not change since the given `etag`, which makes a repeated check cheap. A program that changes several files stops at the first conflict before any file is written.

```nurt
read "/srv/app/config.toml" unchanged_since: "a41f9c"
```

## Sessions and the log

The call parameter `session` names the session of a call. The log records the session of each operation, and `history` lists the operations of the current session only, and `history all_sessions: true` those of every session (`agent` selects one named session); `undo` reverts only the operations of the current session unless `all_sessions: true` is given. An undo of an operation whose files were changed by another session reports the conflict instead of discarding the other change; see the guide `trash-undo`.

```nurt
history limit: 20
```

## Trying a change in a layer

On Linux an agent can run an unknown installer or build in a copy-on-write layer before it touches the files of the others. The layer belongs to the session that created it; `sandbox.list` shows the layers of the session and `all_sessions: true` those of every session of the account.

| Step | Call |
|---|---|
| try a program and keep nothing | `run ["make", "install"] cwd: "/srv/app" sandbox: true sandbox_exit: discard` |
| commit the chosen changes as one log entry that `undo` reverses | `sandbox.commit "sb3" paths: ["/srv/app"]` |
| drop a layer that is not wanted | `sandbox.discard "sb3"` |

A commit compares every entry with the files as they are now, so a file that another session changed after the run is a conflict (`changed_in_system`) and is not overwritten unless `on_conflict: overwrite` is given.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
