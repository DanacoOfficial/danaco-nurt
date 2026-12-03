---
command: session
group: core
summary: Show or change the state of the session: base directory, environment variables and virtual environment.
since: 0.1.5
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/session.md -->
<!-- Responsibility:   Documents session. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# session

## Synopsis

```text
session [name: value]...
```

## Description

A session is the identity that `history` and `jobs` already use: the call
parameter `session`, or the session of the console. `session` keeps three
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
  directory is put before.

The parameters apply together and add to the state, so
`session env: {"A": "1"}` followed by `session env: {"B": "2"}` keeps both
variables. `reset: true` forgets the state first. A directory given in `base`
or `venv` must exist; a relative one is taken against the call parameter
`base`. Without parameters the command shows the state and changes nothing;
with parameters it changes the settings of the session, which are kept outside
the journal. The text view writes `base` and `venv` in full, also when `base`
is the base directory of the call.

The result is one record with the session, `base`, `venv`, `env_keys` (the
names of the variables; a name with a leading `-` is a variable that is
removed) and `changed`. Values of variables are never part of a result, a
report, an event or the journal, which hold names only; the state file is
readable only by the account of the engine and its name is a hash of the
session identifier. The result of `run` does not repeat the state of the
session.

The state of a session does not pass to another session and is not recorded
in the journal; it cannot be undone, and `reset: true` removes it. A call
without a session fails with `E_MISSING_PARAM`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `base` | `path` | none | Directory for relative paths and for cwd in the later calls of the session that give no base. |
| `env` | `map<text>` | none | Variables added to the environment of every run of the session; an empty value removes the variable. |
| `venv` | `path` | none | Virtual environment to activate: sets VIRTUAL_ENV and puts its bin directory (Scripts on Windows) first in PATH. |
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
| Reversibility conditions | With parameters it changes the settings of the session in the state directory, outside the journal; reset: true or new values restore them. |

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

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_MISSING_PARAM` | The call has no session. | Give the call parameter `session`. |
| `E_NOT_FOUND` | `base` or `venv` is not a directory. | Give an existing directory. |
| `E_PATH_RELATIVE` | `base` or `venv` is relative and the call has no `base`. | Give an absolute path. |
| `E_INVALID_VALUE` | `env` names a variable with `=` in its name. | Give a name without `=`. |
| `E_CONFIG` | The engine has no state directory. | Configure the state directory of the engine. |

## Related

`run`, `jobs`, `history`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
