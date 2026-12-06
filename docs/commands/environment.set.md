---
command: environment.set
group: system
summary: Set a persistent environment variable of the account or of the machine.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/environment.set.md -->
<!-- Responsibility:   Documents environment.set. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.7, 2026-12-04 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# environment.set

## Synopsis

```text
environment.set <name> <value> [name: value]...
```

## Description

`environment.set` sets a persistent environment variable, one that the programs started later get. A variable of the running session, which only the programs of its `run` calls get, is set with `session env:`.

| System | `scope: user` | `scope: machine` |
|---|---|---|
| Windows | the value `HKCU\Environment\NAME` | the value `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment\NAME` |
| Linux | the line `export NAME='value'` of `~/.profile` | the line `NAME="value"` of `/etc/environment` |
| macOS | the line `export NAME='value'` of `~/.zshenv` | not available |

On Windows the registry provider announces the change to the running programs with `WM_SETTINGCHANGE`, and `expand: true` stores the value as `REG_EXPAND_SZ`, so that references such as `%USERPROFILE%` stay unexpanded. In a file the first line of the variable becomes the new line, the other lines of the variable are removed and a new variable is added at the end. A value that the variable already has changes nothing and the report carries the note `unchanged`.

The change is one target of the journal, a registry value or a file, so `undo` restores the previous value or the previous content of the file. The programs that run already keep their environment.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name of the variable; on Linux and macOS letters, digits and `_`, not starting with a digit. |
| `value` | `text` | required | Value of the variable. |
| `scope` | `enum(user\|machine)` | `user` | The account (a registry value of Windows, a profile file of Linux and macOS) or the machine (a registry value of Windows, /etc/environment of Linux). |
| `expand` | `bool` | `false` | Windows: store the value with references to other variables, as REG_EXPAND_SZ. |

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
| Reversibility conditions | `undo` restores the previous content of the file or the previous registry value. |

## Examples

Set a variable of the account:

```nurt example
environment.set "EDITOR" "vim"
```

Set a variable of the machine:

```nurt example
environment.set "JAVA_HOME" "/usr/lib/jvm/default" scope: machine privilege: elevated
```

Store a value with a reference on Windows:

```nurt example
environment.set "TOOLS" "%USERPROFILE%\\tools" expand: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | `scope` is `process`, the name is not a name of a variable, or the value cannot be written to the file of the machine (a quote, a backslash or a line break). | For the running session use the `fix`, `session env:`; write the name and the value as the system allows. |
| `E_OS_ONLY` | `scope: machine` on macOS. | Use `scope: user`. |
| `E_PERMISSION` | The file or the registry key cannot be written. | Repeat the call with `privilege: elevated` for the machine. |

## Related

`environment`, `environment.unset`, `session`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
