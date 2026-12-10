---
command: exec
group: system
summary: Replace the console process by a program once the program of the call has ended.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/exec.md -->
<!-- Responsibility:   Reference of the `exec` command: replace the console process by a program once the program of the call has ended. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# exec

## Synopsis

```text
exec <command> [name: value]...
```

## Description

Replaces the process of the command line by a program, as `exec` of a shell
does. It is meant for a program file or a call of the command line that ends by
handing the process to another program: a launcher script that starts a server,
an entry point of a container.

`exec` does not start the program at once. It resolves the program and checks
its limits like `run` does, and it keeps the request. The replacement happens
when the program that contains `exec` has ended, its trash entry was written
and its report was printed, and only when the program succeeded; after a
failure the console says on the error stream that the replacement was skipped
and exits with the code of the failure. `exec` also ends the program, as
`exit 0` does: no statement written after it runs, the cleanups of `on_exit`
do, and a second `exec` fails with `E_INVALID_VALUE`.

**Unix systems.** The process image is replaced (`execvp`): the program keeps
the process identifier, the parent, the session, the standard streams and the
signal dispositions of the console, and the exit code of the process is the
exit code of the program. `priority`, `max_cpu`, `max_memory`, `umask` and the
other limits apply to the program, as `nice`, `ulimit` and `umask` before
`exec` do in a shell.

**Windows.** A process image cannot be replaced there, so the program starts in
a new process that has the console of the process, the console waits for it and
ends with its exit code; `priority` applies as the priority class. A program
with `max_cpu`, `max_memory` or `max_processes` joins a job object with those
limits, as a program of `run` does, and Ctrl-C reaches only the program while
the console waits. `umask`, `max_open_files`, `max_file_size` and `max_stack`
fail with `E_OS_ONLY`, because Windows has no equivalent.

**Trash and report.** The entry of the program that holds `exec` is complete
before the replacement and records the replacement as an irreversible effect
(`process replaced by <program>`); `undo` of the entry does not undo it. The
report is printed before the program starts, and the program writes to the
streams of the console afterwards. The changes the program makes are not
detected and not recorded, because the console is no longer there to detect
them: use `run` when the changes must be recorded.

Only a process that runs one program can be replaced: a program given as
arguments (`nurt exec ...`, `nurt <program>`), a program file, a script and the
line of `nurt -c`. In
the interactive session a line with `exec` ends the session and the program
takes its place, as `exec` does in a shell; a failed line does not. The servers
(`nurt serve`, `nurt mcp`) and the C interface answer many programs and fail
with `E_UNSUPPORTED` and the fix `run`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `command` | `list<text>` | required | Program and arguments; the first element is the program. |
| `cwd` | `path` | the call parameter base, otherwise the current directory of the process | Working directory of the program. |
| `env` | `map<text>` | none | Environment variables to set. |
| `inherit_env` | `enum(all\|none)` | `all` | Inherit the environment of the console or start with an empty one. |
| `max_cpu` | `duration` | none | Limit of processor time (ulimit -t); a job object enforces it on Windows. |
| `max_memory` | `size` | none | Limit of memory (ulimit -v); a job object enforces it on Windows. |
| `priority` | `enum(low\|normal\|high) \| int` | `normal` | Scheduling priority: low, normal, high, or a niceness from -20 to 19 as nice -n gives it. |
| `umask` | `text \| int` | none | File mode creation mask of the program in octal digits, 022 or "022"; Unix only. |
| `max_open_files` | `int` | none | Limit of open files of the program (ulimit -n); Unix only. |
| `max_processes` | `int` | none | Limit of processes: of the account on Unix systems (ulimit -u), of the whole tree on Windows. |
| `max_file_size` | `size` | none | Limit of the size of a file the program writes (ulimit -f); Unix only. |
| `max_stack` | `size` | none | Limit of the stack of the program (ulimit -s); Unix only. |
| `core_dump` | `bool` | none | false forbids core files (ulimit -c 0). |
| `io_priority` | `enum(idle\|low\|normal\|high)` | none | Priority of the disk input and output of the program (ionice); Linux only. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `effect` |

Produces one `effect` record: `action` is `replace`, `target` is the process of
the console and `after` is the program.

## Effect

| Property | Value |
|---|---|
| Category | `run` |
| Effect | `process` |
| Reversibility | `irreversible` |
| Implementation | `builtin` |
| Reversibility conditions | The replacement cannot be undone. The changes of the replacing program are not detected. |

## Examples

Hand the process to a server, as the last line of a launcher file.

```nurt example
exec ["/usr/local/bin/server", "--port", "8080"] cwd: "/srv/app"
```

Hand the process to a program with a clean environment and a lower priority.

```nurt example
exec ["/usr/bin/env"] cwd: "/srv/app" inherit_env: none env: {"LANG": "C"} priority: 10
```

Limit the files a program may open and forbid its core files, as
`ulimit -n 1024; ulimit -c 0; exec ...` does.

```nurt example
exec ["/usr/bin/make", "test"] cwd: "/srv/app" max_open_files: 1024 core_dump: false umask: "027"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_UNSUPPORTED` | The process is a server (`serve`, `mcp`) or the C interface and cannot be replaced. | Use `run`. |
| `E_PROGRAM_NOT_FOUND` | The program is not found in `PATH`. | Give the program with its directory. |
| `E_OS_ONLY` | A limit that Windows has no equivalent of: `umask`, `max_open_files`, `max_file_size` or `max_stack`. | Remove the limit on Windows. |
| `E_INVALID_VALUE` | A mask, limit or niceness is out of range, or the program already replaces the process. | Correct the value; write one `exec`. |
| `E_SPAWN` | The program cannot be started at the time of the replacement. | Check the permission of the file. |

## Related

`run`, `limits`, `session`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
