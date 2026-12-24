---
command: watch
group: system
summary: Report the changes of files and directories as they happen.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/watch.md -->
<!-- Responsibility:   Reference of the `watch` command: report the changes of files and directories as they happen. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# watch

## Synopsis

```text
watch <path> [name: value]...
```

## Description

`watch` observes files and directories through the facility of the system
(inotify on Linux, FSEvents on macOS, `ReadDirectoryChangesW` on Windows) and
returns one `map` record for each change. It is the counterpart of `fs.watch`
and `chokidar` of Node.js, `inotifywait` and `fswatch`, and
`System.IO.FileSystemWatcher` of PowerShell.

The stream is lazy: a stage after `watch` sees each record when the change
happens, and the command ends after `count` records, after `duration`, or when
the execution is cancelled. Without `count` and `duration` it runs until
cancellation, which ends the stream with `E_CANCELLED`; the time limit of the
program applies to it as to every command that waits, and a `duration` raises
that limit as `sleep` does.

A record has these fields:

| Field | Content |
|---|---|
| `event` | `create`, `modify`, `remove` or `rename`. |
| `path` | The path that changed; for a rename the new path. |
| `type` | `file`, `directory` or `unknown` (a removed entry whose kind the system does not report). |
| `from` | Only for a rename the system reports as one pair: the old path. |
| `at` | The instant at which the change was reported. |

A move out of a watched directory is reported as `remove` and a move into it as
`create`, because the other end is not watched. A file saved by writing a
temporary file and renaming it onto the target (the write of Nurt, whose
temporary file is `.nurt-tmp-<operation>-<index>`, and editors, whose temporary
files are named `<name>.tmp`, `<name>.swp`, `<name>~` or `.goutputstream-<id>`)
is reported as one `create` of the target when the target did not exist when the
watch started or later, and as one `modify` when it did; the temporary file of
Nurt gives no record of its own. Repeated modifications of one
path within `debounce` are reported once, so that an editor or a program that
writes a file in several steps gives one record; other events are never
merged. `glob` keeps the paths whose full path or whose name matches the
pattern, and `events` the kinds of change that are wanted. Reads of files are
never reported.

The system can lose events when many arrive at once; the command reports what
it receives and does not read the directories again. A path that does not
exist ends the command with `E_NOT_FOUND` before it waits. A directory is
watched together with the directories below it unless `recursive: false`.
A symbolic link below the directory is watched as an entry and not entered; a
link given as the path is.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `path` | `list<path>` | required | Files and directories to watch. |
| `events` | `list<enum(create\|modify\|remove\|rename)>` | `[create, modify, remove, rename]` | Kinds of change to report. |
| `recursive` | `bool` | `true` | Watch the directories below a directory as well. |
| `glob` | `glob` | none | Report only the paths whose full path or name matches the pattern. |
| `count` | `int` | `0` | End after this number of records; 0 sets no limit. |
| `duration` | `duration` | none | End after this time; without it the command runs until the execution is cancelled. |
| `debounce` | `duration` | `100ms` | Report repeated modifications of one path within this time once. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `map` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Waits | always blocks the call |

The command only reads. It opens no log operation and its static check
reports the watched paths and that it waits.

## Examples

Wait for the first change of a configuration file, for at most ten minutes:

```nurt example
watch "/home/user/app/config.toml" count: 1 duration: 10m
```

Report the new files of a directory, with the type of each:

```nurt example
watch "/home/user/incoming" events: [create] duration: 1h |> select path type
```

Report changes of Rust files below a tree, without the directories:

```nurt example
watch "/home/user/app/src" glob: "*.rs" events: [create, modify] duration: 30m |> filter type == "file"
```

Watch one directory without its subdirectories, and merge writes that come
within one second:

```nurt example
watch "/home/user/logs" recursive: false debounce: 1s duration: 5m
```

Wait for a new archive, and then list it:

```nurt example
watch "/home/user/incoming" glob: "*.zip" events: [create] count: 1 duration: 1h |> select path
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | `path` is missing. | Give the files or directories to watch. |
| `E_INVALID_VALUE` | `path` or `events` is empty, an event is not one of the four, `count` or a duration is negative, or `glob` is not a pattern. | Correct the value as described in the message. |
| `E_TYPE` | A parameter has a value of another type. | Give a value of the type in the table. |
| `E_NOT_FOUND` | A watched path does not exist. | Create the path or watch its directory. |
| `E_PERMISSION` | The system refuses to watch a path. | Check the permissions of the path. |
| `E_LIMIT` | The system has no more watches, for example the limit of inotify watches. | Watch fewer directories with `recursive: false` or raise the limit of the system. |
| `E_IO` | The facility of the system failed while the command waited. | Run the command again. |
| `E_CANCELLED` | The execution was cancelled. | Run the command again. |
| `E_TIMEOUT` | The time limit of the program elapsed. | Give `duration` or raise the limit. |

## Related

`sleep`, `find`, `filter`, `select`, `http.serve`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
