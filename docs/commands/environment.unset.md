---
command: environment.unset
group: system
summary: Remove a persistent environment variable of the account or of the machine.
since: 0.1.6
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/commands/environment.unset.md -->
<!-- Responsibility:   Documents environment.unset. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.6, 2026-12-03 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# environment.unset

## Synopsis

```text
environment.unset <name> [name: value]...
```

## Description

`environment.unset` removes a persistent environment variable that `environment.set` or the system set: the registry value on Windows, every line of the variable in `~/.profile` (`~/.zshenv` on macOS) or in `/etc/environment` on Linux. A variable that is not set changes nothing and the report carries the note `unchanged`. The variable of the running session is removed with `session env: {"NAME": null}`.

The change is one target of the journal, so `undo` sets the variable again. The programs that run already keep their environment.

## Parameters

| Parameter | Type | Default | Description |
|---|---|---|---|
| `name` | `text` | required | Name of the variable. |
| `scope` | `enum(user\|machine)` | `user` | The account or the machine; see environment.set. |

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

Remove a variable of the account:

```nurt example
environment.unset "EDITOR"
```

Remove a variable of the machine:

```nurt example
environment.unset "JAVA_HOME" scope: machine privilege: elevated
```

Show the change without making it:

```nurt example
environment.unset "HTTP_PROXY" preview: true
```

## Errors

| Code | Meaning | Typical fix |
|---|---|---|
| `E_INVALID_VALUE` | `scope` is `process` or the name is not a name of a variable. | For the running session use the `fix`, `session env:`. |
| `E_OS_ONLY` | `scope: machine` on macOS. | Use `scope: user`. |
| `E_PERMISSION` | The file or the registry key cannot be written. | Repeat the call with `privilege: elevated` for the machine. |

## Related

`environment`, `environment.set`, `session`.

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
