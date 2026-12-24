---
command: session
group: core
summary: Show or change the state of the session: base directory, environment variables, virtual environment and the form of the results.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/session.md -->
<!-- Responsibility:   Reference of the `session` command: show or change the state of the session: base directory, environment variables, virtual environment and the form of the results. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session

## Synopsis

```text
session [name: value]...
```

## Description

A session is the identity that `history` and `jobs` already use: the call
parameter `session`, or the session of the console. `session` keeps the
settings of the session in the state directory, so that the later calls of
the session do not repeat them:

* `base`: the directory for relative paths and for `cwd` of every call of the
  session that gives no `base` of its own. The order of precedence is: a
  parameter of the command (`cwd`, a path), the call parameter `base`, the
  `base` of the session, the current directory of the process. The project
  configuration is read for the base of the session as for a given `base`;
* `env`: variables added to the environment of every `run` of the session and
  of the jobs it starts. A variable given in the `env` of a `run` has
  precedence. An empty value (`""` or `null`) removes the variable from the
  programs of the session, also when the console inherits it;
* `venv`: a virtual environment. Every program of the session gets
  `VIRTUAL_ENV` set to its directory and the directory `bin` (`Scripts` on
  Windows) at the beginning of `PATH`, so the program is also looked up there.
  A `PATH` in the `env` of the session or of the `run` is the path that the
  directory is put before;
* limits, mask and priority of every program of the session, the equivalent of
  `ulimit`, `umask` and `nice` typed in a shell: `max_open_files`,
  `max_processes`, `max_file_size`, `max_stack`, `max_cpu`, `max_memory`,
  `core_dump: false`, `umask` and `priority`. They have the meaning of the
  parameters of `run` of the same names (see `run`); a parameter of the call
  of `run` has precedence. On Windows a mask, a limit of open files, of the size
  of a file and of the stack fail with `E_OS_ONLY`. `limits` lists what the
  programs inherit;
* `defaults`: the form of the results. Its keys `verbosity` (`quiet`,
  `normal`, `detailed`), `diff` (`none`, `stat`, `unified`) and `format`
  (`text`, `json`, `markdown`, `compact`) apply to every later call of the
  session that does not give the call parameter of the same name, so that a
  client does not repeat them in every call. A call parameter given in the call
  has precedence: after `session defaults: {verbosity: "quiet"}` a call with
  `verbosity: detailed` is detailed. An empty value removes the setting.

The parameters apply together and add to the state, so
`session env: {"A": "1"}` followed by `session env: {"B": "2"}` keeps both
variables. `reset: true` forgets the state first. A directory given in `base`
or `venv` must exist; a relative one is taken against the call parameter
`base`. `base: null` and `venv: null` remove the setting. Without parameters the command shows the state and changes nothing;
with parameters it changes the settings of the session, which are kept outside
the trash. The text view writes `base` and `venv` in full, also when `base`
is the base directory of the call.

The result is one record with the session, `base`, `venv`, `env_keys` (the
names of the variables; a name with a leading `-` is a variable that is
removed), `limits` (the limits that are set, as `name=value` texts), `verbosity`,
`diff`, `format` (the form of the results that is set, or null) and
`changed`. Values of variables are never part of a result, a
report, an event or the trash, which hold names only; the state file is
readable only by the account of the engine and its name is a hash of the
session identifier. The result of `run` does not repeat the state of the
session.

The state of a session does not pass to another session and is not recorded
in the trash; it cannot be undone, and `reset: true` removes it. A call
without a session fails with `E_MISSING_PARAM`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `base` | `path` | none | Directory for relative paths and for cwd in the later calls of the session that give no base. |
| `env` | `map<text>` | none | Variables added to the environment of every run of the session; an empty value removes the variable. |
| `venv` | `path` | none | Virtual environment to activate: sets VIRTUAL_ENV and puts its bin directory (Scripts on Windows) first in PATH. |
| `umask` | `text \| int` | none | File mode creation mask of the programs of the session in octal digits, 022 or "022"; Unix only. |
| `max_open_files` | `int` | none | Limit of open files of the programs of the session (ulimit -n); Unix only. |
| `max_processes` | `int` | none | Limit of processes of the programs of the session (ulimit -u). |
| `max_file_size` | `size` | none | Limit of the size of a file the programs of the session write (ulimit -f); Unix only. |
| `max_stack` | `size` | none | Limit of the stack of the programs of the session (ulimit -s); Unix only. |
| `max_cpu` | `duration` | none | Limit of processor time of the programs of the session (ulimit -t). |
| `max_memory` | `size` | none | Limit of memory of the programs of the session (ulimit -v). |
| `core_dump` | `bool` | none | false forbids core files of the programs of the session (ulimit -c 0). |
| `priority` | `enum(low\|normal\|high) \| int` | none | Scheduling priority of the programs of the session: low, normal, high, or a niceness from -20 to 19. |
| `defaults` | `map<text>` | none | Call parameters verbosity, diff and format of the later calls of the session that do not give them, for example {verbosity: "quiet", diff: "stat"}; an empty value removes the setting. |
| `reset` | `bool` | `false` | Forget the state of the session before the other parameters apply. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `any` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |
| Reversibility conditions | With parameters it changes the settings of the session in the state directory, outside the trash; reset: true or new values restore them. |

## Examples

Work in a project directory with a token in the environment:

```nurt example
session base: "/home/user/app" env: {"API_TOKEN": "token-value"}
```

Activate a Python virtual environment for the later runs:

```nurt example
session venv: "/home/user/app/.venv"
```

Show the state of the session:

```nurt example
session
```

Remove a variable from the programs of the session and forget everything
else:

```nurt example
session reset: true env: {"HTTP_PROXY": ""}
```

Limit the open files of the later runs and forbid core files, as `ulimit -n
4096; ulimit -c 0` does:

```nurt example
session max_open_files: 4096 core_dump: false
```

Keep short results for the later calls of the session: less detail, the
statistics of a diff instead of its lines, the compact form:

```nurt example
session defaults: {verbosity: "quiet", diff: "stat", format: "compact"}
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | The call has no session. | Give the call parameter `session`. |
| `E_NOT_FOUND` | `base` or `venv` is not a directory. | Give an existing directory. |
| `E_PATH_RELATIVE` | `base` or `venv` is relative and the call has no `base`. | Give an absolute path. |
| `E_INVALID_VALUE` | `env` names a variable with `=` in its name, or a limit, a mask or a niceness is out of range. | Give a name without `=`; a mask of octal digits from 000 to 777; a niceness from -20 to 19. |
| `E_OS_ONLY` | A mask, a limit of open files, of the size of a file or of the stack is set on Windows. | Set `max_processes`, `max_cpu` or `max_memory`, which Windows has. |
| `E_CONFIG` | The engine has no state directory. | Configure the state directory of the engine. |

## Related

`run`, `jobs`, `history`, `limits`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
