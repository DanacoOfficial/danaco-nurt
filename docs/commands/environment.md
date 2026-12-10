---
command: environment
group: system
summary: List environment variables with their values.
since: 0.1.0
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/environment.md -->
<!-- Responsibility:   Reference of the `environment` command: list environment variables with their values. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.10, 2026-12-08 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# environment

## Synopsis

```text
environment [<name>] [name: value]...
```

## Description

`environment` lists environment variables as `environment_variable` records
with `name`, `value` and `scope`. Values are listed as they are and are never
masked.

`name` selects variables. Text selects one variable by its name, compared
case-sensitively on Linux and macOS and regardless of case on Windows. A
pattern selects every variable whose name matches it.

| `scope` | Variables | Systems |
|---|---|---|
| `process` | environment of the console process | all |
| `user` | persistent variables of the account, `registry:/HKCU/Environment` | Windows |
| `machine` | persistent variables of the computer, `registry:/HKLM/SYSTEM/CurrentControlSet/Control/Session Manager/Environment` | Windows |

Persistent variables of type `REG_EXPAND_SZ` are listed without expanding
references such as `%USERPROFILE%`. A value that is not valid UTF-8 is listed
with the invalid bytes replaced by U+FFFD; the report carries one
`encoding_changed` note for each such variable.

Scope `process` is the environment of the process that hosts the engine. Under
`nurt serve` (including `nurt serve --stdio`) that is the server process, with
the environment it inherited from the program that started it, not the
environment of the client: the `nurt-rpc/1` protocol carries no client
variables and a `run` call has no `env` field. A variable that `environment`
must show under `serve` therefore has to be in the environment of the server
process when it starts; the client sets it in the environment of the `nurt
serve` process it launches. A change of the client environment after the
server has started is not visible. The `env:` parameter of the `run` command
applies to the program being started only and does not change the result of
`environment`.

Linux and macOS have no persistent variables outside profile files, so
`scope: user` and `scope: machine` fail there with `E_OS_ONLY`. Persistent
variables are changed with `environment.set` and `environment.unset`: on
Windows the registry value, which also notifies running programs with
`WM_SETTINGCHANGE`; on Linux and macOS a line of a profile file such as
`~/.profile` or `~/.zshenv`, or of `/etc/environment`.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text \| regex` | none | Variable name or pattern. |
| `scope` | `enum(process\|user\|machine)` | `process` | Variables of this process, or persistent user or machine variables on Windows. |

## Input and output

| Form | Input | Output |
|---|---|---|
| default | `none` | `environment_variable` |

## Effect

| Property | Value |
|---|---|
| Category | `source` |
| Effect | `read` |
| Reversibility | `read` |
| Implementation | `builtin` |

## Examples

Show the search path of the console process:

```nurt example
environment "PATH"
```

```text expected
name: PATH
scope: process
```

List the variables whose names start with `CARGO_`:

```nurt example
environment /^CARGO_/
```

List the persistent variables of the account on Windows:

```nurt example
environment scope: user
```

Set a persistent variable of the account:

```nurt example
environment.set "EDITOR" "code"
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_OS_ONLY` | `scope: user` or `scope: machine` outside Windows. | Use `scope: process`, or change the variable with `environment.set`. |
| `E_REGEX` | `name` is an invalid pattern. | Correct the pattern. |
| `E_TYPE` | `name` is neither text nor a pattern, or `scope` is not a listed value. | Pass a name, a pattern or one of the listed scopes. |
| `E_PRIVILEGE` | The registry key of the scope cannot be read. | Run the console with an account that can read the key. |
| `E_IO` | The registry key of the scope cannot be read for another reason. | Check the key with `list "registry:/HKCU/Environment"`. |

## Related

`host`, `environment.set`, `environment.unset`, `session`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
